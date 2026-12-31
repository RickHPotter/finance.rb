import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LiveSyncController } from "@/components/LiveSyncController";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { ConversationsPage } from "@/routes/ConversationsPage";

const SAMPLE_HEADERS = JSON.stringify({
  version: "message_notification_v2",
  event: {
    action: "create",
    receiver_first_name: "Alice",
    transaction_type: "CashTransaction",
    details: {
      transaction_label: "Cash Transaction",
      description: "CIMENTO",
      date: "2026-12-11T12:47:00-03:00",
      reference_month_year: "12/2026",
      price: -15000,
      installments_count: 1,
      installments: [{ number: 1, date: "2026-12-11", price: -15000 }],
    },
  },
});

describe("ConversationsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders all 6 inbox filters, formats notification previews, hides composer on assistant threads, and dispatches actionable message actions", async () => {
    setAccessToken("test-token");

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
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
      if (url.endsWith("/api/v1/conversations/stream")) {
        return Promise.resolve(new Response(null, { status: 204 }));
      }
      if (url.endsWith("/api/v1/conversations/c-assist")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              conversation: {
                public_id: "c-assist",
                kind: "assistant",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 1,
                last_message_body: "notification:create",
                last_message_kind: "transaction_notification",
                last_message_headers: SAMPLE_HEADERS,
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
              messages: [
                {
                  id: 337,
                  user_id: 2,
                  author_email: "bob@example.com",
                  author_display_name: "Bob Sannin",
                  body: "notification:create",
                  headers: SAMPLE_HEADERS,
                  kind: "transaction_notification",
                  action_state: "pending",
                  auto_applied: false,
                  applied_at: null,
                  reverted_at: null,
                  superseded_by_id: null,
                  reference_transactable_type: "CashTransaction",
                  reference_transactable_id: 99,
                  created_at: "2026-12-15T10:00:00Z",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/conversations/c-human")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              conversation: {
                public_id: "c-human",
                kind: "human",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 0,
                last_message_body: "Hey!",
                last_message_kind: "human",
                last_message_headers: null,
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
              messages: [
                {
                  id: 12,
                  user_id: 2,
                  author_email: "bob@example.com",
                  author_display_name: "Bob Sannin",
                  body: "Hey!",
                  headers: null,
                  kind: "human",
                  action_state: null,
                  auto_applied: false,
                  applied_at: null,
                  reverted_at: null,
                  superseded_by_id: null,
                  reference_transactable_type: null,
                  reference_transactable_id: null,
                  created_at: "2026-12-15T10:00:00Z",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (
        url.endsWith("/api/v1/conversations/c-assist/messages/337/actions") &&
        init?.method === "POST"
      ) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              message_id: 337,
              action: "apply",
              outcome: "succeeded",
              resulting_state: "accepted",
              error_code: null,
              audit_operation_id: null,
              local_cash_transaction_id: 500,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            conversations: [
              {
                public_id: "c-assist",
                kind: "assistant",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 1,
                last_message_body: "notification:create",
                last_message_kind: "transaction_notification",
                last_message_headers: SAMPLE_HEADERS,
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
              {
                public_id: "c-human",
                kind: "human",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 0,
                last_message_body: "Hey!",
                last_message_kind: "human",
                last_message_headers: null,
                last_message_at: "2026-12-14T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
            ],
            total_unread: 1,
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
          <LiveSyncController />
          <ConversationsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Active" }).className).toContain("bg-primary");
      expect(screen.getByRole("button", { name: "Unread" }).className).not.toContain("bg-rose-600");
      expect(screen.getByRole("button", { name: "Human" }).className).toContain("bg-primary");
      expect(screen.getByRole("button", { name: "Assistant" }).className).toContain(
        "bg-amber-500",
      );
      expect(screen.getByRole("button", { name: "Archived" }).className).not.toContain(
        "bg-sky-600",
      );
      expect(screen.getByRole("button", { name: "Muted" }).className).not.toContain(
        "bg-violet-600",
      );
      const avatars = screen.getAllByAltText("Bob Sannin");
      expect(avatars[0]).toHaveAttribute("src", "/avatars/people/21.png");
      expect(avatars[1]).toHaveAttribute("src", "/avatars/people/1.png");
      expect(screen.getByText("Assistant · Bob Sannin")).toBeInTheDocument();
      expect(screen.getByText("Created: CIMENTO")).toBeInTheDocument();
      expect(screen.queryByText("notification:create")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Human" }));
    await waitFor(() => {
      expect(screen.queryByText("Hey!")).not.toBeInTheDocument();
      expect(screen.getByText("Assistant · Bob Sannin")).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Human" }));

    fireEvent.click(screen.getByText("Assistant · Bob Sannin"));

    await waitFor(() => {
      expect(screen.getByText("Hello, Alice!")).toBeInTheDocument();
      expect(screen.getByAltText("Assistant of Bob Sannin")).toHaveAttribute(
        "src",
        "/avatars/people/21.png",
      );
      expect(screen.getByText("CIMENTO")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Pending (1)" }).className).toContain("bg-primary");
      expect(screen.getByRole("button", { name: "All" }).className).not.toContain("bg-primary");
      expect(screen.getByRole("button", { name: "Theirs" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Mine" })).toBeInTheDocument();
      expect(screen.queryByPlaceholderText("Write a message...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() => {
      const actionCall = fetchSpy.mock.calls.find(
        ([u, i]) =>
          String(u).endsWith("/api/v1/conversations/c-assist/messages/337/actions") &&
          i?.method === "POST",
      );
      expect(actionCall).toBeTruthy();
      expect(String(actionCall?.[1]?.body)).toContain('"action":"apply"');
    });

    fireEvent.click(screen.getByText("Bob Sannin"));
    await waitFor(() => {
      expect(screen.getByPlaceholderText("Write a message...")).toBeInTheDocument();
    });
  });

  it("refreshes the open conversation automatically when an SSE broadcast event arrives", async () => {
    setAccessToken("test-token");
    let hasIncoming = false;
    const sseCtrl: { push: ((chunk: string) => void) | null; close: (() => void) | null } = {
      push: null,
      close: null,
    };

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
              profile: {
                id: 1,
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
      if (url.endsWith("/api/v1/conversations/stream")) {
        const encoder = new TextEncoder();
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            sseCtrl.push = (chunk: string) => controller.enqueue(encoder.encode(chunk));
            sseCtrl.close = () => controller.close();
          },
        });
        return Promise.resolve(
          new Response(stream, {
            status: 200,
            headers: { "Content-Type": "text/event-stream" },
          }),
        );
      }
      if (url.endsWith("/api/v1/friendships")) {
        return Promise.resolve(
          new Response(JSON.stringify({ friendships: [] }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/conversations/c-human")) {
        const messages = [
          {
            id: 12,
            user_id: 2,
            author_email: "bob@example.com",
            author_display_name: "Bob Sannin",
            body: "Hey!",
            headers: null,
            kind: "human",
            action_state: null,
            auto_applied: false,
            applied_at: null,
            reverted_at: null,
            superseded_by_id: null,
            reference_transactable_type: null,
            reference_transactable_id: null,
            created_at: "2026-12-15T10:00:00Z",
          },
        ];
        if (hasIncoming) {
          messages.push({
            id: 13,
            user_id: 2,
            author_email: "bob@example.com",
            author_display_name: "Bob Sannin",
            body: "Live broadcast ping!",
            headers: null,
            kind: "human",
            action_state: null,
            auto_applied: false,
            applied_at: null,
            reverted_at: null,
            superseded_by_id: null,
            reference_transactable_type: null,
            reference_transactable_id: null,
            created_at: "2026-12-15T10:01:00Z",
          });
        }
        return Promise.resolve(
          new Response(
            JSON.stringify({
              conversation: {
                public_id: "c-human",
                kind: "human",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 0,
                last_message_body: hasIncoming ? "Live broadcast ping!" : "Hey!",
                last_message_kind: "human",
                last_message_headers: null,
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
              messages,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            conversations: [
              {
                public_id: "c-human",
                kind: "human",
                friendship_public_id: "f-1",
                scenario_key: null,
                counterpart_email: "bob@example.com",
                counterpart_display_name: "Bob Sannin",
                counterpart_avatar_name: "people/1.png",
                unread_count: 0,
                last_message_body: hasIncoming ? "Live broadcast ping!" : "Hey!",
                last_message_kind: "human",
                last_message_headers: null,
                last_message_at: "2026-12-15T10:00:00Z",
                archived_at: null,
                muted_at: null,
              },
            ],
            total_unread: 0,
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
          <LiveSyncController />
          <ConversationsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Bob Sannin")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByText("Bob Sannin"));
    await waitFor(() => {
      expect(screen.getByPlaceholderText("Write a message...")).toBeInTheDocument();
      expect(sseCtrl.push).not.toBeNull();
    });

    hasIncoming = true;
    sseCtrl.push?.(
      'event: conversation\ndata: {"conversation_public_id":"c-human","kind":"message_created"}\n\n',
    );

    await waitFor(() => {
      expect(screen.getAllByText("Live broadcast ping!").length).toBeGreaterThanOrEqual(1);
    });
    sseCtrl.close?.();
  });

  it("includes auto-applied accepted messages in Pending filter with an OK button", async () => {
    const jsonResp = (payload: unknown, status = 200) =>
      Promise.resolve(
        new Response(JSON.stringify(payload), {
          status,
          headers: { "Content-Type": "application/json" },
        }),
      );
    setAccessToken("test-token");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/api/v1/conversations/stream")) {
        return Promise.resolve(
          new Response(new ReadableStream({ start() {} }), {
            status: 200,
            headers: { "Content-Type": "text/event-stream" },
          }),
        );
      }
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResp({
          user: { id: 4, public_id: "u4", email: "gigi@example.com", admin: false },
          profile: {
            display_name: "Gigi",
            first_name: "Gigi",
            last_name: null,
            locale: "en",
            timezone: "UTC",
            sex: "not_specified",
          },
          preference: {
            theme: "light",
            landing_page: "cash",
            row_color_mode: "none",
          },
          active_context: null,
        });
      }
      if (url.includes("/api/v1/conversations/c-assist")) {
        return jsonResp({
          conversation: {
            public_id: "c-assist",
            kind: "assistant",
            scenario_key: null,
            counterpart_id: 1,
            counterpart_email: "rikki@example.com",
            counterpart_display_name: "Rikki",
            counterpart_avatar_name: null,
            unread_count: 0,
            last_message_body: "notification:create",
            last_message_kind: "transaction_notification",
            last_message_headers: null,
            last_message_at: "2026-12-30T14:00:00Z",
            archived_at: null,
            muted_at: null,
          },
          messages: [
            {
              id: 366,
              user_id: 1,
              author_email: "rikki@example.com",
              author_display_name: "Rikki",
              body: "notification:create",
              headers: JSON.stringify({
                version: "message_notification_v2",
                event: {
                  action: "create",
                  receiver_first_name: "Gigi",
                  transaction_type: "CashTransaction",
                  details: {
                    transaction_label: "Cash Transaction",
                    description: "SHARED 3X LOAN",
                    date: "2027-01-26T12:00:00",
                    price: -15000,
                    installments_count: 3,
                    installments: [],
                  },
                },
              }),
              kind: "transaction_notification",
              action_state: "accepted",
              auto_applied: true,
              acknowledged: false,
              applied_at: "2026-12-30T14:06:24Z",
              reverted_at: null,
              superseded_by_id: null,
              reference_transactable_type: "CashTransaction",
              reference_transactable_id: 10637,
              created_at: "2026-12-30T14:06:24Z",
            },
            {
              id: 357,
              user_id: 1,
              author_email: "rikki@example.com",
              author_display_name: "Rikki",
              body: "notification:create",
              headers: JSON.stringify({
                version: "message_notification_v2",
                event: {
                  action: "create",
                  receiver_first_name: "Gigi",
                  transaction_type: "CashTransaction",
                  details: {
                    transaction_label: "Cash Transaction",
                    description: "ALREADY ACKED LOAN",
                    date: "2027-01-20T12:00:00",
                    price: -5000,
                    installments_count: 1,
                    installments: [],
                  },
                },
              }),
              kind: "transaction_notification",
              action_state: "accepted",
              auto_applied: true,
              acknowledged: true,
              applied_at: "2026-12-29T21:47:53Z",
              reverted_at: null,
              superseded_by_id: null,
              reference_transactable_type: "CashTransaction",
              reference_transactable_id: 10600,
              created_at: "2026-12-29T21:47:53Z",
            },
          ],
        });
      }
      if (url.includes("/api/v1/conversations")) {
        return jsonResp({
          conversations: [
            {
              public_id: "c-assist",
              kind: "assistant",
              scenario_key: null,
              counterpart_id: 1,
              counterpart_email: "rikki@example.com",
              counterpart_display_name: "Rikki",
              counterpart_avatar_name: null,
              unread_count: 0,
              last_message_body: "notification:create",
              last_message_kind: "transaction_notification",
              last_message_headers: null,
              last_message_at: "2026-12-30T14:00:00Z",
              archived_at: null,
              muted_at: null,
            },
          ],
          total_unread: 0,
        });
      }
      if (url.includes("/api/v1/friendships")) {
        return jsonResp({ friendships: [] });
      }
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <LiveSyncController />
          <ConversationsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText(/Assistant.*Rikki/)).toBeInTheDocument();
    });
    fireEvent.click(screen.getByText(/Assistant.*Rikki/));

    await waitFor(() => {
      expect(screen.getByText("Pending (1)")).toBeInTheDocument();
      expect(screen.getByText("SHARED 3X LOAN")).toBeInTheDocument();
      expect(screen.queryByText("ALREADY ACKED LOAN")).not.toBeInTheDocument();
      expect(screen.getAllByRole("button", { name: "OK" })).toHaveLength(1);
    });
  });
});
