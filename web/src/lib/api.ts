import type { ApiErrorBody } from "@/types/generated/ApiErrorBody";
import type { AuthTokensResponse } from "@/types/generated/AuthTokensResponse";
import type { ContextDto } from "@/types/generated/ContextDto";
import type { ContextListResponse } from "@/types/generated/ContextListResponse";
import type { ConversationDetailResponse } from "@/types/generated/ConversationDetailResponse";
import type { ConversationListResponse } from "@/types/generated/ConversationListResponse";
import type { ConversationSummaryDto } from "@/types/generated/ConversationSummaryDto";
import type { CreateContextRequest } from "@/types/generated/CreateContextRequest";
import type { CreateFriendshipRequest } from "@/types/generated/CreateFriendshipRequest";
import type { FriendshipDto } from "@/types/generated/FriendshipDto";
import type { FriendshipListResponse } from "@/types/generated/FriendshipListResponse";
import type { HealthResponse } from "@/types/generated/HealthResponse";
import type { LoginRequest } from "@/types/generated/LoginRequest";
import type { MeResponse } from "@/types/generated/MeResponse";
import type { MessageDto } from "@/types/generated/MessageDto";
import type { ProfileBundleResponse } from "@/types/generated/ProfileBundleResponse";
import type { ReadinessResponse } from "@/types/generated/ReadinessResponse";
import type { RefreshRequest } from "@/types/generated/RefreshRequest";
import type { ResolveConversationRequest } from "@/types/generated/ResolveConversationRequest";
import type { SendMessageRequest } from "@/types/generated/SendMessageRequest";
import type { SwitchContextResponse } from "@/types/generated/SwitchContextResponse";
import type { UpdateFriendshipRequest } from "@/types/generated/UpdateFriendshipRequest";
import type { UpdateProfileRequest } from "@/types/generated/UpdateProfileRequest";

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
