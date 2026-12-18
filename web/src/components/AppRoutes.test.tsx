import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "@/App";

function mockRoutesFetch(landingPage = "cash_transactions") {
  window.localStorage.setItem("finance.access_token", "tok-routes");
  vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
    const url = typeof input === "string" ? input : input.toString();
    if (url.endsWith("/api/v1/auth/me")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            user: { id: 1, public_id: "u1", email: "user@example.com", admin: false },
            profile: {
              display_name: "Alice",
              first_name: "Alice",
              last_name: null,
              locale: "en",
              timezone: "UTC",
              sex: "unspecified",
            },
            preference: {
              theme: "light",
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
    if (url.endsWith("/api/v1/profile")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({ profile: { locale: "en", timezone: "UTC", sex: "unspecified" }, preference: { theme: "light", landing_page: landingPage } }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/contexts")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({ active_context_id: 1, contexts: [{ id: 1, name: "Main", main: true, archived_at: null }] }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/entities")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            entities: [
              { id: 7, entity_name: "Supermarket", built_in: false, active: true, friendship_id: null },
            ],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.includes("/api/v1/user_cards") || url.includes("/api/v1/user_bank_accounts") || url.includes("/api/v1/banks") || url.includes("/api/v1/cards")) {
      return Promise.resolve(new Response(JSON.stringify([]), { status: 200, headers: { "Content-Type": "application/json" } }));
    }
    if (url.includes("/api/v1/cash_installments")) {
      return Promise.resolve(
        new Response(
          JSON.stringify({
            rows: [],
            month_year_counts: [],
            available_years: [2027],
            default_month_year: null,
            active_month_years: [],
            default_sort_order: "cash_installment_date",
            total_filtered_cents: 0,
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    }
    if (url.endsWith("/api/v1/cash_transactions")) {
      return Promise.resolve(new Response(JSON.stringify({ transactions: [] }), { status: 200, headers: { "Content-Type": "application/json" } }));
    }
    if (url.endsWith("/api/v1/reminders/due_payments")) {
      return Promise.resolve(new Response(JSON.stringify({ overdue_count: 0, due_today_count: 0, due_tomorrow_count: 0, items: [] }), { status: 200, headers: { "Content-Type": "application/json" } }));
    }
    if (url.includes("/api/v1/conversations")) {
      return Promise.resolve(new Response(JSON.stringify({ conversations: [], total_unread: 0 }), { status: 200, headers: { "Content-Type": "application/json" } }));
    }
    return Promise.resolve(new Response(JSON.stringify({}), { status: 200, headers: { "Content-Type": "application/json" } }));
  });
}

describe("Landing redirect & split Data/Hub/Profile routes", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    window.history.pushState({}, "", "/");
    vi.restoreAllMocks();
  });

  it("renders Sept Mizu Auth screen on / when signed out", async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getByAltText("Sept Mizu")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Sign in" })).toBeInTheDocument();
    });
  });

  it("redirects signed-in users on / to cash_transactions and navigates across split /accounts, /cards, /entities, and /contexts routes", async () => {
    mockRoutesFetch("cash_transactions");
    render(<App />);

    await waitFor(() => {
      expect(window.location.pathname).toBe("/cash");
      expect(screen.getByRole("link", { name: "New transaction" })).toHaveAttribute(
        "href",
        "/cash/new",
      );
    });

    fireEvent.click(screen.getByRole("tab", { name: /Data/ }));
    await waitFor(() => {
      expect(screen.getByText("Bank Accounts")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New bank account" })).toBeInTheDocument();
      expect(screen.queryByPlaceholderText("Bank account")).not.toBeInTheDocument();
      expect(screen.queryByText("Add card")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("link", { name: "New bank account" }));
    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Back" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("tab", { name: "Cards" }));
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "New card" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Add card" })).not.toBeInTheDocument();
      expect(screen.queryByText("Bank Accounts")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("link", { name: "New card" }));
    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("tab", { name: "Entities" }));
    await waitFor(() => {
      expect(screen.getByText("Supermarket")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New entity" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Add entity" })).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("tab", { name: /Hub/ }));
    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Contexts" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("tab", { name: "Contexts" }));
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "New context" })).toBeInTheDocument();
      expect(screen.queryByPlaceholderText("New scenario name")).not.toBeInTheDocument();
      expect(screen.queryByText("Profile & Preferences")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("link", { name: "New context" }));
    await waitFor(() => {
      expect(screen.getByPlaceholderText("New scenario name")).toBeInTheDocument();
    });
  });
});
