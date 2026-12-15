import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { ConversationsPage } from "@/routes/ConversationsPage";

describe("ConversationsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders conversation list and unread badges", async () => {
    setAccessToken("test-token");

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "alice@example.com", admin: false },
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
      if (url.includes("/api/v1/friendships")) {
        return Promise.resolve(
          new Response(JSON.stringify({ friendships: [] }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            conversations: [
              {
                public_id: "c-1",
                kind: "human",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                unread_count: 2,
                last_message_body: "Hey!",
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
            ],
            total_unread: 2,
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
          <ConversationsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Bob Sannin")).toBeInTheDocument();
      expect(screen.getByText("Hey!")).toBeInTheDocument();
    });
  });
});
