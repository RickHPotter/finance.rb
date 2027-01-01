import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { ExchangesPage } from "@/routes/ExchangesPage";

describe("ExchangesPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders cash transactions, entities, and entity splits", async () => {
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
      if (url.includes("/api/v1/cash_transactions")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              transactions: [
                {
                  id: 10,
                  description: "Shared Dinner",
                  comment: null,
                  date: "2027-02-10",
                  month: 2,
                  year: 2027,
                  price: -2000,
                  starting_price: -2000,
                  paid: false,
                  installments_count: 1,
                  user_bank_account_id: null,
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.includes("/api/v1/entities")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              entities: [{ id: 5, entity_name: "Bob", built_in: false, active: true, friendship_id: null }],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            entity_transactions: [
              {
                id: 99,
                entity_id: 5,
                transactable_type: "CashTransaction",
                transactable_id: 10,
                is_payer: false,
                status: "pending",
                price: -1000,
                price_to_be_returned: 1000,
                exchanges_count: 1,
                loan_return_percentage: 100,
                exchanges: [],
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
          <ExchangesPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Shared Exchanges")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New exchange" })).toBeInTheDocument();
      expect(screen.getByText("pending")).toBeInTheDocument();
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <ExchangesPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Save Split" })).toBeInTheDocument();
    });
  });
});
