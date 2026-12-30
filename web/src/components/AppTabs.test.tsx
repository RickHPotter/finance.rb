import { QueryClient } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "@/App";

function mockAuthenticatedFetch({
  admin,
  locale = "en",
  landingPage = "cash_transactions",
  cards = [],
  dueTodayCount = 0,
  pendingIncomingFriend = false,
  unreadConversations = 0,
}: {
  admin: boolean;
  locale?: string;
  landingPage?: string;
  cards?: Array<{ id: number; name: string; active: boolean }>;
  dueTodayCount?: number;
  pendingIncomingFriend?: boolean;
  unreadConversations?: number;
}) {
  window.localStorage.setItem("finance.access_token", "tok-tabs");

  vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
    const url = typeof input === "string" ? input : input.toString();
    if (url.endsWith("/api/v1/auth/me")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            user: { id: 1, public_id: "u1", email: "alice@example.com", admin },
            profile: {
              display_name: "Alice",
              first_name: "Alice",
              last_name: null,
              locale,
              timezone: "UTC",
              sex: "unspecified",
            },
            preference: {
              theme: "dark",
              landing_page: landingPage,
              active_context_id: 1,
              exchange_default_bound_type: "loan",
              row_color_mode: "default",
              default_card_transaction_date_order: "desc",
              default_cash_transaction_date_order: "desc",
              default_cash_transaction_user_bank_account_id: null,
            },
            active_context: {
              id: 1,
              name: "Main",
              description: null,
              main: true,
              archived_at: null,
              scenario_key: null,
            },
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/user_cards")) {
      return Promise.resolve(
        new Response(
          JSON.stringify(
            cards.map((c) => ({
              id: c.id,
              card_id: 1,
              name: c.name,
              card_kind: "credit",
              due_date_day: 10,
              days_until_due_date: 7,
              min_spend: null,
              credit_limit: 500000,
              user_bank_account_id: null,
              active: c.active,
              card_transactions_count: 0,
              card_transactions_total: 0,
            })),
          ),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/reminders/due_payments")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            overdue_count: 0,
            due_today_count: dueTodayCount,
            due_tomorrow_count: 0,
            items: [],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/friendships")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            friendships: pendingIncomingFriend
              ? [
                  {
                    public_id: "fr-1",
                    state: "pending",
                    is_requester: false,
                    auto_accept_actionable_messages: false,
                    counterpart: {
                      public_id: "u2",
                      display_name: "Bob",
                      email: "bob@example.com",
                    },
                    created_at: "2027-01-01",
                    updated_at: "2027-01-01",
                  },
                ]
              : [],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.includes("/api/v1/conversations")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({ conversations: [], total_unread: unreadConversations }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    return Promise.resolve(
      new Response(JSON.stringify({}), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );
  });
}

describe("AppTabs 2-tier navigation parity", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    document.documentElement.classList.remove("dark");
    window.history.pushState({}, "", "/");
    vi.restoreAllMocks();
  });

  it("renders 5 main tabs, hides admin-only Hub sub-tabs for standard users, and shows dynamic card tabs", async () => {
    mockAuthenticatedFetch({
      admin: false,
      cards: [
        { id: 11, name: "Nubank", active: true },
        { id: 12, name: "Old Card", active: false },
      ],
      dueTodayCount: 2,
      unreadConversations: 1,
    });

    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: /Data/ })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /Card/ })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /Cash/ })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /Hub/ })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /Profile/ })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Pix" })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Budget" })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Investment" })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Subscriptions" })).toBeInTheDocument();
    });

    // Cash menu only exposes the 4 Rails sub-tabs (no Line Items / Fiscal Import / Exchanges)
    expect(screen.queryByRole("tab", { name: "Line Items" })).not.toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "Fiscal Import" })).not.toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "Exchanges" })).not.toBeInTheDocument();

    // Non-admin user on Hub does not see Health Check / Audit tabs
    expect(screen.queryByRole("tab", { name: /Audit/ })).not.toBeInTheDocument();

    // Switch to Card main tab once active card links finish loading -> active card sub-tab + Search rendered; inactive card hidden
    await waitFor(() => {
      expect(screen.getByRole("tab", { name: /Card/ })).toHaveAttribute(
        "href",
        "/card-transactions?user_card_id=11",
      );
    });
    fireEvent.click(screen.getByRole("tab", { name: /Card/ }));

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Nubank" })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Search" })).toBeInTheDocument();
      expect(screen.queryByRole("tab", { name: "Old Card" })).not.toBeInTheDocument();
    });

    // Cash and Profile display unread notification dots
    expect(screen.getAllByLabelText("unread notification").length).toBeGreaterThanOrEqual(2);
  });

  it("exposes Audit and Health Check sub-tabs inside Hub for admins in PT-BR", async () => {
    mockAuthenticatedFetch({ admin: true, locale: "pt-BR", landingPage: "balance" });

    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Central" })).toBeInTheDocument();
      expect(screen.getByRole("tab", { name: "Auditoria" })).toBeInTheDocument();
      expect(
        screen.getByRole("tab", { name: "Verificação de Saúde" }),
      ).toBeInTheDocument();
    });
  });

  it("refetches active queries when clicking an already-active main or sub tab", async () => {
    mockAuthenticatedFetch({ admin: false, landingPage: "cash_transactions" });
    const invalidateSpy = vi.spyOn(QueryClient.prototype, "invalidateQueries");

    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Pix" })).toHaveAttribute(
        "aria-selected",
        "true",
      );
    });

    invalidateSpy.mockClear();

    fireEvent.click(screen.getByRole("tab", { name: "Pix" }));
    expect(invalidateSpy).toHaveBeenCalledTimes(1);
    expect(invalidateSpy).toHaveBeenCalledWith({ refetchType: "active" });

    fireEvent.click(screen.getByRole("tab", { name: /Cash/ }));
    expect(invalidateSpy).toHaveBeenCalledTimes(2);
    expect(invalidateSpy).toHaveBeenLastCalledWith({ refetchType: "active" });

    invalidateSpy.mockClear();
    fireEvent.click(screen.getByRole("tab", { name: "Budget" }));
    expect(invalidateSpy).not.toHaveBeenCalled();
  });
});
