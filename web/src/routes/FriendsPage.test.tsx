import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { FriendsPage } from "@/routes/FriendsPage";

describe("FriendsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders friendships with state and actions", async () => {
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
            friendships: [
              {
                public_id: "f-1",
                state: "pending",
                is_requester: false,
                auto_accept_actionable_messages: false,
                counterpart: {
                  id: 2,
                  public_id: "u2",
                  email: "bob@example.com",
                  display_name: "Bob Sannin",
                },
                created_at: "2026-12-15T10:00:00Z",
                updated_at: "2026-12-15T10:00:00Z",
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
          <FriendsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Bob Sannin")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Accept" })).toBeInTheDocument();
    });
  });
});
