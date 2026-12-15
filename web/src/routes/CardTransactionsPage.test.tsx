import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CardTransactionsPage } from "@/routes/CardTransactionsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("CardTransactionsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders card transactions and card selector", async () => {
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
      if (url.includes("/api/v1/user_cards")) {
        return jsonResp([
          {
            id: 5,
            card_id: 1,
            name: "Nubank",
            card_kind: "credit",
            due_date_day: 10,
            days_until_due_date: 7,
            min_spend: 0,
            credit_limit: 500000,
            user_bank_account_id: null,
            active: true,
            card_transactions_count: 1,
            card_transactions_total: -5000,
          },
        ]);
      }
      if (url.includes("/api/v1/card_transactions")) {
        return jsonResp({
          transactions: [
            {
              id: 20,
              context_id: 1,
              user_card_id: 5,
              description: "Bookstore",
              comment: null,
              date: "2027-02-01",
              month: 2,
              year: 2027,
              starting_price: -5000,
              price: -5000,
              paid: false,
              card_installments_count: 2,
            },
          ],
        });
      }
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      return jsonResp({ entities: [] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardTransactionsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Bookstore")).toBeInTheDocument();
      expect(screen.getByText("02/2027")).toBeInTheDocument();
    });
  });
});
