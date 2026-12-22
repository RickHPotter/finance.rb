import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { PiggyBanksPage } from "@/routes/PiggyBanksPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("PiggyBanksPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders C3 parity #index with period grid, investment cards, and Piggy Banks & Reconciliation modal", async () => {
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
      if (url.includes("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 3,
            bank_id: 1,
            name: "Nubank",
            bank_name: "Nubank",
            agency_number: "0001",
            account_number: "1234-5",
            balance: 100000,
            active: true,
            cash_transactions_count: 0,
            income_total: 0,
            outcome_total: 0,
            cash_transactions_total: 0,
          },
        ]);
      }
      if (url.includes("/api/v1/investment_types")) {
        return jsonResp([{ id: 2, name: "CDB 100%", code: "cdb", built_in: true }]);
      }
      if (url.includes("/api/v1/investments")) {
        return jsonResp({
          investments: [
            {
              id: 21,
              context_id: 1,
              description: "Reserva CDB",
              date: "2027-02-01",
              month: 2,
              year: 2027,
              price: 50000,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              investment_type_id: 2,
              investment_type_name: "CDB 100%",
              investment_type_code: "cdb",
              cash_transaction_id: 12,
              piggy_bank_return_cash_transaction_id: 13,
              piggy_bank_id: 7,
              piggy_bank_return_price: 52000,
              piggy_bank_iof_exempt_on: "2027-03-01",
            },
          ],
          month_year_counts: [
            { year: 2027, month: 2, month_year: 202702, count: 1, total_cents: 50000 },
          ],
          available_years: [2027],
          default_month_year: 202702,
          active_month_years: [202702],
          total_filtered_cents: 50000,
          investment_colour: "#0ea5e9",
          investment_text_colour: "#ffffff",
        });
      }
      if (url.includes("/api/v1/cash_transactions")) {
        return jsonResp({ transactions: [] });
      }
      if (url.includes("/piggy_bank_reconciliations/preview")) {
        return jsonResp({
          return_cash_transaction_id: 13,
          observed_net_cents: 52000,
          observed_on: "2027-02-01",
          installment_date: "2027-06-01",
          delta_cents: 1200,
          status: "ready",
          digest: "rec-digest",
          reason_code: null,
        });
      }
      return jsonResp({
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
      });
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
      expect(screen.getByText("Reserva CDB")).toBeInTheDocument();
    });

    // Cash-style table row (no progressbar), period grid open without Fiscal Import, Filtered total bookmark present, Reconciliation NOT inline
    expect(screen.queryByRole("button", { name: /Fiscal Import/i })).toBeNull();
    expect(screen.queryByRole("progressbar")).toBeNull();
    expect(screen.getByLabelText("Filtered total")).toHaveTextContent("R$ 500.00");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("link", { name: "New Investment" })).toHaveAttribute(
      "href",
      "/piggy-banks/new",
    );
    expect(screen.getByRole("link", { name: "Show Reserva CDB" })).toHaveAttribute(
      "href",
      "/piggy-banks/21",
    );
    expect(screen.getByRole("link", { name: "Nubank" })).toHaveAttribute(
      "href",
      "/piggy-banks/new?next_day=1&chain_mode=duplicate&user_bank_account_id=3&investment_type_id=2",
    );

    // Clicking Piggy Banks & Reconcile opens the modal with piggy bank items & preview
    fireEvent.click(screen.getByRole("button", { name: "Piggy Banks & Reconcile" }));

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Piggy Banks & Reconciliation" })).toBeInTheDocument();
      expect(screen.getByText("Reserva")).toBeInTheDocument();
      expect(screen.getByText("IOF: waiting (12d)")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Reconcile" }));

    await waitFor(() => {
      expect(screen.getByText(/Status: ready/)).toBeInTheDocument();
    });
  });

  it("supports Bank Account badge next-day duplicate and chain continuation on #new", async () => {
    setAccessToken("test-token");
    window.history.pushState(
      {},
      "",
      "/piggy-banks/new?next_day=1&chain_mode=duplicate&user_bank_account_id=3&investment_type_id=2",
    );

    const postPayloads: Array<Record<string, unknown>> = [];
    vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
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
      if (url.includes("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 3,
            bank_id: 1,
            name: "Nubank",
            bank_name: "Nubank",
            agency_number: "0001",
            account_number: "1234-5",
            balance: 100000,
            active: true,
            cash_transactions_count: 0,
            income_total: 0,
            outcome_total: 0,
            cash_transactions_total: 0,
          },
        ]);
      }
      if (url.includes("/api/v1/investment_types")) {
        return jsonResp([{ id: 2, name: "CDB 100%", code: "cdb", built_in: true }]);
      }
      if (url.includes("/api/v1/investments") && init?.method === "POST") {
        postPayloads.push(JSON.parse(String(init.body)) as Record<string, unknown>);
        return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 99,
              context_id: 1,
              description: "INVESTMENT",
              date: "2027-02-06",
              month: 2,
              year: 2027,
              price: 1500,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              investment_type_id: 2,
              investment_type_name: "CDB 100%",
              investment_type_code: "cdb",
              cash_transaction_id: null,
              piggy_bank_return_cash_transaction_id: null,
              piggy_bank_id: null,
              piggy_bank_return_price: null,
              piggy_bank_iof_exempt_on: null,
            }),
            { status: 201, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.includes("/api/v1/investments")) {
        return jsonResp({
          investments: [
            {
              id: 21,
              context_id: 1,
              description: "Reserva CDB",
              date: "2027-02-01",
              month: 2,
              year: 2027,
              price: 50000,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              investment_type_id: 2,
              investment_type_name: "CDB 100%",
              investment_type_code: "cdb",
              cash_transaction_id: null,
              piggy_bank_return_cash_transaction_id: null,
              piggy_bank_id: null,
              piggy_bank_return_price: null,
              piggy_bank_iof_exempt_on: null,
            },
            {
              id: 22,
              context_id: 1,
              description: "Reserva CDB",
              date: "2027-02-05",
              month: 2,
              year: 2027,
              price: 1200,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              investment_type_id: 2,
              investment_type_name: "CDB 100%",
              investment_type_code: "cdb",
              cash_transaction_id: null,
              piggy_bank_return_cash_transaction_id: null,
              piggy_bank_id: null,
              piggy_bank_return_price: null,
              piggy_bank_iof_exempt_on: null,
            },
          ],
          month_year_counts: [],
          available_years: [2027],
          default_month_year: 202702,
          active_month_years: [202702],
          total_filtered_cents: 51200,
          investment_colour: "#0ea5e9",
          investment_text_colour: "#ffffff",
        });
      }
      return jsonResp({});
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <PiggyBanksPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    const dateInput = document.getElementById("inv-date") as HTMLInputElement;
    const priceInput = document.getElementById("inv-price") as HTMLInputElement;
    const descInput = document.getElementById("inv-desc") as HTMLInputElement;

    await waitFor(() => {
      expect(dateInput.value).toBe("2027-02-06");
    });
    expect(descInput.value).toBe("INVESTMENT");
    expect(priceInput.value).toBe("0.00");
    expect(document.activeElement?.id).toBe("inv-price");

    fireEvent.click(screen.getByLabelText("Continue duplicating/creating"));
    fireEvent.change(priceInput, { target: { value: "15.00" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => {
      expect(postPayloads).toHaveLength(1);
    });
    expect(postPayloads[0]).toMatchObject({
      description: "INVESTMENT",
      date: "2027-02-06",
      user_bank_account_id: 3,
      investment_type_id: 2,
    });
    await waitFor(() => {
      expect(dateInput.value).toBe("2027-02-07");
      expect(priceInput.value).toBe("0.00");
    });
    expect(screen.getByRole("button", { name: "Finish" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Finish without saving" })).toBeInTheDocument();
  });
});
