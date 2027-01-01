import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ApiClientError,
  apiFetch,
  getAccessToken,
  getRefreshToken,
  getStoredContextId,
  setAccessToken,
  setRefreshToken,
  setStoredContextId,
  subscribeAuthExpired,
} from "@/lib/api";

function jsonResp(payload: unknown, status = 200) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("apiFetch auto-refresh on 401", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("refreshes expired access token with stored context_id, persists rotated tokens, and retries once", async () => {
    setAccessToken("expired-access");
    setRefreshToken("valid-refresh");
    setStoredContextId(42);

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      const headers = new Headers(init?.headers);
      if (url.endsWith("/api/v1/auth/refresh")) {
        expect(init?.method).toBe("POST");
        expect(JSON.parse(String(init?.body))).toEqual({
          refresh_token: "valid-refresh",
          context_id: 42,
        });
        return jsonResp({
          access_token: "fresh-access",
          refresh_token: "fresh-refresh",
          token_type: "Bearer",
          expires_in: 900,
          user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
          active_context: { id: 42, name: "Main", main: true, archived: false },
        });
      }
      if (url.endsWith("/api/v1/auth/me")) {
        if (headers.get("Authorization") === "Bearer fresh-access") {
          return jsonResp({ user: { id: 1 } });
        }
        return jsonResp(
          { code: "unauthorized", error_key: "invalid_token", message: "Expired" },
          401,
        );
      }
      return jsonResp({}, 404);
    });

    const result = await apiFetch<{ user: { id: number } }>("/api/v1/auth/me");
    expect(result).toEqual({ user: { id: 1 } });
    expect(getAccessToken()).toBe("fresh-access");
    expect(getRefreshToken()).toBe("fresh-refresh");
    expect(getStoredContextId()).toBe(42);
    expect(fetchSpy).toHaveBeenCalledTimes(3);
  });

  it("deduplicates concurrent 401 refreshes into a single /api/v1/auth/refresh request", async () => {
    setAccessToken("expired-access");
    setRefreshToken("valid-refresh");

    let refreshCount = 0;
    vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      const headers = new Headers(init?.headers);
      if (url.endsWith("/api/v1/auth/refresh")) {
        refreshCount += 1;
        return new Promise((resolve) => {
          setTimeout(() => {
            resolve(
              new Response(
                JSON.stringify({
                  access_token: "shared-fresh-access",
                  refresh_token: "shared-fresh-refresh",
                  token_type: "Bearer",
                  expires_in: 900,
                  user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
                  active_context: null,
                }),
                { status: 200, headers: { "Content-Type": "application/json" } },
              ),
            );
          }, 10);
        });
      }
      if (headers.get("Authorization") === "Bearer shared-fresh-access") {
        return jsonResp({ path: url });
      }
      return jsonResp(
        { code: "unauthorized", error_key: "invalid_token", message: "Expired" },
        401,
      );
    });

    const [a, b] = await Promise.all([
      apiFetch<{ path: string }>("/api/v1/categories"),
      apiFetch<{ path: string }>("/api/v1/entities"),
    ]);

    expect(a.path).toContain("/api/v1/categories");
    expect(b.path).toContain("/api/v1/entities");
    expect(refreshCount).toBe(1);
  });

  it("clears auth storage and notifies subscribeAuthExpired when refresh fails", async () => {
    setAccessToken("expired-access");
    setRefreshToken("revoked-refresh");
    setStoredContextId(7);

    const onExpired = vi.fn();
    const unsubscribe = subscribeAuthExpired(onExpired);

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/refresh")) {
        return jsonResp(
          { code: "unauthorized", error_key: "invalid_token", message: "Invalid refresh" },
          401,
        );
      }
      return jsonResp(
        { code: "unauthorized", error_key: "invalid_token", message: "Expired" },
        401,
      );
    });

    await expect(apiFetch("/api/v1/auth/me")).rejects.toBeInstanceOf(ApiClientError);
    expect(getAccessToken()).toBeNull();
    expect(getRefreshToken()).toBeNull();
    expect(getStoredContextId()).toBeNull();
    expect(onExpired).toHaveBeenCalledTimes(1);

    unsubscribe();
  });

  it("does not call /api/v1/auth/refresh on login 401 or when no refresh token is stored", async () => {
    setAccessToken("only-access");

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(() =>
      jsonResp(
        { code: "unauthorized", error_key: "invalid_credentials", message: "Unauthorized" },
        401,
      ),
    );

    await expect(
      apiFetch("/api/v1/auth/login", { method: "POST", body: "{}" }),
    ).rejects.toBeInstanceOf(ApiClientError);
    await expect(apiFetch("/api/v1/auth/me")).rejects.toBeInstanceOf(ApiClientError);

    expect(
      fetchSpy.mock.calls.some(([u]) => String(u).includes("/api/v1/auth/refresh")),
    ).toBe(false);
  });
});
