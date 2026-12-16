import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CashTransactionsPage } from "@/routes/CashTransactionsPage";

function jsonResp(payload: unknown, status = 200) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("CashTransactionsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders cash transactions list, live selection sum bar, and creates via CurrencyInput modal", async () => {
    setAccessToken("test-token");
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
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
      if (url.includes("/api/v1/cash_transactions") && init?.method === "POST") {
        return jsonResp(
          {
            transaction: {
              id: 11,
              context_id: 1,
              description: "Coffee",
              comment: null,
              date: "2027-02-02",
              month: 2,
              year: 2027,
              starting_price: -4990,
              price: -4990,
              paid: false,
              cash_transaction_type: null,
              cash_installments_count: 1,
              user_card_id: null,
              user_bank_account_id: null,
            },
            installments: [],
          },
          201,
        );
      }
      if (url.includes("/api/v1/cash_transactions")) {
        return jsonResp({
          transactions: [
            {
              id: 10,
              context_id: 1,
              description: "Monthly Rent",
              comment: null,
              date: "2027-02-01",
              month: 2,
              year: 2027,
              starting_price: -120000,
              price: -120000,
              paid: false,
              cash_transaction_type: null,
              cash_installments_count: 1,
              user_card_id: null,
              user_bank_account_id: null,
            },
          ],
        });
      }
      if (url.includes("/api/v1/subscriptions")) return jsonResp({ subscriptions: [] });
      if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      return jsonResp({ entities: [] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Monthly Rent")).toBeInTheDocument();
    });

    // Check row -> floating BulkActionBar updates with summary, Toggle paid, and Allocations (no duplicate #totalPriceSum bar)
    fireEvent.click(screen.getByLabelText("Select Monthly Rent"));
    expect(screen.getByRole("region", { name: "Selected" })).toHaveTextContent("1 Selected");
    expect(screen.getByRole("button", { name: "Toggle paid" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Allocations" })).toBeInTheDocument();
    expect(document.getElementById("totalPriceSum")).toBeNull();

    // Open New transaction modal and enter decimal amount "49,90"
    fireEvent.click(screen.getAllByRole("button", { name: "New transaction" })[0]);
    fireEvent.change(screen.getByLabelText("Description"), { target: { value: "Coffee" } });
    fireEvent.change(screen.getByLabelText("Amount"), { target: { value: "49,90" } });
    fireEvent.click(screen.getByRole("button", { name: "Create transaction" }));

    await waitFor(() => {
      const postCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).includes("/api/v1/cash_transactions") && i?.method === "POST",
      );
      expect(postCall).toBeTruthy();
      expect(String(postCall?.[1]?.body)).toContain('"price":-4990');
    });
  });
});
