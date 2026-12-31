import type { AllocationMutationApplyResponseDto } from "@/types/generated/AllocationMutationApplyResponseDto";
import type { AllocationMutationPreviewDto } from "@/types/generated/AllocationMutationPreviewDto";
import type { AllocationMutationRequest } from "@/types/generated/AllocationMutationRequest";
import type { ApiContractResponse } from "@/types/generated/ApiContractResponse";
import type { ApiErrorBody } from "@/types/generated/ApiErrorBody";
import type { ApplyAllocationMutationRequest } from "@/types/generated/ApplyAllocationMutationRequest";
import type { ApplyReconciliationRequest } from "@/types/generated/ApplyReconciliationRequest";
import type { AttachmentDto } from "@/types/generated/AttachmentDto";
import type { AttachmentListResponse } from "@/types/generated/AttachmentListResponse";
import type { AttachSubscriptionTransactionsRequest } from "@/types/generated/AttachSubscriptionTransactionsRequest";
import type { AuditOperationDetailResponse } from "@/types/generated/AuditOperationDetailResponse";
import type { AuditOperationListResponse } from "@/types/generated/AuditOperationListResponse";
import type { AuditVersionListResponse } from "@/types/generated/AuditVersionListResponse";
import type { AuthTokensResponse } from "@/types/generated/AuthTokensResponse";
import type { BalanceOverviewResponse } from "@/types/generated/BalanceOverviewResponse";
import type { BankDto } from "@/types/generated/BankDto";
import type { BudgetDto } from "@/types/generated/BudgetDto";
import type { BudgetListResponse } from "@/types/generated/BudgetListResponse";
import type { BulkBudgetsRequest } from "@/types/generated/BulkBudgetsRequest";
import type { BulkBudgetsResponse } from "@/types/generated/BulkBudgetsResponse";
import type { BulkUpdateSubscriptionsRequest } from "@/types/generated/BulkUpdateSubscriptionsRequest";
import type { BulkUpdateSubscriptionsResponse } from "@/types/generated/BulkUpdateSubscriptionsResponse";
import type { CardDto } from "@/types/generated/CardDto";
import type { CardInstallmentIndexResponse } from "@/types/generated/CardInstallmentIndexResponse";
import type { CardTransactionDetailResponse } from "@/types/generated/CardTransactionDetailResponse";
import type { CardTransactionListResponse } from "@/types/generated/CardTransactionListResponse";
import type { CashInstallmentIndexResponse } from "@/types/generated/CashInstallmentIndexResponse";
import type { CashTransactionDetailResponse } from "@/types/generated/CashTransactionDetailResponse";
import type { CashTransactionListResponse } from "@/types/generated/CashTransactionListResponse";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { CategoryListResponse } from "@/types/generated/CategoryListResponse";
import type { CategoryMergeApplyRequest } from "@/types/generated/CategoryMergeApplyRequest";
import type { CategoryMergeApplyResponseDto } from "@/types/generated/CategoryMergeApplyResponseDto";
import type { CategoryMergePlanDto } from "@/types/generated/CategoryMergePlanDto";
import type { CategoryMergePreviewRequest } from "@/types/generated/CategoryMergePreviewRequest";
import type { ContextDto } from "@/types/generated/ContextDto";
import type { ContextListResponse } from "@/types/generated/ContextListResponse";
import type { ConvertFiscalDraftRequest } from "@/types/generated/ConvertFiscalDraftRequest";
import type { ConvertFiscalDraftResponse } from "@/types/generated/ConvertFiscalDraftResponse";
import type { ConversationDetailResponse } from "@/types/generated/ConversationDetailResponse";
import type { ConversationListResponse } from "@/types/generated/ConversationListResponse";
import type { ConversationSummaryDto } from "@/types/generated/ConversationSummaryDto";
import type { CreateBudgetRequest } from "@/types/generated/CreateBudgetRequest";
import type { CreateCardTransactionRequest } from "@/types/generated/CreateCardTransactionRequest";
import type { CreateCashTransactionRequest } from "@/types/generated/CreateCashTransactionRequest";
import type { CreateInvestmentRequest } from "@/types/generated/CreateInvestmentRequest";
import type { CreateCategoryRequest } from "@/types/generated/CreateCategoryRequest";
import type { CreateContextRequest } from "@/types/generated/CreateContextRequest";
import type { CreateEntityRequest } from "@/types/generated/CreateEntityRequest";
import type { CreateFiscalReceiptDraftRequest } from "@/types/generated/CreateFiscalReceiptDraftRequest";
import type { CreateFriendshipRequest } from "@/types/generated/CreateFriendshipRequest";
import type { CreatePiggyBankRequest } from "@/types/generated/CreatePiggyBankRequest";
import type { CreateSubscriptionRequest } from "@/types/generated/CreateSubscriptionRequest";
import type { DuePaymentsResponse } from "@/types/generated/DuePaymentsResponse";
import type { CreateUserBankAccountRequest } from "@/types/generated/CreateUserBankAccountRequest";
import type { CreateUserCardRequest } from "@/types/generated/CreateUserCardRequest";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { EntityListResponse } from "@/types/generated/EntityListResponse";
import type { EntityMergeApplyRequest } from "@/types/generated/EntityMergeApplyRequest";
import type { EntityMergeApplyResponseDto } from "@/types/generated/EntityMergeApplyResponseDto";
import type { EntityMergePlanDto } from "@/types/generated/EntityMergePlanDto";
import type { EntityMergePreviewRequest } from "@/types/generated/EntityMergePreviewRequest";
import type { EntityTransactionDto } from "@/types/generated/EntityTransactionDto";
import type { EntityTransactionListResponse } from "@/types/generated/EntityTransactionListResponse";
import type { ExecuteMessageActionRequest } from "@/types/generated/ExecuteMessageActionRequest";
import type { ExecuteRollbackRequest } from "@/types/generated/ExecuteRollbackRequest";
import type { FiscalParseResponse } from "@/types/generated/FiscalParseResponse";
import type { FiscalReceiptDraftDto } from "@/types/generated/FiscalReceiptDraftDto";
import type { FiscalReceiptDraftListResponse } from "@/types/generated/FiscalReceiptDraftListResponse";
import type { FriendshipDto } from "@/types/generated/FriendshipDto";
import type { FriendshipListResponse } from "@/types/generated/FriendshipListResponse";
import type { HealthCheckDashboardResponse } from "@/types/generated/HealthCheckDashboardResponse";
import type { HealthCheckRepairResponse } from "@/types/generated/HealthCheckRepairResponse";
import type { HealthResponse } from "@/types/generated/HealthResponse";
import type { InvestmentDto } from "@/types/generated/InvestmentDto";
import type { InvestmentListResponse } from "@/types/generated/InvestmentListResponse";
import type { InvestmentTypeDto } from "@/types/generated/InvestmentTypeDto";
import type { LineItemListResponse } from "@/types/generated/LineItemListResponse";
import type { LoginRequest } from "@/types/generated/LoginRequest";
import type { MeResponse } from "@/types/generated/MeResponse";
import type { MergeReferencesRequest } from "@/types/generated/MergeReferencesRequest";
import type { MergeReferencesResponse } from "@/types/generated/MergeReferencesResponse";
import type { MessageActionOutcomeDto } from "@/types/generated/MessageActionOutcomeDto";
import type { MessageDto } from "@/types/generated/MessageDto";
import type { MonthlyAnalysisResponse } from "@/types/generated/MonthlyAnalysisResponse";
import type { OcrQueuedResponse } from "@/types/generated/OcrQueuedResponse";
import type { ParseFiscalImportRequest } from "@/types/generated/ParseFiscalImportRequest";
import type { PayCardInAdvanceRequest } from "@/types/generated/PayCardInAdvanceRequest";
import type { PiggyBankDto } from "@/types/generated/PiggyBankDto";
import type { PiggyBankListResponse } from "@/types/generated/PiggyBankListResponse";
import type { PreviewReconciliationRequest } from "@/types/generated/PreviewReconciliationRequest";
import type { ProfileBundleResponse } from "@/types/generated/ProfileBundleResponse";
import type { PushSubscriptionDto } from "@/types/generated/PushSubscriptionDto";
import type { PushSubscriptionListResponse } from "@/types/generated/PushSubscriptionListResponse";
import type { ReadinessResponse } from "@/types/generated/ReadinessResponse";
import type { ReconciliationApplyResponseDto } from "@/types/generated/ReconciliationApplyResponseDto";
import type { ReconciliationPlanDto } from "@/types/generated/ReconciliationPlanDto";
import type { ReferenceDto } from "@/types/generated/ReferenceDto";
import type { RefreshRequest } from "@/types/generated/RefreshRequest";
import type { ReplaceLineItemsRequest } from "@/types/generated/ReplaceLineItemsRequest";
import type { ResolveConversationRequest } from "@/types/generated/ResolveConversationRequest";
import type { RollbackExecuteDto } from "@/types/generated/RollbackExecuteDto";
import type { RollbackPreviewDto } from "@/types/generated/RollbackPreviewDto";
import type { SendMessageRequest } from "@/types/generated/SendMessageRequest";
import type { SubscriptionDetailResponse } from "@/types/generated/SubscriptionDetailResponse";
import type { SubscriptionDto } from "@/types/generated/SubscriptionDto";
import type { SubscriptionListResponse } from "@/types/generated/SubscriptionListResponse";
import type { SwitchContextResponse } from "@/types/generated/SwitchContextResponse";
import type { TransitionSubscriptionRequest } from "@/types/generated/TransitionSubscriptionRequest";
import type { TxCategoryChipDto } from "@/types/generated/TxCategoryChipDto";
import type { TxEntityChipDto } from "@/types/generated/TxEntityChipDto";
import type { UpdateBudgetRequest } from "@/types/generated/UpdateBudgetRequest";
import type { UpdateCardTransactionRequest } from "@/types/generated/UpdateCardTransactionRequest";
import type { UpdateCashTransactionRequest } from "@/types/generated/UpdateCashTransactionRequest";
import type { UpdateCategoryRequest } from "@/types/generated/UpdateCategoryRequest";
import type { UpdateEntityRequest } from "@/types/generated/UpdateEntityRequest";
import type { UpdateFriendshipRequest } from "@/types/generated/UpdateFriendshipRequest";
import type { UpdateInvestmentRequest } from "@/types/generated/UpdateInvestmentRequest";
import type { UpdatePiggyBankRequest } from "@/types/generated/UpdatePiggyBankRequest";
import type { UpdateProfileRequest } from "@/types/generated/UpdateProfileRequest";
import type { UpdateReferenceRequest } from "@/types/generated/UpdateReferenceRequest";
import type { UpdateSubscriptionRequest } from "@/types/generated/UpdateSubscriptionRequest";
import type { UpdateUserBankAccountRequest } from "@/types/generated/UpdateUserBankAccountRequest";
import type { UpdateUserCardRequest } from "@/types/generated/UpdateUserCardRequest";
import type { UpsertEntityTransactionRequest } from "@/types/generated/UpsertEntityTransactionRequest";
import type { UpsertPushSubscriptionRequest } from "@/types/generated/UpsertPushSubscriptionRequest";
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
    if (typeof window === "undefined") return null;
    if (typeof window.localStorage?.getItem === "function") {
      const val = window.localStorage.getItem(key);
      if (val !== null) return val;
    }
    if (typeof window.sessionStorage?.getItem === "function") {
      return window.sessionStorage.getItem(key);
    }
    return null;
  } catch {
    return null;
  }
}

function isPersistentStorage(key: string): boolean {
  try {
    return (
      typeof window !== "undefined" &&
      typeof window.localStorage?.getItem === "function" &&
      window.localStorage.getItem(key) !== null
    );
  } catch {
    return true;
  }
}

function writeStorage(key: string, value: string | null, persistent?: boolean): void {
  try {
    if (typeof window === "undefined") return;
    if (value === null) {
      window.localStorage?.removeItem?.(key);
      window.sessionStorage?.removeItem?.(key);
      return;
    }
    const useLocal = persistent ?? (isPersistentStorage(TOKEN_STORAGE_KEY) || isPersistentStorage(REFRESH_STORAGE_KEY));
    if (useLocal) {
      window.localStorage?.setItem?.(key, value);
      window.sessionStorage?.removeItem?.(key);
    } else {
      window.sessionStorage?.setItem?.(key, value);
      window.localStorage?.removeItem?.(key);
    }
  } catch {
    // Ignore storage unavailability in non-browser/restricted contexts.
  }
}

export function getAccessToken(): string | null {
  return readStorage(TOKEN_STORAGE_KEY);
}

export function setAccessToken(token: string | null, rememberMe?: boolean): void {
  writeStorage(TOKEN_STORAGE_KEY, token, rememberMe);
}

export function getRefreshToken(): string | null {
  return readStorage(REFRESH_STORAGE_KEY);
}

export function setRefreshToken(token: string | null, rememberMe?: boolean): void {
  writeStorage(REFRESH_STORAGE_KEY, token, rememberMe);
}

export function getStoredContextId(): number | null {
  const raw = readStorage(CONTEXT_STORAGE_KEY);
  if (!raw) return null;
  const parsed = Number(raw);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : null;
}

export function setStoredContextId(contextId: number | null, rememberMe?: boolean): void {
  writeStorage(CONTEXT_STORAGE_KEY, contextId !== null ? String(contextId) : null, rememberMe);
}

export function setAuthTokens(
  accessToken: string,
  refreshToken: string,
  contextId: number | null,
  rememberMe: boolean,
): void {
  writeStorage(TOKEN_STORAGE_KEY, accessToken, rememberMe);
  writeStorage(REFRESH_STORAGE_KEY, refreshToken, rememberMe);
  writeStorage(CONTEXT_STORAGE_KEY, contextId !== null ? String(contextId) : null, rememberMe);
}

export function isAuthPersistent(): boolean {
  return isPersistentStorage(REFRESH_STORAGE_KEY) || isPersistentStorage(TOKEN_STORAGE_KEY);
}

export function clearAuthStorage(): void {
  setAccessToken(null);
  setRefreshToken(null);
  setStoredContextId(null);
}

const authExpiredListeners = new Set<() => void>();
let refreshInFlight: Promise<string | null> | null = null;

export function subscribeAuthExpired(listener: () => void): () => void {
  authExpiredListeners.add(listener);
  return () => {
    authExpiredListeners.delete(listener);
  };
}

function notifyAuthExpired(): void {
  for (const listener of authExpiredListeners) {
    listener();
  }
}

export function apiBaseUrl(): string {
  return import.meta.env.VITE_API_BASE_URL ?? "";
}

function buildRequestHeaders(init: RequestInit, tokenOverride?: string | null): Headers {
  const headers = new Headers(init.headers);
  if (!headers.has("Accept")) {
    headers.set("Accept", "application/json");
  }
  if (init.body && !(init.body instanceof FormData) && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const token = tokenOverride !== undefined ? tokenOverride : getAccessToken();
  if (token && (tokenOverride !== undefined || !headers.has("Authorization"))) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  const contextId = getStoredContextId();
  if (contextId !== null && !headers.has("X-Context-Id")) {
    headers.set("X-Context-Id", String(contextId));
  }
  return headers;
}

async function refreshAccessTokenSingleFlight(): Promise<string | null> {
  if (refreshInFlight) {
    return refreshInFlight;
  }

  const refreshToken = getRefreshToken();
  if (!refreshToken) {
    return null;
  }

  refreshInFlight = (async () => {
    try {
      const response = await fetch(`${apiBaseUrl()}/api/v1/auth/refresh`, {
        method: "POST",
        headers: {
          Accept: "application/json",
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          refresh_token: refreshToken,
          context_id: getStoredContextId(),
        } satisfies RefreshRequest),
      });

      if (!response.ok) {
        clearAuthStorage();
        notifyAuthExpired();
        return null;
      }

      const data = (await response.json()) as AuthTokensResponse;
      const keepPersistent = isAuthPersistent();
      setAuthTokens(
        data.access_token,
        data.refresh_token,
        data.active_context?.id ?? getStoredContextId(),
        keepPersistent,
      );
      return data.access_token;
    } catch {
      // Do not clear auth storage on transient network errors.
      return null;
    } finally {
      refreshInFlight = null;
    }
  })();

  return refreshInFlight;
}

export async function apiFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const initialHeaders = new Headers(init.headers);
  const hasCustomAuth = initialHeaders.has("Authorization");
  const isAuthEndpoint =
    path === "/api/v1/auth/login" || path === "/api/v1/auth/refresh";

  let response = await fetch(`${apiBaseUrl()}${path}`, {
    ...init,
    headers: buildRequestHeaders(init),
  });

  if (response.status === 401 && !isAuthEndpoint && !hasCustomAuth && getRefreshToken()) {
    const refreshedToken = await refreshAccessTokenSingleFlight();
    if (refreshedToken) {
      response = await fetch(`${apiBaseUrl()}${path}`, {
        ...init,
        headers: buildRequestHeaders(init, refreshedToken),
      });
    }
  }

  if (!response.ok) {
    const body = (await response.json().catch(() => ({
      code: "http_error",
      error_key: "generic",
      message: response.statusText || "Request failed",
    }))) as ApiErrorBody;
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

export function fetchHealthCheckDiagnostics(): Promise<HealthCheckDashboardResponse> {
  return apiFetch<HealthCheckDashboardResponse>("/api/v1/health_check/diagnostics");
}

export function repairHealthCheckApi(checkKey: string): Promise<HealthCheckRepairResponse> {
  return apiFetch<HealthCheckRepairResponse>(
    `/api/v1/health_check/checks/${encodeURIComponent(checkKey)}/repair`,
    { method: "POST" },
  );
}

export function repairAllHealthChecksApi(): Promise<HealthCheckRepairResponse> {
  return apiFetch<HealthCheckRepairResponse>("/api/v1/health_check/repair_all", {
    method: "POST",
  });
}

export function loginApi(payload: LoginRequest): Promise<AuthTokensResponse> {
  return apiFetch<AuthTokensResponse>("/api/v1/auth/login", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function registerApi(payload: {
  first_name: string;
  last_name: string;
  email: string;
  password: string;
  password_confirmation: string;
  locale?: string;
}): Promise<AuthTokensResponse> {
  return apiFetch<AuthTokensResponse>("/api/v1/auth/register", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function forgotPasswordApi(email: string): Promise<{ status: string }> {
  return apiFetch<{ status: string }>("/api/v1/auth/password/forgot", {
    method: "POST",
    body: JSON.stringify({ email }),
  });
}

export function resetPasswordApi(payload: {
  token: string;
  password: string;
  password_confirmation: string;
}): Promise<{ status: string }> {
  return apiFetch<{ status: string }>("/api/v1/auth/password/reset", {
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

export interface ConversationStreamEvent {
  conversation_public_id: string;
  kind: string;
}

export function subscribeConversationStream(
  onEvent: (event: ConversationStreamEvent) => void,
  signal: AbortSignal,
): void {
  const path = "/api/v1/conversations/stream";
  const sleep = (ms: number) =>
    new Promise<void>((resolve) => {
      if (signal.aborted) {
        resolve();
        return;
      }
      const timer = setTimeout(resolve, ms);
      signal.addEventListener(
        "abort",
        () => {
          clearTimeout(timer);
          resolve();
        },
        { once: true },
      );
    });

  void (async () => {
    let backoffMs = 1000;
    while (!signal.aborted) {
      try {
        const init: RequestInit = {
          method: "GET",
          headers: { Accept: "text/event-stream" },
          signal,
        };
        let response = await fetch(`${apiBaseUrl()}${path}`, {
          ...init,
          headers: buildRequestHeaders(init),
        });

        if (response.status === 401 && getRefreshToken() && !signal.aborted) {
          const refreshedToken = await refreshAccessTokenSingleFlight();
          if (refreshedToken) {
            response = await fetch(`${apiBaseUrl()}${path}`, {
              ...init,
              headers: buildRequestHeaders(init, refreshedToken),
            });
          }
        }

        const contentType = response.headers.get("content-type") ?? "";
        if (!response.ok) {
          if (response.status === 401 || response.status === 403 || response.status === 404) {
            return;
          }
          await sleep(backoffMs);
          backoffMs = Math.min(backoffMs * 2, 5000);
          continue;
        }
        if (!contentType.includes("text/event-stream") || !response.body) {
          return;
        }

        backoffMs = 1000;
        const reader = response.body.getReader();
        const decoder = new TextDecoder();
        let buffer = "";

        while (!signal.aborted) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true }).replace(/\r\n/g, "\n");

          let boundary = buffer.indexOf("\n\n");
          while (boundary !== -1) {
            const rawBlock = buffer.slice(0, boundary);
            buffer = buffer.slice(boundary + 2);
            const dataLines = rawBlock
              .split("\n")
              .filter((line) => line.startsWith("data:"))
              .map((line) => line.slice(5).trimStart());
            if (dataLines.length > 0) {
              try {
                const parsed = JSON.parse(dataLines.join("\n")) as ConversationStreamEvent;
                if (parsed && typeof parsed.conversation_public_id === "string") {
                  onEvent(parsed);
                }
              } catch {
                // Ignore malformed keep-alive/event payloads
              }
            }
            boundary = buffer.indexOf("\n\n");
          }
        }
      } catch {
        if (signal.aborted) return;
      }

      if (!signal.aborted) {
        await sleep(backoffMs);
        backoffMs = Math.min(backoffMs * 2, 5000);
      }
    }
  })();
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

export function getUserBankAccount(id: number): Promise<UserBankAccountDto> {
  return apiFetch<UserBankAccountDto>(`/api/v1/user_bank_accounts/${id}`);
}

export function createUserBankAccountApi(
  payload: CreateUserBankAccountRequest,
): Promise<UserBankAccountDto> {
  return apiFetch<UserBankAccountDto>("/api/v1/user_bank_accounts", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateUserBankAccountApi(
  id: number,
  payload: UpdateUserBankAccountRequest,
): Promise<UserBankAccountDto> {
  return apiFetch<UserBankAccountDto>(`/api/v1/user_bank_accounts/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteUserBankAccountApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/user_bank_accounts/${id}`, {
    method: "DELETE",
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

export function getUserCard(id: number): Promise<UserCardDto> {
  return apiFetch<UserCardDto>(`/api/v1/user_cards/${id}`);
}

export function createUserCardApi(payload: CreateUserCardRequest): Promise<UserCardDto> {
  return apiFetch<UserCardDto>("/api/v1/user_cards", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateUserCardApi(
  id: number,
  payload: UpdateUserCardRequest,
): Promise<UserCardDto> {
  return apiFetch<UserCardDto>(`/api/v1/user_cards/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteUserCardApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/user_cards/${id}`, {
    method: "DELETE",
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

export function updateCardReferenceApi(
  cardId: number,
  refId: number,
  payload: UpdateReferenceRequest,
): Promise<ReferenceDto> {
  return apiFetch<ReferenceDto>(`/api/v1/user_cards/${cardId}/references/${refId}`, {
    method: "PATCH",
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

function csvParam(values?: number[]): string | undefined {
  return values && values.length > 0 ? values.join(",") : undefined;
}

export function listCashTransactions(filters: {
  year?: number;
  month?: number;
  paid?: boolean;
  search?: string;
  user_bank_account_id?: number;
  category_id?: number;
  entity_id?: number;
} = {}): Promise<CashTransactionListResponse> {
  return apiFetch<CashTransactionListResponse>(`/api/v1/cash_transactions${buildQuery(filters)}`);
}

export function listCashInstallmentIndex(filters: {
  year?: number;
  month?: number;
  month_years?: number[];
  all_month_years?: boolean;
  paid_state?: "all" | "paid" | "pending" | "overdue";
  search?: string;
  user_bank_account_id?: number;
  category_ids?: number[];
  entity_ids?: number[];
  from_ct_price?: number;
  to_ct_price?: number;
  from_price?: number;
  to_price?: number;
  from_installments_count?: number;
  to_installments_count?: number;
  from_date?: string;
  to_date?: string;
  exchange_bound_type?: string;
  sort?: string;
  direction?: string;
} = {}): Promise<CashInstallmentIndexResponse> {
  return apiFetch<CashInstallmentIndexResponse>(
    `/api/v1/cash_installments${buildQuery({
      ...filters,
      all_month_years: filters.all_month_years ? true : undefined,
      paid_state:
        filters.paid_state && filters.paid_state !== "all" ? filters.paid_state : undefined,
      month_years: csvParam(filters.month_years),
      category_ids: csvParam(filters.category_ids),
      entity_ids: csvParam(filters.entity_ids),
    })}`,
  );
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

export function payMultipleCashInstallmentsApi(payload: {
  installment_ids: number[];
  date: string;
  price_cents?: number;
  split_installment_id?: number;
}): Promise<{ updated_count: number }> {
  return apiFetch<{ updated_count: number }>("/api/v1/cash_installments/pay_multiple", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function transferMultipleCashInstallmentsApi(payload: {
  installment_ids: number[];
  reference_date: string;
  date: string;
}): Promise<{ updated_count: number }> {
  return apiFetch<{ updated_count: number }>("/api/v1/cash_installments/transfer_multiple", {
    method: "POST",
    body: JSON.stringify(payload),
  });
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
  category_id?: number;
  entity_id?: number;
} = {}): Promise<CardTransactionListResponse> {
  return apiFetch<CardTransactionListResponse>(`/api/v1/card_transactions${buildQuery(filters)}`);
}

export function listCardInstallmentIndex(filters: {
  user_card_id?: number;
  card_transaction_ids?: number[];
  year?: number;
  month?: number;
  month_years?: number[];
  all_month_years?: boolean;
  paid?: boolean;
  search?: string;
  category_ids?: number[];
  entity_ids?: number[];
  from_ct_price?: number;
  to_ct_price?: number;
  from_price?: number;
  to_price?: number;
  from_installments_count?: number;
  to_installments_count?: number;
  exchange_bound_type?: string;
  sort?: string;
  direction?: string;
} = {}): Promise<CardInstallmentIndexResponse> {
  return apiFetch<CardInstallmentIndexResponse>(
    `/api/v1/card_installments${buildQuery({
      ...filters,
      all_month_years: filters.all_month_years ? true : undefined,
      card_transaction_ids: csvParam(filters.card_transaction_ids),
      month_years: csvParam(filters.month_years),
      category_ids: csvParam(filters.category_ids),
      entity_ids: csvParam(filters.entity_ids),
    })}`,
  );
}

export function payCardInAdvanceApi(
  payload: PayCardInAdvanceRequest,
): Promise<CardTransactionDetailResponse> {
  return apiFetch<CardTransactionDetailResponse>("/api/v1/card_transactions/pay_in_advance", {
    method: "POST",
    body: JSON.stringify(payload),
  });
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

export function getEntity(id: number): Promise<EntityDto> {
  return apiFetch<EntityDto>(`/api/v1/entities/${id}`);
}

export function createEntityApi(payload: CreateEntityRequest): Promise<EntityDto> {
  return apiFetch<EntityDto>("/api/v1/entities", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateEntityApi(
  id: number,
  payload: UpdateEntityRequest,
): Promise<EntityDto> {
  return apiFetch<EntityDto>(`/api/v1/entities/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteEntityApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/entities/${id}`, {
    method: "DELETE",
  });
}

export function previewEntityMergeApi(
  sourceId: number,
  payload: EntityMergePreviewRequest,
): Promise<EntityMergePlanDto> {
  return apiFetch<EntityMergePlanDto>(`/api/v1/entities/${sourceId}/merge/preview`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function applyEntityMergeApi(
  sourceId: number,
  payload: EntityMergeApplyRequest,
): Promise<EntityMergeApplyResponseDto> {
  return apiFetch<EntityMergeApplyResponseDto>(`/api/v1/entities/${sourceId}/merge`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listBudgets(filters: {
  year?: number;
  month?: number;
  month_years?: number[];
  all_month_years?: boolean;
  use_default_period?: boolean;
  search?: string;
  category_ids?: number[];
  entity_ids?: number[];
} = {}): Promise<BudgetListResponse> {
  return apiFetch<BudgetListResponse>(
    `/api/v1/budgets${buildQuery({
      year: filters.year,
      month: filters.month,
      month_years: csvParam(filters.month_years),
      all_month_years: filters.all_month_years ? true : undefined,
      use_default_period: filters.use_default_period ? true : undefined,
      search: filters.search,
      category_ids: csvParam(filters.category_ids),
      entity_ids: csvParam(filters.entity_ids),
    })}`,
  );
}

export function fetchBudget(id: number): Promise<BudgetDto> {
  return apiFetch<BudgetDto>(`/api/v1/budgets/${id}`);
}

export function bulkBudgetsApi(payload: BulkBudgetsRequest): Promise<BulkBudgetsResponse> {
  return apiFetch<BulkBudgetsResponse>("/api/v1/budgets/bulk", {
    method: "POST",
    body: JSON.stringify(payload),
  });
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

export function fetchBalanceOverview(): Promise<BalanceOverviewResponse> {
  return apiFetch<BalanceOverviewResponse>("/api/v1/balances/overview");
}

export function listEntityTransactions(
  transactableType: string,
  transactableId: number,
): Promise<EntityTransactionListResponse> {
  return apiFetch<EntityTransactionListResponse>(
    `/api/v1/entity_transactions?transactable_type=${encodeURIComponent(transactableType)}&transactable_id=${transactableId}`,
  );
}

export function upsertEntityTransactionApi(
  payload: UpsertEntityTransactionRequest,
): Promise<EntityTransactionDto> {
  return apiFetch<EntityTransactionDto>("/api/v1/entity_transactions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function deleteEntityTransactionApi(
  id: number,
  confirmHistory = false,
): Promise<void> {
  return apiFetch<void>(
    `/api/v1/entity_transactions/${id}${confirmHistory ? "?historical_correction_confirmation=true" : ""}`,
    { method: "DELETE" },
  );
}

export function executeMessageActionApi(
  conversationPublicId: string,
  messageId: number,
  payload: ExecuteMessageActionRequest,
): Promise<MessageActionOutcomeDto> {
  return apiFetch<MessageActionOutcomeDto>(
    `/api/v1/conversations/${encodeURIComponent(conversationPublicId)}/messages/${messageId}/actions`,
    {
      method: "POST",
      body: JSON.stringify(payload),
    },
  );
}

export function listInvestmentTypes(): Promise<InvestmentTypeDto[]> {
  return apiFetch<InvestmentTypeDto[]>("/api/v1/investment_types");
}

export function listInvestments(filters: {
  search?: string;
  user_bank_account_ids?: number[];
  investment_type_ids?: number[];
  month_years?: number[];
  all_month_years?: boolean;
  use_default_period?: boolean;
} = {}): Promise<InvestmentListResponse> {
  return apiFetch<InvestmentListResponse>(
    `/api/v1/investments${buildQuery({
      search: filters.search,
      user_bank_account_ids: csvParam(filters.user_bank_account_ids),
      investment_type_ids: csvParam(filters.investment_type_ids),
      month_years: csvParam(filters.month_years),
      all_month_years: filters.all_month_years ? true : undefined,
      use_default_period: filters.use_default_period ? true : undefined,
    })}`,
  );
}

export function fetchInvestment(id: number): Promise<InvestmentDto> {
  return apiFetch<InvestmentDto>(`/api/v1/investments/${id}`);
}

export function createInvestmentApi(payload: CreateInvestmentRequest): Promise<InvestmentDto> {
  return apiFetch<InvestmentDto>("/api/v1/investments", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateInvestmentApi(
  id: number,
  payload: UpdateInvestmentRequest,
): Promise<InvestmentDto> {
  return apiFetch<InvestmentDto>(`/api/v1/investments/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteInvestmentApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/investments/${id}`, {
    method: "DELETE",
  });
}

export function listPiggyBanks(): Promise<PiggyBankListResponse> {
  return apiFetch<PiggyBankListResponse>("/api/v1/piggy_banks");
}

export function createPiggyBankApi(payload: CreatePiggyBankRequest): Promise<PiggyBankDto> {
  return apiFetch<PiggyBankDto>("/api/v1/piggy_banks", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updatePiggyBankApi(
  id: number,
  payload: UpdatePiggyBankRequest,
): Promise<PiggyBankDto> {
  return apiFetch<PiggyBankDto>(`/api/v1/piggy_banks/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deletePiggyBankApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/piggy_banks/${id}`, { method: "DELETE" });
}

export function previewReconciliationApi(
  payload: PreviewReconciliationRequest,
): Promise<ReconciliationPlanDto> {
  return apiFetch<ReconciliationPlanDto>("/api/v1/piggy_bank_reconciliations/preview", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function applyReconciliationApi(
  payload: ApplyReconciliationRequest,
): Promise<ReconciliationApplyResponseDto> {
  return apiFetch<ReconciliationApplyResponseDto>("/api/v1/piggy_bank_reconciliations/apply", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listAuditOperations(limit = 50): Promise<AuditOperationListResponse> {
  return apiFetch<AuditOperationListResponse>(`/api/v1/audit_operations?limit=${limit}`);
}

export function getAuditOperation(id: string): Promise<AuditOperationDetailResponse> {
  return apiFetch<AuditOperationDetailResponse>(
    `/api/v1/audit_operations/${encodeURIComponent(id)}`,
  );
}

export function listAuditVersions(filters: {
  item_type?: string;
  item_id?: number;
  limit?: number;
} = {}): Promise<AuditVersionListResponse> {
  return apiFetch<AuditVersionListResponse>(`/api/v1/audit_versions${buildQuery(filters)}`);
}

export function previewRollbackApi(operationId: string): Promise<RollbackPreviewDto> {
  return apiFetch<RollbackPreviewDto>(
    `/api/v1/audit_operations/${encodeURIComponent(operationId)}/rollback/preview`,
    { method: "POST" },
  );
}

export function executeRollbackApi(
  operationId: string,
  payload: ExecuteRollbackRequest,
): Promise<RollbackExecuteDto> {
  return apiFetch<RollbackExecuteDto>(
    `/api/v1/audit_operations/${encodeURIComponent(operationId)}/rollback`,
    {
      method: "POST",
      body: JSON.stringify(payload),
    },
  );
}

export function updateCategoryApi(
  id: number,
  payload: UpdateCategoryRequest,
): Promise<CategoryDto> {
  return apiFetch<CategoryDto>(`/api/v1/categories/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function deleteCategoryApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/categories/${id}`, { method: "DELETE" });
}

export function previewCategoryMergeApi(
  sourceId: number,
  payload: CategoryMergePreviewRequest,
): Promise<CategoryMergePlanDto> {
  return apiFetch<CategoryMergePlanDto>(`/api/v1/categories/${sourceId}/merge/preview`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function applyCategoryMergeApi(
  sourceId: number,
  payload: CategoryMergeApplyRequest,
): Promise<CategoryMergeApplyResponseDto> {
  return apiFetch<CategoryMergeApplyResponseDto>(`/api/v1/categories/${sourceId}/merge`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listLineItems(
  transactableType: string,
  transactableId: number,
): Promise<LineItemListResponse> {
  return apiFetch<LineItemListResponse>(
    `/api/v1/line_items?transactable_type=${encodeURIComponent(transactableType)}&transactable_id=${transactableId}`,
  );
}

export function replaceLineItemsApi(
  payload: ReplaceLineItemsRequest,
): Promise<LineItemListResponse> {
  return apiFetch<LineItemListResponse>("/api/v1/line_items", {
    method: "PUT",
    body: JSON.stringify(payload),
  });
}

export function listSubscriptions(filters: {
  status?: string;
  kind?: string;
  search?: string;
  category_ids?: number[];
  entity_ids?: number[];
} = {}): Promise<SubscriptionListResponse> {
  return apiFetch<SubscriptionListResponse>(
    `/api/v1/subscriptions${buildQuery({
      status: filters.status,
      kind: filters.kind,
      search: filters.search,
      category_ids: csvParam(filters.category_ids),
      entity_ids: csvParam(filters.entity_ids),
    })}`,
  );
}

export function getSubscriptionDetail(id: number): Promise<SubscriptionDetailResponse> {
  return apiFetch<SubscriptionDetailResponse>(`/api/v1/subscriptions/${id}`);
}

export function createSubscriptionApi(
  payload: CreateSubscriptionRequest,
): Promise<SubscriptionDto> {
  return apiFetch<SubscriptionDto>("/api/v1/subscriptions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateSubscriptionApi(
  id: number,
  payload: UpdateSubscriptionRequest,
): Promise<SubscriptionDto> {
  return apiFetch<SubscriptionDto>(`/api/v1/subscriptions/${id}`, {
    method: "PATCH",
    body: JSON.stringify(payload),
  });
}

export function transitionSubscriptionApi(
  id: number,
  payload: TransitionSubscriptionRequest,
): Promise<SubscriptionDto> {
  return apiFetch<SubscriptionDto>(`/api/v1/subscriptions/${id}/transition`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function attachSubscriptionTransactionsApi(
  id: number,
  payload: AttachSubscriptionTransactionsRequest,
): Promise<SubscriptionDto> {
  return apiFetch<SubscriptionDto>(`/api/v1/subscriptions/${id}/attach`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function bulkUpdateSubscriptionsApi(
  payload: BulkUpdateSubscriptionsRequest,
): Promise<BulkUpdateSubscriptionsResponse> {
  return apiFetch<BulkUpdateSubscriptionsResponse>("/api/v1/subscriptions/bulk", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function deleteSubscriptionApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/subscriptions/${id}`, { method: "DELETE" });
}

export function listAttachments(
  recordType: string,
  recordId: number,
): Promise<AttachmentListResponse> {
  return apiFetch<AttachmentListResponse>(
    `/api/v1/attachments${buildQuery({ record_type: recordType, record_id: recordId })}`,
  );
}

export function uploadAttachmentApi(
  recordType: string,
  recordId: number,
  file: File,
  name?: string,
): Promise<AttachmentDto> {
  const form = new FormData();
  form.set("record_type", recordType);
  form.set("record_id", String(recordId));
  if (name) form.set("name", name);
  form.set("file", file);
  return apiFetch<AttachmentDto>("/api/v1/attachments", { method: "POST", body: form });
}

export function deleteAttachmentApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/attachments/${id}`, { method: "DELETE" });
}

export async function fetchAttachmentBlob(id: number, variant?: "thumb"): Promise<Blob> {
  const path = `/api/v1/attachments/${id}${variant ? `?variant=${encodeURIComponent(variant)}` : ""}`;
  const init: RequestInit = { method: "GET", headers: { Accept: "*/*" } };
  let response = await fetch(`${apiBaseUrl()}${path}`, {
    ...init,
    headers: buildRequestHeaders(init),
  });

  if (response.status === 401 && getRefreshToken()) {
    const refreshedToken = await refreshAccessTokenSingleFlight();
    if (refreshedToken) {
      response = await fetch(`${apiBaseUrl()}${path}`, {
        ...init,
        headers: buildRequestHeaders(init, refreshedToken),
      });
    }
  }

  if (!response.ok) {
    const body = (await response.json().catch(() => ({
      code: "http_error",
      error_key: "generic",
      message: response.statusText || "Request failed",
    }))) as ApiErrorBody;
    throw new ApiClientError(response.status, body);
  }

  return response.blob();
}

export function parseFiscalFileApi(file: File): Promise<FiscalParseResponse> {
  const form = new FormData();
  form.set("file", file);
  return apiFetch<FiscalParseResponse>("/api/v1/fiscal_imports/parse", {
    method: "POST",
    body: form,
  });
}

export function parseFiscalSourceApi(
  payload: ParseFiscalImportRequest,
): Promise<FiscalParseResponse> {
  return apiFetch<FiscalParseResponse>("/api/v1/fiscal_imports/parse", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function listFiscalDrafts(): Promise<FiscalReceiptDraftListResponse> {
  return apiFetch<FiscalReceiptDraftListResponse>("/api/v1/fiscal_drafts");
}

export function getFiscalDraft(id: number): Promise<FiscalReceiptDraftDto> {
  return apiFetch<FiscalReceiptDraftDto>(`/api/v1/fiscal_drafts/${id}`);
}

export function linkFiscalDocumentApi(payload: {
  access_key: string;
  transactable_type: "CashTransaction" | "CardTransaction";
  transactable_id: number;
}): Promise<{ id: number; access_key: string; transactable_type: string; transactable_id: number }> {
  return apiFetch("/api/v1/fiscal_document_links", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function createFiscalDraftApi(
  payload: CreateFiscalReceiptDraftRequest,
): Promise<FiscalReceiptDraftDto> {
  return apiFetch<FiscalReceiptDraftDto>("/api/v1/fiscal_drafts", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function retryFiscalDraftOcrApi(id: number): Promise<FiscalReceiptDraftDto> {
  return apiFetch<FiscalReceiptDraftDto>(`/api/v1/fiscal_drafts/${id}/retry_ocr`, {
    method: "POST",
  });
}

export function convertFiscalDraftCashApi(
  id: number,
  payload: ConvertFiscalDraftRequest,
): Promise<ConvertFiscalDraftResponse> {
  return apiFetch<ConvertFiscalDraftResponse>(`/api/v1/fiscal_drafts/${id}/convert_cash`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function convertFiscalDraftCardApi(
  id: number,
  payload: ConvertFiscalDraftRequest,
): Promise<ConvertFiscalDraftResponse> {
  return apiFetch<ConvertFiscalDraftResponse>(`/api/v1/fiscal_drafts/${id}/convert_card`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function deleteFiscalDraftApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/fiscal_drafts/${id}`, { method: "DELETE" });
}

export function queueOcrUploadApi(file: File): Promise<OcrQueuedResponse> {
  const form = new FormData();
  form.set("file", file);
  return apiFetch<OcrQueuedResponse>("/api/v1/fiscal_drafts/ocr_upload", {
    method: "POST",
    body: form,
  });
}

export function fetchApiContract(): Promise<ApiContractResponse> {
  return apiFetch<ApiContractResponse>("/api/v1/contract");
}

export function listPushSubscriptions(): Promise<PushSubscriptionListResponse> {
  return apiFetch<PushSubscriptionListResponse>("/api/v1/push_subscriptions");
}

export function upsertPushSubscriptionApi(
  payload: UpsertPushSubscriptionRequest,
): Promise<PushSubscriptionDto> {
  return apiFetch<PushSubscriptionDto>("/api/v1/push_subscriptions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function deletePushSubscriptionApi(id: number): Promise<void> {
  return apiFetch<void>(`/api/v1/push_subscriptions/${id}`, { method: "DELETE" });
}

export function fetchDuePayments(): Promise<DuePaymentsResponse> {
  return apiFetch<DuePaymentsResponse>("/api/v1/reminders/due_payments");
}

export function previewAllocationMutationApi(
  payload: AllocationMutationRequest,
): Promise<AllocationMutationPreviewDto> {
  return apiFetch<AllocationMutationPreviewDto>("/api/v1/allocation_mutations/preview", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function applyAllocationMutationApi(
  payload: ApplyAllocationMutationRequest,
): Promise<AllocationMutationApplyResponseDto> {
  return apiFetch<AllocationMutationApplyResponseDto>("/api/v1/allocation_mutations/apply", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export interface LedgerShareDto {
  public_id: string;
  entity_id: number;
  context_id: number;
  state: string;
  expires_at: string | null;
  revoked_at: string | null;
  last_accessed_at: string | null;
  access_count: number;
  created_at: string;
}

export interface LedgerShareListResponse {
  shares: LedgerShareDto[];
}

export interface LedgerShareTokenResponse {
  share: LedgerShareDto;
  token: string;
  share_path: string;
}

export interface SharedLedgerMonthDto {
  month_year: number;
  count: number;
  total_cents: number;
}

export interface SharedLedgerRowDto {
  installment_id: number;
  transaction_id: number;
  date: string;
  description: string;
  comment: string | null;
  number: number;
  total_installments: number;
  price_cents: number;
  paid: boolean;
  category_names: string[];
  categories?: TxCategoryChipDto[];
  entities?: TxEntityChipDto[];
  owner_label: string | null;
}

export interface SharedLedgerBookResponse {
  entity_name: string;
  entity_avatar_name: string;
  entity_public_id: string;
  kind: "cash" | "card" | string;
  is_external_share: boolean;
  months: SharedLedgerMonthDto[];
  selected_month_year: number | null;
  total_count: number;
  total_cents: number;
  page: number;
  per_page: number;
  rows: SharedLedgerRowDto[];
}

export interface SharedLedgerQueryParams {
  kind?: "cash" | "card";
  month_year?: number;
  month_years?: number[];
  all_months?: boolean;
  search?: string;
  paid?: boolean;
  pending?: boolean;
  page?: number;
  per_page?: number;
}

function buildSharedLedgerQuery(params: SharedLedgerQueryParams = {}): string {
  const sp = new URLSearchParams();
  if (params.kind) sp.set("kind", params.kind);
  if (params.all_months) sp.set("all_months", "true");
  else if (params.month_years && params.month_years.length > 0) {
    sp.set("month_years", params.month_years.join(","));
  } else if (params.month_year) {
    sp.set("month_year", String(params.month_year));
  }
  if (params.search?.trim()) sp.set("search", params.search.trim());
  if (params.paid !== undefined) sp.set("paid", String(params.paid));
  if (params.pending !== undefined) sp.set("pending", String(params.pending));
  if (params.page) sp.set("page", String(params.page));
  if (params.per_page) sp.set("per_page", String(params.per_page));
  const qs = sp.toString();
  return qs ? `?${qs}` : "";
}

export function listEntityLedgerShares(entityId: number): Promise<LedgerShareListResponse> {
  return apiFetch<LedgerShareListResponse>(`/api/v1/entities/${entityId}/ledger_shares`);
}

export function createEntityLedgerShare(
  entityId: number,
  expiresAt?: string | null,
): Promise<LedgerShareTokenResponse> {
  return apiFetch<LedgerShareTokenResponse>(`/api/v1/entities/${entityId}/ledger_shares`, {
    method: "POST",
    body: JSON.stringify(expiresAt ? { expires_at: expiresAt } : {}),
  });
}

export function rotateEntityLedgerShare(
  entityId: number,
  publicId: string,
): Promise<LedgerShareTokenResponse> {
  return apiFetch<LedgerShareTokenResponse>(
    `/api/v1/entities/${entityId}/ledger_shares/${publicId}/rotate`,
    { method: "PATCH" },
  );
}

export function revokeEntityLedgerShare(
  entityId: number,
  publicId: string,
): Promise<LedgerShareDto> {
  return apiFetch<LedgerShareDto>(`/api/v1/entities/${entityId}/ledger_shares/${publicId}`, {
    method: "DELETE",
  });
}

export async function fetchPublicAliasLedger(
  alias: string,
  params: SharedLedgerQueryParams = {},
): Promise<SharedLedgerBookResponse> {
  const res = await fetch(
    `${apiBaseUrl()}/api/v1/public/ledgers/alias/${encodeURIComponent(alias)}${buildSharedLedgerQuery(params)}`,
    { headers: { Accept: "application/json" } },
  );
  if (!res.ok) {
    throw new ApiClientError(res.status, {
      code: res.status === 404 ? "not_found" : "internal",
      error_key: "shared_ledger_unavailable",
    });
  }
  return (await res.json()) as SharedLedgerBookResponse;
}

export async function fetchExternalSharedLedger(
  shareToken: string,
  params: SharedLedgerQueryParams = {},
): Promise<SharedLedgerBookResponse> {
  const res = await fetch(
    `${apiBaseUrl()}/api/v1/public/ledgers/shared/${encodeURIComponent(shareToken)}${buildSharedLedgerQuery(params)}`,
    { headers: { Accept: "application/json" } },
  );
  if (!res.ok) {
    throw new ApiClientError(res.status, {
      code: res.status === 404 ? "not_found" : "internal",
      error_key: "shared_ledger_unavailable",
    });
  }
  return (await res.json()) as SharedLedgerBookResponse;
}

export function fetchInternalEntityLedger(
  entityPublicId: string,
  params: SharedLedgerQueryParams = {},
): Promise<SharedLedgerBookResponse> {
  return apiFetch<SharedLedgerBookResponse>(
    `/api/v1/ledgers/internal/${encodeURIComponent(entityPublicId)}${buildSharedLedgerQuery(params)}`,
  );
}
