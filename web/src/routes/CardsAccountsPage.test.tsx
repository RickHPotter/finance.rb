import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CardsAccountsPage } from "@/routes/CardsAccountsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("CardsAccountsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders bank accounts, user cards, and credit references", async () => {
    setAccessToken("test-token");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResp({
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
        });
      }
      if (url.endsWith("/api/v1/banks")) {
        return jsonResp([{ id: 1, bank_name: "Nubank", bank_code: 260 }]);
      }
      if (url.endsWith("/api/v1/cards")) {
        return jsonResp([{ id: 1, card_name: "Nu Gold", bank_id: 1 }]);
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 2,
            bank_id: 1,
            name: "Main Checking",
            agency_number: null,
            account_number: null,
            active: true,
            balance: 100000,
            cash_transactions_count: 0,
            cash_transactions_total: 0,
          },
        ]);
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return jsonResp([
          {
            id: 5,
            card_id: 1,
            name: "Nu Platinum",
            card_kind: "credit",
            due_date_day: 10,
            days_until_due_date: 7,
            min_spend: 0,
            credit_limit: 500000,
            user_bank_account_id: null,
            active: true,
            card_transactions_count: 0,
            card_transactions_total: 0,
          },
        ]);
      }
      return jsonResp([
        {
          id: 9,
          user_card_id: 5,
          context_id: 1,
          month: 2,
          year: 2027,
          reference_closing_date: "2027-02-03",
          reference_date: "2027-02-10",
        },
      ]);
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Main Checking")).toBeInTheDocument();
      expect(screen.getByText("Nu Platinum")).toBeInTheDocument();
      expect(screen.getByText("02/2027")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New bank account" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New card" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Add bank account" })).not.toBeInTheDocument();
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage section="cards" view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(document.getElementById("card-credit-limit")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Add card" })).toBeInTheDocument();
    });
  });
});
