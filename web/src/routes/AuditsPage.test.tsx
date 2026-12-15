import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { AuditsPage } from "@/routes/AuditsPage";

describe("AuditsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders audit operations with rollback preview action", async () => {
    setAccessToken("test-token");

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
              profile: {
                display_name: "Alice",
                first_name: "Alice",
                last_name: null,
                locale: "en",
                timezone: "UTC",
                sex: "not_specified",
              },
              preference: null,
              active_context: null,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            operations: [
              {
                id: "11111111-1111-1111-1111-111111111111",
                actor_id: 1,
                context_id: 1,
                request_id: null,
                source: "api",
                result: "committed",
                parent_operation_id: null,
                rollback_of_operation_id: null,
                selected_version_id: null,
                metadata: { action: "create_piggy_bank" },
                created_at: "2026-12-15T10:00:00",
              },
            ],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <AuditsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Audit & Rollback Explorer")).toBeInTheDocument();
      expect(screen.getByText("11111111-1111-1111-1111-111111111111")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Preview Rollback" })).toBeInTheDocument();
    });
  });
});
