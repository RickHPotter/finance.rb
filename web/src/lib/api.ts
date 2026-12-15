import type { ApiErrorBody } from "@/types/generated/ApiErrorBody";
import type { AuthTokensResponse } from "@/types/generated/AuthTokensResponse";
import type { BankDto } from "@/types/generated/BankDto";
import type { BudgetDto } from "@/types/generated/BudgetDto";
import type { BudgetListResponse } from "@/types/generated/BudgetListResponse";
import type { CardDto } from "@/types/generated/CardDto";
import type { CardTransactionDetailResponse } from "@/types/generated/CardTransactionDetailResponse";
import type { CardTransactionListResponse } from "@/types/generated/CardTransactionListResponse";
import type { CashTransactionDetailResponse } from "@/types/generated/CashTransactionDetailResponse";
import type { CashTransactionListResponse } from "@/types/generated/CashTransactionListResponse";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { CategoryListResponse } from "@/types/generated/CategoryListResponse";
import type { ContextDto } from "@/types/generated/ContextDto";
import type { ContextListResponse } from "@/types/generated/ContextListResponse";
import type { ConversationDetailResponse } from "@/types/generated/ConversationDetailResponse";
import type { ConversationListResponse } from "@/types/generated/ConversationListResponse";
import type { ConversationSummaryDto } from "@/types/generated/ConversationSummaryDto";
import type { CreateBudgetRequest } from "@/types/generated/CreateBudgetRequest";
import type { CreateCardTransactionRequest } from "@/types/generated/CreateCardTransactionRequest";
import type { CreateCashTransactionRequest } from "@/types/generated/CreateCashTransactionRequest";
import type { CreateCategoryRequest } from "@/types/generated/CreateCategoryRequest";
import type { CreateContextRequest } from "@/types/generated/CreateContextRequest";
import type { CreateEntityRequest } from "@/types/generated/CreateEntityRequest";
import type { CreateFriendshipRequest } from "@/types/generated/CreateFriendshipRequest";
import type { CreateUserBankAccountRequest } from "@/types/generated/CreateUserBankAccountRequest";
import type { CreateUserCardRequest } from "@/types/generated/CreateUserCardRequest";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { EntityListResponse } from "@/types/generated/EntityListResponse";
import type { FriendshipDto } from "@/types/generated/FriendshipDto";
import type { FriendshipListResponse } from "@/types/generated/FriendshipListResponse";
import type { HealthResponse } from "@/types/generated/HealthResponse";
import type { LoginRequest } from "@/types/generated/LoginRequest";
import type { MeResponse } from "@/types/generated/MeResponse";
import type { MergeReferencesRequest } from "@/types/generated/MergeReferencesRequest";
import type { MergeReferencesResponse } from "@/types/generated/MergeReferencesResponse";
import type { MessageDto } from "@/types/generated/MessageDto";
import type { MonthlyAnalysisResponse } from "@/types/generated/MonthlyAnalysisResponse";
import type { ProfileBundleResponse } from "@/types/generated/ProfileBundleResponse";
import type { ReadinessResponse } from "@/types/generated/ReadinessResponse";
import type { ReferenceDto } from "@/types/generated/ReferenceDto";
import type { RefreshRequest } from "@/types/generated/RefreshRequest";
import type { ResolveConversationRequest } from "@/types/generated/ResolveConversationRequest";
import type { SendMessageRequest } from "@/types/generated/SendMessageRequest";
import type { SwitchContextResponse } from "@/types/generated/SwitchContextResponse";
import type { UpdateBudgetRequest } from "@/types/generated/UpdateBudgetRequest";
import type { UpdateCardTransactionRequest } from "@/types/generated/UpdateCardTransactionRequest";
import type { UpdateCashTransactionRequest } from "@/types/generated/UpdateCashTransactionRequest";
import type { UpdateFriendshipRequest } from "@/types/generated/UpdateFriendshipRequest";
import type { UpdateProfileRequest } from "@/types/generated/UpdateProfileRequest";
import type { UserBankAccountDto } from "@/types/generated/UserBankAccountDto";
import type { UserCardDto } from "@/types/generated/UserCardDto";

export class ApiClientError extends Error {
  readonly status: number;
  readonly body: ApiErrorBody;

  constructor(status: number, body: ApiErrorBody) {
    super(`${body.code}: ${body.error_key}`);
    this.status = status;
    this.body = body;
  }
}

const TOKEN_STORAGE_KEY = "finance.access_token";
const REFRESH_STORAGE_KEY = "finance.refresh_token";
const CONTEXT_STORAGE_KEY = "finance.active_context_id";

function readStorage(key: string): string | null {
  try {
    return typeof window !== "undefined" && typeof window.localStorage?.getItem === "function"
      ? window.localStorage.getItem(key)
      : null;
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null): void {
  try {
    if (typeof window === "undefined" || typeof window.localStorage?.setItem !== "function") {
      return;
    }
    if (value !== null) {
      window.localStorage.setItem(key, value);
    } else {
      window.localStorage.removeItem(key);
    }
  } catch {
    // Ignore storage unavailability in non-browser/restricted contexts.
  }
}

export function getAccessToken(): string | null {
  return readStorage(TOKEN_STORAGE_KEY);
}

export function setAccessToken(token: string | null): void {
  writeStorage(TOKEN_STORAGE_KEY, token);
}

export function getRefreshToken(): string | null {
  return readStorage(REFRESH_STORAGE_KEY);
}

export function setRefreshToken(token: string | null): void {
  writeStorage(REFRESH_STORAGE_KEY, token);
}

export function getStoredContextId(): number | null {
  const raw = readStorage(CONTEXT_STORAGE_KEY);
  if (!raw) return null;
  const parsed = Number(raw);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : null;
}

export function setStoredContextId(contextId: number | null): void {
  writeStorage(CONTEXT_STORAGE_KEY, contextId !== null ? String(contextId) : null);
}

export function clearAuthStorage(): void {
  setAccessToken(null);
  setRefreshToken(null);
  setStoredContextId(null);
}

export function apiBaseUrl(): string {
  return import.meta.env.VITE_API_BASE_URL ?? "";
}

export async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (!headers.has("Accept")) {
    headers.set("Accept", "application/json");
  }
  if (init.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const token = getAccessToken();
  if (token && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  const contextId = getStoredContextId();
  if (contextId !== null && !headers.has("X-Context-Id")) {
    headers.set("X-Context-Id", String(contextId));
  }

  const response = await fetch(`${apiBaseUrl()}${path}`, {
    ...init,
    headers,
  });

  if (!response.ok) {
    const body = (await response.json()) as ApiErrorBody;
    throw new ApiClientError(response.status, body);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  return (await response.json()) as T;
}

export function fetchHealth(): Promise<HealthResponse> {
  return apiFetch<HealthResponse>("/api/v1/health");
}

export function fetchReadiness(): Promise<ReadinessResponse> {
  return apiFetch<ReadinessResponse>("/api/v1/health/ready");
}

export function loginApi(payload: LoginRequest): Promise<AuthTokensResponse> {
  return apiFetch<AuthTokensResponse>("/api/v1/auth/login", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function refreshApi(payload: RefreshRequest): Promise<AuthTokensResponse> {
  return apiFetch<AuthTokensResponse>("/api/v1/auth/refresh", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchMe(): Promise<MeResponse> {
  return apiFetch<MeResponse>("/api/v1/auth/me");
}

export function listContexts(): Promise<ContextListResponse> {
  return apiFetch<ContextListResponse>("/api/v1/contexts");
}

export function createContext(payload: CreateContextRequest): Promise<ContextDto> {
  return apiFetch<ContextDto>("/api/v1/contexts", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function switchContextApi(contextId: number): Promise<SwitchContextResponse> {
  return apiFetch<SwitchContextResponse>(`/api/v1/contexts/${contextId}/switch`, {
    method: "PATCH",
  });
}

export function archiveContextApi(contextId: number): Promise<ContextDto> {
  return apiFetch<ContextDto>(`/api/v1/contexts/${contextId}/archive`, {
    method: "PATCH",
  });
}

export function unarchiveContextApi(contextId: number): Promise<ContextDto> {
  return apiFetch<ContextDto>(`/api/v1/contexts/${contextId}/unarchive`, {
    method: "PATCH",
  });
}

export function deleteContextApi(contextId: number): Promise<void> {
  return apiFetch<void>(`/api/v1/contexts/${contextId}`, {
    method: "DELETE",
  });
}

export function fetchProfile(): Promise<ProfileBundleResponse> {
  return apiFetch<ProfileBundleResponse>("/api/v1/profile");
}

export function updateProfileApi(payload: UpdateProfileRequest): Promise<ProfileBundleResponse> {
  return apiFetch<ProfileBundleResponse>("/api/v1/profile", {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function updateLocaleApi(locale: string): Promise<ProfileBundleResponse> {
  return apiFetch<ProfileBundleResponse>("/api/v1/preferences/locale", {
    method: "PATCH",
    body: JSON.stringify({ locale }),
  });
}

export function listFriendships(): Promise<FriendshipListResponse> {
  return apiFetch<FriendshipListResponse>("/api/v1/friendships");
}

export function createFriendshipApi(payload: CreateFriendshipRequest): Promise<FriendshipDto> {
  return apiFetch<FriendshipDto>("/api/v1/friendships", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateFriendshipApi(
  publicId: string,
  payload: UpdateFriendshipRequest,
): Promise<FriendshipDto> {
  return apiFetch<FriendshipDto>(`/api/v1/friendships/${publicId}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function removeFriendshipApi(publicId: string): Promise<FriendshipDto> {
  return apiFetch<FriendshipDto>(`/api/v1/friendships/${publicId}`, {
    method: "DELETE",
  });
}

export function listConversations(filter = "active"): Promise<ConversationListResponse> {
  return apiFetch<ConversationListResponse>(
    `/api/v1/conversations?filter=${encodeURIComponent(filter)}`,
  );
}

export function resolveConversationApi(
  payload: ResolveConversationRequest,
): Promise<ConversationSummaryDto> {
  return apiFetch<ConversationSummaryDto>("/api/v1/conversations", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchConversation(publicId: string): Promise<ConversationDetailResponse> {
  return apiFetch<ConversationDetailResponse>(`/api/v1/conversations/${publicId}`);
}

export function sendMessageApi(
  publicId: string,
  payload: SendMessageRequest,
): Promise<MessageDto> {
  return apiFetch<MessageDto>(`/api/v1/conversations/${publicId}/messages`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function setConversationFlagApi(
  publicId: string,
  action: "archive" | "unarchive" | "mute" | "unmute" | "read",
): Promise<ConversationSummaryDto> {
  return apiFetch<ConversationSummaryDto>(`/api/v1/conversations/${publicId}/${action}`, {
    method: "PATCH",
  });
}

export function listBanks(): Promise<BankDto[]> {
  return apiFetch<BankDto[]>("/api/v1/banks");
}

export function listCards(): Promise<CardDto[]> {
  return apiFetch<CardDto[]>("/api/v1/cards");
}

export function listUserBankAccounts(): Promise<UserBankAccountDto[]> {
  return apiFetch<UserBankAccountDto[]>("/api/v1/user_bank_accounts");
}

export function createUserBankAccountApi(
  payload: CreateUserBankAccountRequest,
): Promise<UserBankAccountDto> {
  return apiFetch<UserBankAccountDto>("/api/v1/user_bank_accounts", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function setUserBankAccountActiveApi(
  id: number,
  active: boolean,
): Promise<UserBankAccountDto> {
  return apiFetch<UserBankAccountDto>(`/api/v1/user_bank_accounts/${id}/active`, {
    method: "PATCH",
    body: JSON.stringify({ active }),
  });
}

export function listUserCards(): Promise<UserCardDto[]> {
  return apiFetch<UserCardDto[]>("/api/v1/user_cards");
}

export function createUserCardApi(payload: CreateUserCardRequest): Promise<UserCardDto> {
  return apiFetch<UserCardDto>("/api/v1/user_cards", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listCardReferences(cardId: number): Promise<ReferenceDto[]> {
  return apiFetch<ReferenceDto[]>(`/api/v1/user_cards/${cardId}/references`);
}

export function mergeCardReferencesApi(
  cardId: number,
  payload: MergeReferencesRequest,
): Promise<MergeReferencesResponse> {
  return apiFetch<MergeReferencesResponse>(`/api/v1/user_cards/${cardId}/references/merge`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

function buildQuery(params: Record<string, string | number | boolean | undefined>): string {
  const qs = new URLSearchParams();
  for (const [key, val] of Object.entries(params)) {
    if (val !== undefined && val !== "") {
      qs.set(key, String(val));
    }
  }
  const encoded = qs.toString();
  return encoded ? `?${encoded}` : "";
}

export function listCashTransactions(filters: {
  year?: number;
  month?: number;
  paid?: boolean;
  search?: string;
} = {}): Promise<CashTransactionListResponse> {
  return apiFetch<CashTransactionListResponse>(`/api/v1/cash_transactions${buildQuery(filters)}`);
}

export function fetchCashTransaction(id: number): Promise<CashTransactionDetailResponse> {
  return apiFetch<CashTransactionDetailResponse>(`/api/v1/cash_transactions/${id}`);
}

export function createCashTransactionApi(
  payload: CreateCashTransactionRequest,
): Promise<CashTransactionDetailResponse> {
  return apiFetch<CashTransactionDetailResponse>("/api/v1/cash_transactions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateCashTransactionApi(
  id: number,
  payload: UpdateCashTransactionRequest,
): Promise<CashTransactionDetailResponse> {
  return apiFetch<CashTransactionDetailResponse>(`/api/v1/cash_transactions/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function toggleCashInstallmentPaidApi(
  txId: number,
  instId: number,
): Promise<CashTransactionDetailResponse> {
  return apiFetch<CashTransactionDetailResponse>(
    `/api/v1/cash_transactions/${txId}/installments/${instId}/toggle_paid`,
    { method: "PATCH" },
  );
}

export function deleteCashTransactionApi(
  id: number,
  confirmHistory = false,
): Promise<void> {
  return apiFetch<void>(
    `/api/v1/cash_transactions/${id}${confirmHistory ? "?historical_correction_confirmation=true" : ""}`,
    { method: "DELETE" },
  );
}

export function listCardTransactions(filters: {
  user_card_id?: number;
  year?: number;
  month?: number;
  paid?: boolean;
  search?: string;
} = {}): Promise<CardTransactionListResponse> {
  return apiFetch<CardTransactionListResponse>(`/api/v1/card_transactions${buildQuery(filters)}`);
}

export function fetchCardTransaction(id: number): Promise<CardTransactionDetailResponse> {
  return apiFetch<CardTransactionDetailResponse>(`/api/v1/card_transactions/${id}`);
}

export function createCardTransactionApi(
  payload: CreateCardTransactionRequest,
): Promise<CardTransactionDetailResponse> {
  return apiFetch<CardTransactionDetailResponse>("/api/v1/card_transactions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateCardTransactionApi(
  id: number,
  payload: UpdateCardTransactionRequest,
): Promise<CardTransactionDetailResponse> {
  return apiFetch<CardTransactionDetailResponse>(`/api/v1/card_transactions/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function toggleCardInstallmentPaidApi(
  txId: number,
  instId: number,
): Promise<CardTransactionDetailResponse> {
  return apiFetch<CardTransactionDetailResponse>(
    `/api/v1/card_transactions/${txId}/installments/${instId}/toggle_paid`,
    { method: "PATCH" },
  );
}

export function deleteCardTransactionApi(
  id: number,
  confirmHistory = false,
): Promise<void> {
  return apiFetch<void>(
    `/api/v1/card_transactions/${id}${confirmHistory ? "?historical_correction_confirmation=true" : ""}`,
    { method: "DELETE" },
  );
}

export function listCategories(): Promise<CategoryListResponse> {
  return apiFetch<CategoryListResponse>("/api/v1/categories");
}

export function createCategoryApi(payload: CreateCategoryRequest): Promise<CategoryDto> {
  return apiFetch<CategoryDto>("/api/v1/categories", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listEntities(): Promise<EntityListResponse> {
  return apiFetch<EntityListResponse>("/api/v1/entities");
}

export function createEntityApi(payload: CreateEntityRequest): Promise<EntityDto> {
  return apiFetch<EntityDto>("/api/v1/entities", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listBudgets(filters: { year?: number; month?: number } = {}): Promise<BudgetListResponse> {
  return apiFetch<BudgetListResponse>(`/api/v1/budgets${buildQuery(filters)}`);
}

export function createBudgetsApi(payload: CreateBudgetRequest): Promise<BudgetListResponse> {
  return apiFetch<BudgetListResponse>("/api/v1/budgets", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateBudgetApi(id: number, payload: UpdateBudgetRequest): Promise<BudgetDto> {
  return apiFetch<BudgetDto>(`/api/v1/budgets/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteBudgetApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/budgets/${id}`, {
    method: "DELETE",
  });
}

export function fetchMonthlyAnalysis(month: string): Promise<MonthlyAnalysisResponse> {
  return apiFetch<MonthlyAnalysisResponse>(
    `/api/v1/monthly_analysis?month=${encodeURIComponent(month)}`,
  );
}
