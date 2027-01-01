import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

function buildMockFetch() {
  return vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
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
        preference: {
          theme: "light",
          landing_page: "cash",
          row_color_mode: "row_coloured",
          default_cash_transaction_date_order: "cash_transaction_date",
        },
        active_context: null,
      });
    }
    if (url.includes("/api/v1/user_bank_accounts")) {
      return jsonResp([
        {
          id: 3,
          bank_id: 1,
          name: "Checking",
          bank_name: "Nubank",
          agency_number: "0001",
          account_number: "12345-6",
          balance: 250000,
          active: true,
          cash_transactions_count: 2,
          income_total: 0,
          outcome_total: -120000,
          cash_transactions_total: -120000,
        },
      ]);
    }
    if (url.includes("/api/v1/cash_installments")) {
      return jsonResp({
        rows: [
          {
            installment_id: 201,
            cash_transaction_id: 10,
            user_bank_account_id: 3,
            user_bank_account_name: "Banco Inter Digital Conta Corrente Principal",
            user_card_id: null,
            cash_transaction_type: null,
            description: "Monthly Rent",
            comment: "Apartment lease",
            installment_date: "2027-02-01",
            installment_time: "09:15",
            transaction_date: "2027-02-01",
            month: 2,
            year: 2027,
            number: 1,
            cash_installments_count: 2,
            price: -120000,
            transaction_price: -240000,
            balance: 130000,
            paid: false,
            transaction_paid: false,
            order_id: 1,
            investment_type_id: null,
            can_be_destroyed: true,
            categories: [
              {
                id: 7,
                category_name: "EXCHANGE",
                colour: "#112233",
                resolved_text_colour: "#FFFFFF",
                built_in: true,
                parent_category_id: null,
                parent_category_name: null,
                parent_built_in: false,
              },
            ],
            entities: [
              {
                id: 9,
                entity_name: "Landlord",
                avatar_name: null,
                exchanges_count: 1,
                price_to_be_returned: 40000,
                exchange_bound_type: "standalone",
              },
            ],
            line_items: [
              {
                id: 501,
                description: "Base rent",
                comment: null,
                price: -100000,
                category: null,
                entity: null,
              },
            ],
            attachments_count: 2,
          },
          {
            installment_id: 202,
            cash_transaction_id: 12,
            user_bank_account_id: null,
            user_bank_account_name: null,
            user_card_id: null,
            cash_transaction_type: "failed_return",
            description: "Failed Pix",
            comment: null,
            installment_date: "2027-02-04",
            installment_time: "11:00",
            transaction_date: "2027-02-04",
            month: 2,
            year: 2027,
            number: 1,
            cash_installments_count: 1,
            price: 0,
            transaction_price: 0,
            balance: 130000,
            paid: false,
            transaction_paid: false,
            order_id: 2,
            investment_type_id: 1,
            can_be_destroyed: false,
            categories: [],
            entities: [],
            line_items: [],
            attachments_count: 0,
          },
          {
            installment_id: 203,
            cash_transaction_id: 13,
            user_bank_account_id: 3,
            user_bank_account_name: "Nubank",
            user_card_id: null,
            cash_transaction_type: null,
            description: "CDB Invest",
            comment: null,
            installment_date: "2027-02-05",
            installment_time: "12:00",
            transaction_date: "2027-02-05",
            month: 2,
            year: 2027,
            number: 1,
            cash_installments_count: 1,
            price: -50000,
            transaction_price: -50000,
            balance: 80000,
            paid: true,
            transaction_paid: true,
            order_id: 3,
            investment_type_id: 1,
            can_be_destroyed: false,
            categories: [],
            entities: [],
            line_items: [],
            attachments_count: 0,
          },
        ],
        month_year_counts: [
          {
            year: 2027,
            month: 2,
            month_year: 202702,
            count: 2,
            total_cents: -120000,
          },
        ],
        available_years: [2027],
        default_month_year: 202702,
        active_month_years: [202702],
        default_sort_order: "cash_transaction_date",
        total_filtered_cents: -120000,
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
            user_bank_account_id: 3,
          },
          installments: [],
          categories: [],
          entities: [],
        },
        201,
      );
    }
    if (url.includes("/api/v1/cash_installments/pay_multiple") && init?.method === "POST") {
      return jsonResp({ updated_count: 1 });
    }
    if (url.includes("/api/v1/cash_installments/transfer_multiple") && init?.method === "POST") {
      return jsonResp({ updated_count: 1 });
    }
    if (url.match(/\/api\/v1\/cash_transactions\/\d+\/installments\/\d+\/toggle_paid$/)) {
      return jsonResp({
        transaction: {
          id: 10,
          context_id: 1,
          description: "Monthly Rent",
          comment: null,
          date: "2027-02-01",
          month: 2,
          year: 2027,
          starting_price: -120000,
          price: -120000,
          paid: true,
          cash_transaction_type: null,
          cash_installments_count: 2,
          user_card_id: null,
          user_bank_account_id: 3,
        },
        installments: [],
        categories: [],
        entities: [],
      });
    }
    if (url.includes("/api/v1/cash_transactions/10")) {
      return jsonResp({
        transaction: {
          id: 10,
          context_id: 1,
          description: "Monthly Rent",
          comment: "Apartment lease",
          date: "2027-02-01",
          month: 2,
          year: 2027,
          starting_price: -240000,
          price: -240000,
          paid: false,
          cash_transaction_type: null,
          cash_installments_count: 2,
          user_card_id: null,
          user_bank_account_id: 3,
        },
        installments: [
          {
            id: 201,
            date: "2027-02-01",
            month: 2,
            year: 2027,
            number: 1,
            price: -120000,
            balance: 130000,
            paid: false,
          },
        ],
        categories: [],
        entities: [],
      });
    }
    if (url.includes("/api/v1/budgets")) {
      return jsonResp({
        budgets: [
          {
            id: 31,
            context_id: 1,
            description: "[ Housing ]",
            month: 2,
            year: 2027,
            value: -50000,
            starting_value: -50000,
            remaining_value: -30000,
            balance: 100000,
            inclusive: true,
            first_installment_only: false,
            active: true,
            category_ids: [],
            entity_ids: [],
            categories: [],
            entities: [],
          },
        ],
        month_year_counts: [],
        available_years: [2027],
        default_month_years: [202702, 202703],
        active_month_years: [202702],
        total_filtered_cents: -50000,
      });
    }
    if (url.includes("/api/v1/line_items")) return jsonResp({ line_items: [] });
    if (url.includes("/api/v1/attachments")) return jsonResp({ attachments: [] });
    if (url.includes("/api/v1/subscriptions")) {
      return jsonResp({
        subscriptions: [{ id: 5, description: "Streaming Plan", status: "active" }],
      });
    }
    if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
    return jsonResp({ entities: [] });
  });
}

describe("CashTransactionsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders C1 parity #index with period grid, preference default order, pulsing rows, vertical menu, and BulkActionBar", async () => {
    setAccessToken("test-token");
    const fetchSpy = buildMockFetch();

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

    // No Pay Card In Advance button in Cash period headers
    expect(screen.queryByRole("button", { name: "Pay Card In Advance" })).toBeNull();

    // Order strip preselects Cash Transaction Date from user preference and shows Default badge in dropdown
    const orderCombobox = screen.getByRole("combobox", { name: "Order by" });
    expect(orderCombobox).toHaveTextContent("Cash Transaction Date");
    fireEvent.click(orderCombobox);
    expect(screen.getByRole("option", { name: /Cash Transaction Date/ })).toHaveTextContent(
      "Default",
    );

    // Fixed-width bank account badge (2/5 width = w-12 sm:w-16) stays present on every row and exposes full name on hover
    const accountLink = screen.getByRole("link", {
      name: "Banco Inter Digital Conta Corrente...",
    });
    expect(accountLink).toHaveAttribute(
      "title",
      "Banco Inter Digital Conta Corrente Principal",
    );
    expect(accountLink).toHaveClass("w-12", "sm:w-16", "truncate");
    const missingAccountBadge = screen.getByLabelText("No account");
    expect(missingAccountBadge).toHaveTextContent("-");
    expect(missingAccountBadge).toHaveClass("w-12", "sm:w-16", "truncate");

    // Line Items Breakdown icon + Paperclip attachments link + balance badge + installment badge
    expect(screen.getByRole("button", { name: "Line Items Breakdown" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Attachments (2)" })).toHaveAttribute(
      "href",
      "/cash/10#attachments",
    );
    expect(screen.getByText("01/02")).toBeInTheDocument();

    // Active unpaid row pulses; zeroed failed_return row does NOT pulse and renders compact investment date ("Feb 27")
    const rows = document.querySelectorAll("tr[data-tx-row]");
    expect(rows[0]).toHaveClass("animate-pulse");
    expect(rows[1]).not.toHaveClass("animate-pulse");
    expect(rows[1]).toHaveTextContent("Feb 27");
    expect(rows[1]).not.toHaveTextContent("February 2027");

    // Active budget row renders shared BudgetTableRowPair with full-width progressbar row underneath
    const budgetProgressBar = screen.getByRole("progressbar");
    expect(budgetProgressBar).toHaveAttribute("aria-valuenow", "40");
    expect(screen.getByText("40%")).toBeInTheDocument();

    // Investment row (paid) hides "Mark unpaid" in three-dot menu
    fireEvent.click(screen.getByRole("button", { name: "Actions for CDB Invest" }));
    expect(screen.getByRole("menuitem", { name: "Show" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Mark unpaid" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Actions for CDB Invest" }));

    // Vertical three-dot action menu opens Show, Pay, Duplicate, Delete (for can_be_destroyed)
    fireEvent.click(screen.getByRole("button", { name: "Actions for Monthly Rent" }));
    expect(screen.getByRole("menuitem", { name: "Show" })).toHaveAttribute("href", "/cash/10");
    expect(screen.getByRole("menuitem", { name: "Duplicate" })).toHaveAttribute(
      "href",
      "/cash/new?duplicate_from=10",
    );
    expect(screen.getByRole("menuitem", { name: "Delete" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("menuitem", { name: "Pay" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Pay selected" })).toBeInTheDocument();
    });
    expect(fetchSpy).not.toHaveBeenCalledWith(
      expect.stringContaining("/api/v1/cash_transactions/10/installments/201/toggle_paid"),
      expect.anything(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    // Active budget row renders in Cash dress code (BUDGET pill, BUDGET: limit link, INC/N/N chips, remaining value, and vertical menu)
    const budgetRow = document.querySelector('tr[data-row-kind="budget"]');
    expect(budgetRow).toBeInTheDocument();
    expect(budgetRow).toHaveTextContent("BUDGET: R$ -500.00");
    expect(budgetRow).toHaveTextContent("INC");
    expect(budgetRow).toHaveTextContent("N/N");
    expect(budgetRow).toHaveTextContent("R$ -300.00");
    expect(screen.getByRole("button", { name: "Actions for [ Housing ]" })).toBeInTheDocument();

    // Check row -> BulkActionBar with standout Select all / Clear + Toggle paid, Pay, Transfer, Allocations
    fireEvent.click(screen.getByLabelText("Select Monthly Rent 1/2"));
    const bulkRegion = screen.getByRole("region", { name: "Selected" });
    expect(bulkRegion).toHaveTextContent("1 Selected");
    expect(within(bulkRegion).getByRole("button", { name: "Select all" })).toHaveClass(
      "rounded-full",
      "bg-sky-600",
    );
    expect(within(bulkRegion).getByRole("button", { name: "Clear" })).toHaveClass("rounded-full");
    expect(screen.getByRole("button", { name: "Toggle paid" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Pay" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Transfer" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Allocations" })).toBeInTheDocument();
    expect(document.querySelectorAll("#totalPriceSum")).toHaveLength(1);

    // Pay button opens Pay selected modal (separate date + 24h HH:MM time + amount) and posts to /api/v1/cash_installments/pay_multiple
    fireEvent.click(screen.getByRole("button", { name: "Pay" }));
    const payDialog = screen.getByRole("dialog", { name: "Pay selected" });
    expect(payDialog).toBeInTheDocument();
    expect(document.getElementById("bulk-pay-date")).toHaveAttribute("type", "date");
    const payTimeInput = document.getElementById("bulk-pay-date-time") as HTMLInputElement;
    expect(payTimeInput).toHaveAttribute("type", "text");
    expect(payTimeInput).toHaveAttribute("inputmode", "numeric");
    fireEvent.change(payTimeInput, { target: { value: "23:59" } });
    expect(payTimeInput.value).toBe("23:59");
    fireEvent.change(document.getElementById("bulk-pay-amount") as HTMLInputElement, {
      target: { value: "500.00" },
    });
    fireEvent.click(payDialog.querySelector('button[type="submit"]') as HTMLButtonElement);
    await waitFor(() => {
      const payCall = fetchSpy.mock.calls.find(
        ([u, i]) =>
          String(u).includes("/api/v1/cash_installments/pay_multiple") && i?.method === "POST",
      );
      expect(payCall).toBeTruthy();
      expect(String(payCall?.[1]?.body)).toContain('"price_cents":-50000');
      expect(String(payCall?.[1]?.body)).toContain('T23:59"');
    });

    // Re-select row -> Transfer modal opens with separate date + 24h HH:MM time inputs
    fireEvent.click(screen.getByLabelText("Select Monthly Rent 1/2"));
    fireEvent.click(screen.getByRole("button", { name: "Transfer" }));
    expect(screen.getByRole("dialog", { name: "Transfer installments" })).toBeInTheDocument();
    expect(document.getElementById("bulk-transfer-date")).toHaveAttribute("type", "date");
    const transferTimeInput = document.getElementById(
      "bulk-transfer-date-time",
    ) as HTMLInputElement;
    expect(transferTimeInput).toHaveAttribute("type", "text");
    expect(transferTimeInput).toHaveAttribute("inputmode", "numeric");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    // Allocations modal includes Transfer bank account & Add to subscription
    fireEvent.click(screen.getByRole("button", { name: "Allocations" }));
    expect(screen.getByRole("dialog", { name: "Edit allocations" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Transfer bank account" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add to subscription" })).toBeInTheDocument();
  });

  it("creates a cash transaction via dedicated #new view and CurrencyInput", async () => {
    setAccessToken("test-token");
    const fetchSpy = buildMockFetch();

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByLabelText("Description")).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText("Description"), { target: { value: "Coffee" } });
    fireEvent.change(screen.getByLabelText("Amount"), { target: { value: "49,90" } });
    expect(screen.getByText("Creating")).toBeInTheDocument();
    expect(document.getElementById("cash-tx-comment")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Attachments \(0\)/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Split Purchase" })).toBeInTheDocument();
    expect(screen.getByText("Installments (1)")).toBeInTheDocument();
    expect(screen.getByLabelText("Create more")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Finish Chain" })).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Finish Chain without Saving" }),
    ).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => {
      const postCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).includes("/api/v1/cash_transactions") && i?.method === "POST",
      );
      expect(postCall).toBeTruthy();
      expect(String(postCall?.[1]?.body)).toContain('"price":-4990');
    });
  });

  it("renders dedicated #show view with installments and attachments section", async () => {
    setAccessToken("test-token");
    buildMockFetch();

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="show" transactionId={10} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Monthly Rent" })).toBeInTheDocument();
    });
    expect(screen.getByText("01/02")).toBeInTheDocument();
  });

  it("links exchange_return rows on #index to /cash/:id/edit even when user_card_id is set", async () => {
    setAccessToken("test-token");
    const fetchSpy = buildMockFetch();
    const baseImpl = fetchSpy.getMockImplementation()!;
    fetchSpy.mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/api/v1/cash_installments")) {
        return jsonResp({
          rows: [
            {
              installment_id: 301,
              cash_transaction_id: 55,
              user_bank_account_id: 3,
              user_bank_account_name: "Checking",
              user_card_id: 9,
              cash_transaction_type: "exchange_return",
              description: "EXCHANGE RETURN",
              comment: null,
              installment_date: "2027-02-01",
              installment_time: "09:15",
              transaction_date: "2027-02-01",
              month: 2,
              year: 2027,
              number: 1,
              cash_installments_count: 1,
              price: 5000,
              transaction_price: 5000,
              balance: 130000,
              paid: false,
              transaction_paid: false,
              investment_type_id: null,
              investment_type_name: null,
              categories: [],
              entities: [],
              line_items: [],
              attachments_count: 0,
            },
          ],
          month_year_counts: [{ year: 2027, month: 2, count: 1 }],
          available_years: [2027],
          default_month_year: 202702,
          active_month_years: [202702],
          total_filtered_cents: 5000,
        });
      }
      return baseImpl(input, init);
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="index" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    const link = await screen.findByRole("link", { name: "EXCHANGE RETURN" });
    expect(link).toHaveAttribute("href", "/cash/55/edit");
  });

  it("disables price, installments, installment prices, and entity modal on #edit for CARD PAYMENT", async () => {
    setAccessToken("test-token");
    const fetchSpy = buildMockFetch();
    const baseImpl = fetchSpy.getMockImplementation()!;
    fetchSpy.mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/api/v1/entities")) {
        return jsonResp({
          entities: [{ id: 7, entity_name: "Nubank", avatar_name: "people/0.png", active: true }],
        });
      }
      if (url.endsWith("/api/v1/cash_transactions/4714")) {
        return jsonResp({
          transaction: {
            id: 4714,
            context_id: 1,
            description: "CARD PAYMENT",
            comment: null,
            date: "2026-12-10T10:00:00",
            month: 12,
            year: 2026,
            starting_price: -50000,
            price: -50000,
            paid: true,
            cash_transaction_type: "CardInstallment",
            cash_installments_count: 1,
            user_card_id: 5,
            user_bank_account_id: 3,
          },
          installments: [
            {
              id: 901,
              number: 1,
              date: "2026-12-10",
              month: 12,
              year: 2026,
              starting_price: -50000,
              price: -50000,
              balance: 100000,
              paid: true,
              order_id: null,
            },
          ],
          categories: [
            {
              id: 11,
              category_name: "CARD PAYMENT",
              built_in: true,
              colour: "#1d4ed8",
              resolved_text_colour: "#ffffff",
            },
          ],
          entities: [{ id: 7, entity_name: "Nubank", avatar_name: "people/0.png" }],
          links: null,
        });
      }
      return baseImpl(input, init);
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="edit" transactionId={4714} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(document.getElementById("cash-tx-desc")).toHaveValue("CARD PAYMENT");
    });
    expect(document.getElementById("cash-tx-desc")).toBeDisabled();
    expect(document.getElementById("cash-tx-comment")).toBeDisabled();
    expect(document.getElementById("cash-tx-price")).toBeDisabled();
    expect(document.getElementById("cash-tx-inst")).toBeDisabled();
    expect(document.getElementById("cash-tx-category-add")).toBeDisabled();
    expect(document.getElementById("cash-tx-entity-add")).toBeDisabled();
    expect(screen.queryByLabelText("Installment 1 price")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nubank" })).not.toBeInTheDocument();
    expect(screen.getByText("Nubank")).toBeInTheDocument();
  });

  it("renders read-only entity chip on #edit for EXCHANGE RETURN", async () => {
    setAccessToken("test-token");
    const fetchSpy = buildMockFetch();
    const baseImpl = fetchSpy.getMockImplementation()!;
    fetchSpy.mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/api/v1/entities")) {
        return jsonResp({
          entities: [{ id: 7, entity_name: "Vih", avatar_name: "people/0.png", active: true }],
        });
      }
      if (url.endsWith("/api/v1/cash_transactions/4715")) {
        return jsonResp({
          transaction: {
            id: 4715,
            context_id: 1,
            description: "EXCHANGE RETURN",
            comment: null,
            date: "2026-12-10T10:00:00",
            month: 12,
            year: 2026,
            starting_price: 5000,
            price: 5000,
            paid: false,
            cash_transaction_type: "Exchange",
            cash_installments_count: 1,
            user_card_id: null,
            user_bank_account_id: 3,
          },
          installments: [
            {
              id: 902,
              number: 1,
              date: "2026-12-10",
              month: 12,
              year: 2026,
              starting_price: 5000,
              price: 5000,
              balance: 100000,
              paid: false,
              order_id: null,
            },
          ],
          categories: [
            {
              id: 12,
              category_name: "EXCHANGE RETURN",
              built_in: true,
              colour: "#15803d",
              resolved_text_colour: "#ffffff",
            },
          ],
          entities: [{ id: 7, entity_name: "Vih", avatar_name: "people/0.png" }],
          links: null,
        });
      }
      return baseImpl(input, init);
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="edit" transactionId={4715} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(document.getElementById("cash-tx-desc")).toHaveValue("EXCHANGE RETURN");
    });
    expect(document.getElementById("cash-tx-category-add")).toBeDisabled();
    expect(document.getElementById("cash-tx-entity-add")).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Vih" })).not.toBeInTheDocument();
    expect(screen.getByText("Vih")).toBeInTheDocument();
  });

  it("prefills #new from fiscal_receipt_draft_id and renders floating switch-to-card link preserving the draft", async () => {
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
      if (url.endsWith("/api/v1/fiscal_drafts/55")) {
        return jsonResp({
          id: 55,
          status: "ready",
          ocr_error: null,
          payload: {
            issuer: "PADARIA CENTRAL",
            total_cents: 4250,
            issued_at: "2026-12-20T14:30:00Z",
            discount_cents: 0,
            freight_cents: 0,
            difference_cents: 0,
            source: "xml",
            items: [{ description: "Cafe", price_cents: 4250 }],
          },
          created_at: "2026-12-20T14:30:00Z",
          updated_at: "2026-12-20T14:30:00Z",
        });
      }
      if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.includes("/api/v1/entities")) return jsonResp({ entities: [] });
      if (url.includes("/api/v1/subscriptions")) return jsonResp({ subscriptions: [] });
      if (url.includes("/api/v1/budgets")) return jsonResp({ budgets: [] });
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="new" urlSearch="?fiscal_receipt_draft_id=55" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("fiscal-draft-banner")).toHaveTextContent("PADARIA CENTRAL");
      expect(document.getElementById("cash-tx-desc")).toHaveValue("PADARIA CENTRAL");
      expect(screen.getByRole("link", { name: /Switch to card transaction/i })).toHaveAttribute(
        "href",
        "/card-transactions/new?fiscal_receipt_draft_id=55",
      );
    });
  });

  it("renders stacked mobile cards instead of table on phone viewport", async () => {
    const originalMatchMedia = window.matchMedia;
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: query === "(max-width: 767px)",
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));

    try {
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
            preference: { default_order_cash_index: "desc", row_color_mode: "none" },
            active_context: null,
          });
        }
        if (url.includes("/api/v1/cash_installments")) {
          return jsonResp({
            rows: [
              {
                installment_id: 901,
                cash_transaction_id: 701,
                number: 1,
                cash_installments_count: 2,
                installment_date: "2026-12-20",
                installment_time: "14:30",
                month: 12,
                year: 2026,
                description: "Mobile Market",
                comment: null,
                price: -5000,
                transaction_price: -10000,
                balance: 20000,
                paid: true,
                can_be_destroyed: true,
                user_bank_account_id: 1,
                user_bank_account_name: "Nubank",
                investment_type_id: null,
                attachments_count: 0,
                categories: [],
                entities: [],
                line_items: [],
              },
            ],
            active_month_years: [202612],
            period_counts: [{ year: 2026, month: 12, count: 1 }],
            total_cents: -5000,
          });
        }
        if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
        if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
        if (url.includes("/api/v1/entities")) return jsonResp({ entities: [] });
        if (url.includes("/api/v1/subscriptions")) return jsonResp({ subscriptions: [] });
        if (url.includes("/api/v1/budgets")) return jsonResp({ budgets: [] });
        return jsonResp({});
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
        expect(screen.getByText("Mobile Market")).toBeInTheDocument();
        expect(screen.getByText("01/02")).toBeInTheDocument();
      });
      expect(screen.queryByRole("table")).not.toBeInTheDocument();
    } finally {
      window.matchMedia = originalMatchMedia;
    }
  });

  it("pre-selects default_cash_transaction_user_bank_account_id on /cash/new when URL has no account param", async () => {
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
          preference: {
            theme: "light",
            landing_page: "cash",
            row_color_mode: "row_coloured",
            default_cash_transaction_date_order: "cash_transaction_date",
            default_cash_transaction_user_bank_account_id: 3,
          },
          active_context: null,
        });
      }
      if (url.includes("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 3,
            bank_id: 1,
            name: "Checking",
            bank_name: "Nubank",
            agency_number: "0001",
            account_number: "12345-6",
            balance: 250000,
            active: true,
            cash_transactions_count: 2,
            income_total: 0,
            outcome_total: -120000,
            cash_transactions_total: -120000,
          },
          {
            id: 5,
            bank_id: 2,
            name: "Savings",
            bank_name: "Inter",
            agency_number: "0001",
            account_number: "99999-9",
            balance: 100000,
            active: true,
            cash_transactions_count: 0,
            income_total: 0,
            outcome_total: 0,
            cash_transactions_total: 0,
          },
        ]);
      }
      if (url.includes("/api/v1/categories")) return jsonResp([]);
      if (url.includes("/api/v1/entities")) return jsonResp([]);
      if (url.includes("/api/v1/budgets")) return jsonResp([]);
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { unmount } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage view="new" urlSearch="" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("combobox", { name: /bank account/i })).toHaveTextContent("Checking");
    });
    expect(screen.getByRole("link", { name: /back/i })).toHaveAttribute("href", "/cash");
    unmount();

    const queryClient2 = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient2}>
        <AuthProvider>
          <CashTransactionsPage view="new" urlSearch="?user_bank_account_id=5" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("combobox", { name: /bank account/i })).toHaveTextContent("Savings");
    });
    expect(screen.getByRole("link", { name: /back/i })).toHaveAttribute(
      "href",
      "/cash?user_bank_account_id=5",
    );
  });

  it("disables amount and shows full-payment hint when paying multiple installments", async () => {
    setAccessToken("test-token");
    let capturedPayPayload: Record<string, unknown> | null = null;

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
          preference: {
            theme: "light",
            landing_page: "cash",
            row_color_mode: "none",
            default_cash_transaction_date_order: "cash_transaction_date",
          },
          active_context: null,
        });
      }
      if (url.includes("/api/v1/cash_installments/pay_multiple") && init?.method === "POST") {
        capturedPayPayload = JSON.parse(String(init.body ?? "{}")) as Record<string, unknown>;
        return jsonResp({ updated_count: 2 });
      }
      if (url.includes("/api/v1/cash_installments")) {
        return jsonResp({
          rows: [
            {
              installment_id: 301,
              cash_transaction_id: 50,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              user_card_id: null,
              cash_transaction_type: "Exchange",
              description: "Loan Return A",
              comment: null,
              installment_date: "2027-02-10",
              installment_time: "09:00",
              transaction_date: "2027-02-10",
              month: 2,
              year: 2027,
              number: 1,
              cash_installments_count: 2,
              price: -2500,
              transaction_price: -7500,
              balance: 0,
              paid: false,
              transaction_paid: false,
              order_id: 1,
              investment_type_id: null,
              can_be_destroyed: true,
              categories: [],
              entities: [],
              line_items: [],
              attachments_count: 0,
            },
            {
              installment_id: 302,
              cash_transaction_id: 50,
              user_bank_account_id: 3,
              user_bank_account_name: "Nubank",
              user_card_id: null,
              cash_transaction_type: "Exchange",
              description: "Loan Return B",
              comment: null,
              installment_date: "2027-03-10",
              installment_time: "09:00",
              transaction_date: "2027-03-10",
              month: 3,
              year: 2027,
              number: 2,
              cash_installments_count: 2,
              price: -5000,
              transaction_price: -7500,
              balance: 0,
              paid: false,
              transaction_paid: false,
              order_id: 2,
              investment_type_id: null,
              can_be_destroyed: true,
              categories: [],
              entities: [],
              line_items: [],
              attachments_count: 0,
            },
          ],
          active_month_years: [202702, 202703],
          period_counts: [
            { year: 2027, month: 2, count: 1 },
            { year: 2027, month: 3, count: 1 },
          ],
          budgets: [],
          total_cents: -7500,
        });
      }
      if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
      if (url.includes("/api/v1/categories")) return jsonResp([]);
      if (url.includes("/api/v1/entities")) return jsonResp([]);
      if (url.includes("/api/v1/subscriptions")) return jsonResp([]);
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CashTransactionsPage urlSearch="?all_month_years=true" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Loan Return A")).toBeInTheDocument();
      expect(screen.getByText("Loan Return B")).toBeInTheDocument();
    });

    const checkboxA = screen.getByLabelText("Select Loan Return A 1/2");
    const checkboxB = screen.getByLabelText("Select Loan Return B 2/2");
    fireEvent.click(checkboxA);
    fireEvent.click(checkboxB);

    const bulkPayBtn = await screen.findByRole("button", { name: /^pay$/i });
    fireEvent.click(bulkPayBtn);

    const amountInput = await screen.findByLabelText(/amount/i);
    expect(amountInput).toBeDisabled();
    expect(amountInput).toHaveValue("75.00");
    expect(
      screen.getByText("2 installments will be paid in full. Only date and time can be changed."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/installment to split/i)).not.toBeInTheDocument();

    const dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: /^pay$/i }));

    await waitFor(() => {
      expect(capturedPayPayload).not.toBeNull();
    });
    const payload = capturedPayPayload as unknown as Record<string, unknown>;
    expect(payload.installment_ids).toEqual([301, 302]);
    expect(payload.price_cents).toBe(-7500);
    expect(payload.split_installment_id).toBeUndefined();
  });
});
