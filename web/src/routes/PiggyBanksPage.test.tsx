import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { PiggyBanksPage } from "@/routes/PiggyBanksPage";

describe("PiggyBanksPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders piggy bank links, IOF status, and reconciliation preview modal", async () => {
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
          new Response(JSON.stringify({ transactions: [] }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.includes("/piggy_bank_reconciliations/preview")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              return_cash_transaction_id: 13,
              observed_net_cents: 50000,
              observed_on: "2027-02-01",
              installment_date: "2027-06-01",
              delta_cents: 1200,
              status: "ready",
              digest: "rec-digest",
              reason_code: null,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            piggy_banks: [
              {
                id: 7,
                source_cash_transaction_id: 12,
                return_cash_transaction_id: 13,
                return_date: "2027-06-01",
                return_price: 50000,
                iof_exempt_on: "2027-03-01",
                iof_status: "waiting",
                days_until_iof_exempt: 12,
                source_description: "Reserva",
                source_date: "2027-01-30",
                source_price: -50000,
                source_paid: true,
                return_description: "PIGGY BANK RETURN: Reserva",
                return_paid: false,
                return_total_price: 50000,
                return_paid_cents: 0,
                return_remaining_cents: 50000,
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
          <PiggyBanksPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Piggy Banks & IOF")).toBeInTheDocument();
      expect(screen.getByText("Reserva")).toBeInTheDocument();
      expect(screen.getByText("IOF: waiting (12d)")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Reconcile" }));

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Net Reconciliation" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Apply Reconciliation" })).toBeInTheDocument();
    });
  });
});
