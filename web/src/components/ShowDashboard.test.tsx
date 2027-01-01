import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ReferencesYearCarousel,
  ShowSectionCard,
} from "@/components/ShowDashboard";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { BankAccountsPage } from "@/routes/BankAccountsPage";
import { BudgetsPage } from "@/routes/BudgetsPage";
import { CardTransactionsPage } from "@/routes/CardTransactionsPage";
import { CashTransactionsPage } from "@/routes/CashTransactionsPage";
import { CategoriesPage } from "@/routes/CategoriesPage";
import { EntitiesPage } from "@/routes/EntitiesPage";
import { PiggyBanksPage } from "@/routes/PiggyBanksPage";
import { SubscriptionsPage } from "@/routes/SubscriptionsPage";
import { UserCardsPage } from "@/routes/UserCardsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

function renderWithProviders(ui: ReactNode) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <NotificationProvider>{ui}</NotificationProvider>
      </AuthProvider>
    </QueryClientProvider>,
  );
}

function mockShowFetch() {
  return vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
    const url = typeof input === "string" ? input : input.toString();
    if (url.endsWith("/api/v1/auth/me")) {
      return jsonResp({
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
      });
    }
    if (url.endsWith("/api/v1/banks")) {
      return jsonResp([{ id: 1, bank_name: "Nubank" }]);
    }
    if (url.endsWith("/api/v1/cards")) {
      return jsonResp([{ id: 1, card_name: "Mastercard" }]);
    }
    if (url.endsWith("/api/v1/user_bank_accounts/1")) {
      return jsonResp({
        id: 1,
        bank_id: 1,
        bank_name: "Nubank",
        name: "Main Checking",
        agency_number: 1,
        account_number: 12345,
        active: true,
        balance: 250000,
        cash_transactions_count: 1,
        cash_transactions_total: -5000,
        income_total: 0,
        outcome_total: -5000,
      });
    }
    if (url.endsWith("/api/v1/user_bank_accounts")) {
      return jsonResp([]);
    }
    if (url.endsWith("/api/v1/user_cards/5")) {
      return jsonResp({
        id: 5,
        card_id: 1,
        card_brand_name: "Mastercard",
        name: "Nubank Violeta",
        card_kind: "credit",
        due_date_day: 10,
        days_until_due_date: 7,
        min_spend: 100000,
        credit_limit: 500000,
        user_bank_account_id: null,
        active: true,
        card_transactions_count: 1,
        card_transactions_total: -12000,
        current_closing_date: "2026-12-03",
        current_due_date: "2026-12-10",
      });
    }
    if (url.endsWith("/api/v1/user_cards/5/references")) {
      return jsonResp([
        {
          id: 11,
          user_card_id: 5,
          context_id: 1,
          month: 12,
          year: 2026,
          reference_closing_date: "2026-12-03",
          reference_date: "2026-12-10",
          has_unpaid_invoice: true,
        },
        {
          id: 12,
          user_card_id: 5,
          context_id: 1,
          month: 1,
          year: 2027,
          reference_closing_date: "2027-01-03",
          reference_date: "2027-01-10",
          has_unpaid_invoice: true,
        },
      ]);
    }
    if (url.endsWith("/api/v1/categories")) {
      return jsonResp({
        categories: [
          {
            id: 10,
            category_name: "Groceries",
            built_in: false,
            active: true,
            colour: "#16a34a",
            text_colour_mode: "automatic",
            text_colour: null,
            resolved_text_colour: "#ffffff",
            colour_contrast_ratio: 4.8,
            parent_category_id: null,
            subtree_ids: [10],
            subcategories_count: 0,
            rollup_card_transactions_count: 1,
            rollup_card_transactions_total: -12000,
            rollup_cash_transactions_count: 1,
            rollup_cash_transactions_total: -5000,
          },
        ],
      });
    }
    if (url.endsWith("/api/v1/entities/7")) {
      return jsonResp({
        id: 7,
        entity_name: "Market",
        built_in: false,
        active: true,
        friendship_id: null,
        avatar_name: "people/1.png",
        card_transactions_count: 1,
        card_transactions_total: -12000,
        cash_transactions_count: 1,
        cash_transactions_total: -5000,
      });
    }
    if (url.endsWith("/api/v1/entities")) {
      return jsonResp({ entities: [] });
    }
    if (url.includes("/api/v1/cash_installments")) {
      return jsonResp({
        rows: [
          {
            installment_id: 101,
            cash_transaction_id: 201,
            user_bank_account_id: 1,
            user_bank_account_name: "Main Checking",
            user_card_id: null,
            cash_transaction_type: "ordinary",
            description: "Supermarket",
            comment: null,
            installment_date: "2026-12-10",
            installment_time: "09:00",
            transaction_date: "2026-12-10",
            month: 12,
            year: 2026,
            number: 1,
            cash_installments_count: 1,
            price: -5000,
            transaction_price: -5000,
            balance: 250000,
            paid: true,
            transaction_paid: true,
            order_id: 1,
            investment_type_id: null,
            can_be_destroyed: true,
            categories: [
              {
                id: 10,
                category_name: "Groceries",
                built_in: false,
                colour: "#16a34a",
                resolved_text_colour: "#ffffff",
                parent_category_id: null,
                parent_category_name: null,
                parent_built_in: false,
              },
            ],
            entities: [
              {
                id: 7,
                entity_name: "Market",
                avatar_name: "people/1.png",
                exchanges_count: 0,
                price_to_be_returned: 0,
                exchange_bound_type: null,
              },
            ],
            line_items: [],
            attachments_count: 0,
          },
        ],
        month_year_counts: [],
        available_years: [2026],
        default_month_year: 202612,
        active_month_years: [202612],
        total_filtered_cents: -5000,
      });
    }
    if (url.includes("/api/v1/card_installments")) {
      return jsonResp({
        rows: [
          {
            installment_id: 301,
            card_transaction_id: 401,
            user_card_id: 5,
            user_card_name: "Nubank Violeta",
            description: "Pharmacy",
            comment: null,
            installment_date: "2026-12-12",
            installment_time: "14:00",
            transaction_date: "2026-12-12",
            month: 12,
            year: 2026,
            number: 1,
            card_installments_count: 1,
            price: -12000,
            transaction_price: -12000,
            paid: false,
            transaction_paid: false,
            categories: [
              {
                id: 10,
                category_name: "Groceries",
                built_in: false,
                colour: "#16a34a",
                resolved_text_colour: "#ffffff",
                parent_category_id: null,
                parent_category_name: null,
                parent_built_in: false,
              },
            ],
            entities: [
              {
                id: 7,
                entity_name: "Market",
                avatar_name: "people/1.png",
                exchanges_count: 0,
                price_to_be_returned: 0,
                exchange_bound_type: null,
              },
            ],
            line_items: [],
            attachments_count: 0,
          },
        ],
        month_year_counts: [],
        available_years: [2026],
        default_month_year: 202612,
        active_month_years: [202612],
        pay_in_advance_windows: [],
        total_filtered_cents: -12000,
      });
    }
    return jsonResp({});
  });
}

describe("Group A (#show) Dashboard Parity", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("toggles ShowSectionCard content and switches ReferencesYearCarousel years", () => {
    vi.spyOn(Date.prototype, "getFullYear").mockReturnValue(2026);
    renderWithProviders(
      <>
        <ShowSectionCard title="Breakdown" defaultOpen={false}>
          <p>Inner breakdown content</p>
        </ShowSectionCard>
        <ReferencesYearCarousel
          references={[
            {
              id: 1,
              user_card_id: 5,
              context_id: 1,
              month: 12,
              year: 2026,
              reference_closing_date: "2026-12-03",
              reference_date: "2026-12-10",
              has_unpaid_invoice: true,
            },
            {
              id: 2,
              user_card_id: 5,
              context_id: 1,
              month: 1,
              year: 2027,
              reference_closing_date: "2027-01-03",
              reference_date: "2027-01-10",
              has_unpaid_invoice: true,
            },
          ]}
          locale="en"
          isPt={false}
          emptyLabel="Empty"
        />
      </>,
    );

    expect(screen.queryByText("Inner breakdown content")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Breakdown" }));
    expect(screen.getByText("Inner breakdown content")).toBeInTheDocument();

    expect(screen.getByText("12/2026")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(screen.getByText("01/2027")).toBeInTheDocument();
  });

  it("renders A1 BankAccountsPage #show with Summary, Account Movement, and collapsible Categories/Entities", async () => {
    setAccessToken("test-token");
    mockShowFetch();
    renderWithProviders(<BankAccountsPage view="show" accountId={1} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Main Checking" })).toBeInTheDocument();
    });
    expect(screen.getByRole("link", { name: "View transactions" })).toHaveAttribute(
      "href",
      "/cash?user_bank_account_id=1",
    );
    expect(screen.getByRole("link", { name: "History" })).toHaveAttribute(
      "href",
      "/audits?item_type=UserBankAccount&item_id=1",
    );
    expect(screen.getByText("Account Movement")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Categories" }));
    expect(await screen.findByText("Groceries")).toBeInTheDocument();
  });

  it("renders A2 UserCardsPage #show with Summary, References carousel, Card Movement, and Categories/Entities", async () => {
    vi.spyOn(Date.prototype, "getFullYear").mockReturnValue(2026);
    setAccessToken("test-token");
    mockShowFetch();
    renderWithProviders(<UserCardsPage view="show" userCardId={5} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Nubank Violeta" })).toBeInTheDocument();
      expect(screen.getByText("12/2026")).toBeInTheDocument();
    });
    expect(screen.getByText("References")).toBeInTheDocument();
    expect(screen.getByText("Card Movement")).toBeInTheDocument();
  });

  it("renders A3 CategoriesPage #show and A4 EntitiesPage #show with Allocation Trend and Pie Breakdowns", async () => {
    setAccessToken("test-token");
    mockShowFetch();
    renderWithProviders(<CategoriesPage view="show" categoryId={10} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Groceries" })).toBeInTheDocument();
    });
    expect(screen.getByText("Allocation Trend")).toBeInTheDocument();
    expect(await screen.findByText("Market")).toBeInTheDocument();

    cleanup();
    renderWithProviders(<EntitiesPage view="show" entityId={7} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Market" })).toBeInTheDocument();
    });
    expect(screen.getByText("Allocation Trend")).toBeInTheDocument();
    expect(await screen.findByText("Groceries")).toBeInTheDocument();
  });

  it("renders BX/BY CardTransactionsPage #show with Summary, Line Items, Installments, Exchanges, Attachments, and Delete confirmation", async () => {
    setAccessToken("test-token");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResp({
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
        });
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return jsonResp([
          {
            id: 5,
            card_id: 1,
            card_brand_name: "Mastercard",
            name: "Nubank Violeta",
            card_kind: "credit",
            due_date_day: 10,
            days_until_due_date: 7,
            min_spend: null,
            credit_limit: 500000,
            user_bank_account_id: null,
            active: true,
            card_transactions_count: 1,
            card_transactions_total: -12000,
            current_closing_date: "2026-12-03",
            current_due_date: "2026-12-10",
          },
        ]);
      }
      if (url.endsWith("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.endsWith("/api/v1/entities")) return jsonResp({ entities: [] });
      if (url.endsWith("/api/v1/subscriptions")) return jsonResp({ subscriptions: [] });
      if (url.endsWith("/api/v1/card_transactions/21077")) {
        return jsonResp({
          transaction: {
            id: 21077,
            context_id: 1,
            user_card_id: 5,
            description: "Hardware Store",
            comment: "Split receipt",
            date: "2026-12-15T15:00",
            month: 12,
            year: 2026,
            starting_price: -12000,
            price: -12000,
            paid: false,
            card_installments_count: 2,
          },
          installments: [
            {
              id: 801,
              cash_transaction_id: 901,
              number: 1,
              date: "2026-12-15",
              month: 12,
              year: 2026,
              starting_price: -6000,
              price: -6000,
              paid: true,
              card_installments_count: 2,
            },
            {
              id: 802,
              cash_transaction_id: 902,
              number: 2,
              date: "2027-01-15",
              month: 1,
              year: 2027,
              starting_price: -6000,
              price: -6000,
              paid: false,
              card_installments_count: 2,
            },
          ],
          categories: [
            {
              id: 10,
              category_name: "Home",
              built_in: false,
              colour: "#0ea5e9",
              resolved_text_colour: "#ffffff",
              parent_category_id: null,
              parent_category_name: null,
              parent_built_in: false,
            },
          ],
          entities: [
            {
              id: 7,
              entity_name: "Bob",
              avatar_name: "people/1.png",
              exchanges_count: 1,
              price_to_be_returned: 3000,
              exchange_bound_type: "card_bound",
            },
          ],
          invoice_cash_transactions: [
            {
              id: 901,
              description: "CARD PAYMENT [ Nubank Violeta - 12/2026 ]",
              date: "2026-12-10",
              month: 12,
              year: 2026,
              price: -6000,
              paid: true,
            },
            {
              id: 902,
              description: "CARD PAYMENT [ Nubank Violeta - 01/2027 ]",
              date: "2027-01-10",
              month: 1,
              year: 2027,
              price: -6000,
              paid: false,
            },
          ],
          links: {
            subscription: { id: 12, description: "Tooling Plan" },
            advance_cash_transaction: null,
            reference: {
              record_type: "CashTransaction",
              id: 700,
              description: "Original Hardware Budget",
            },
            descendants: [
              {
                record_type: "CashTransaction",
                id: 950,
                description: "Hardware Store",
              },
            ],
          },
        });
      }
      if (url.includes("/api/v1/line_items")) {
        return jsonResp({
          line_items: [
            {
              id: 1,
              transactable_type: "CardTransaction",
              transactable_id: 21077,
              description: "Drill Bit Set",
              item_kind: "product",
              price: -12000,
              comment: null,
              friend_notification_intent: null,
              category_id: 10,
              category_name: "Home",
              category_colour: "#0ea5e9",
              category_resolved_text_colour: "#ffffff",
              category_built_in: false,
              entity_id: 7,
              entity_name: "Bob",
              entity_avatar_name: "people/1.png",
            },
          ],
        });
      }
      if (url.includes("/api/v1/attachments")) {
        return jsonResp({
          attachments: [
            {
              id: 44,
              blob_id: 88,
              name: "receipts",
              record_type: "CardTransaction",
              record_id: 21077,
              filename: "nota-fiscal.pdf",
              content_type: "application/pdf",
              byte_size: 4096,
              checksum: null,
              created_at: "2026-12-15T18:00:00Z",
            },
          ],
        });
      }
      if (url.includes("/api/v1/entity_transactions")) {
        return jsonResp({
          entity_transactions: [
            {
              id: 55,
              entity_id: 7,
              transactable_type: "CardTransaction",
              transactable_id: 21077,
              is_payer: false,
              status: "pending",
              price: 3000,
              price_to_be_returned: 3000,
              exchanges_count: 1,
              loan_return_percentage: 25,
              exchanges: [
                {
                  id: 77,
                  entity_transaction_id: 55,
                  cash_transaction_id: 950,
                  cash_transaction_paid: true,
                  bound_type: "card_bound",
                  exchange_type: "lend_request",
                  number: 1,
                  starting_price: 3000,
                  price: 3000,
                  date: "2026-12-15",
                  month: 12,
                  year: 2026,
                },
              ],
            },
          ],
        });
      }
      return jsonResp({});
    });

    renderWithProviders(<CardTransactionsPage view="show" transactionId={21077} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Hardware Store" })).toBeInTheDocument();
    });
    expect(screen.getByText("Partially paid")).toBeInTheDocument();
    expect(screen.getByText("Composite")).toBeInTheDocument();
    expect(screen.getByText("Line Items Breakdown (1)")).toBeInTheDocument();
    expect(screen.getByText("Drill Bit Set")).toBeInTheDocument();
    expect(screen.getAllByText("Home")).toHaveLength(2);
    expect(screen.getAllByRole("link", { name: "Home" })).toHaveLength(1);
    expect(screen.getAllByText("Bob")).toHaveLength(3);
    expect(screen.getAllByRole("link", { name: "Bob" })).toHaveLength(2);
    expect(screen.getByText("Installments & Invoices")).toBeInTheDocument();
    expect(screen.getByText("Card Installments")).toBeInTheDocument();
    expect(screen.getByText("Invoices")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Toggle paid/i })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "#901" })).toHaveAttribute("href", "/cash/901");
    expect(screen.getByText("Attachments (1)")).toBeInTheDocument();
    expect(screen.getByText("nota-fiscal.pdf")).toBeInTheDocument();
    expect(screen.getByText("Non-Payer")).toBeInTheDocument();
    expect(screen.getByText("Card Bound")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "01/01" })).toHaveAttribute("href", "/cash/950");
    expect(screen.getByRole("link", { name: /Tooling Plan/i })).toHaveAttribute(
      "href",
      "/subscriptions/12",
    );
    expect(screen.getByRole("link", { name: /Original Hardware Budget/i })).toHaveAttribute(
      "href",
      "/cash/700",
    );
    expect(screen.getByText("Reference Descendants (1)")).toBeInTheDocument();
    expect(screen.queryByText("User Card")).not.toBeInTheDocument();
    expect(screen.queryByText("Invoice Cash Tx")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("dialog", { name: "Confirm deletion" })).toBeInTheDocument();
  });

  it("renders C1 CashTransactionsPage #show with Summary, Installments, Exchanges, Links, and ConfirmDeleteDialog", async () => {
    setAccessToken("test-token");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = String(input);
      if (url.includes("/api/v1/auth/me")) {
        return jsonResp({ user: { id: 1, email: "test@example.com" }, preference: { locale: "en" } });
      }
      if (url.includes("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 1,
            name: "Main Checking",
            bank_id: 1,
            bank_name: "Bank",
            active: true,
            starting_balance: 0,
            balance: 250000,
            credit: false,
          },
        ]);
      }
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.includes("/api/v1/entities")) {
        return jsonResp({
          entities: [{ id: 7, entity_name: "Bob", avatar_name: "people/1.png", entity_type: "person" }],
        });
      }
      if (url.includes("/api/v1/cash_transactions/10500")) {
        return jsonResp({
          transaction: {
            id: 10500,
            context_id: 1,
            description: "PIX Transfer Rent",
            comment: "December rent",
            date: "2026-12-10",
            month: 12,
            year: 2026,
            starting_price: -180000,
            price: -180000,
            paid: true,
            cash_transaction_type: "ordinary",
            cash_installments_count: 1,
            user_card_id: null,
            user_bank_account_id: 1,
          },
          installments: [
            {
              id: 601,
              number: 1,
              date: "2026-12-10",
              month: 12,
              year: 2026,
              starting_price: -180000,
              price: -180000,
              balance: 250000,
              paid: true,
            },
            {
              id: 602,
              number: 2,
              date: "2027-01-10",
              month: 1,
              year: 2027,
              starting_price: -180000,
              price: -180000,
              balance: 250000,
              paid: false,
            },
          ],
          categories: [],
          entities: [],
          links: {
            subscription: { id: 8, description: "Apartment Rent" },
            reference: null,
            piggy_bank_return: null,
            piggy_bank_contributions: [],
            descendants: [],
          },
          piggy_bank_return_summary: {
            baseline_cents: 4800000,
            adjustments_cents: 94119,
            valuations: [
              {
                id: 2061,
                description: "OBSERVED NET RECONCILIATION",
                date: "2026-12-14",
                price: 1704,
              },
            ],
          },
        });
      }
      if (url.includes("/api/v1/line_items")) return jsonResp({ line_items: [] });
      if (url.includes("/api/v1/attachments")) return jsonResp({ attachments: [] });
      if (url.includes("/api/v1/entity_transactions")) return jsonResp({ entity_transactions: [] });
      return jsonResp({});
    });

    renderWithProviders(<CashTransactionsPage view="show" transactionId={10500} />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "PIX Transfer Rent" })).toBeInTheDocument();
    });
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "Main Checking" })).toHaveAttribute(
        "href",
        "/accounts/1",
      );
    });
    expect(screen.getByText("Piggy Bank Return")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "OBSERVED NET RECONCILIATION" })).toHaveAttribute(
      "href",
      "/piggy-banks/2061",
    );
    fireEvent.click(screen.getByRole("button", { name: "Reconcile Valuation" }));
    expect(screen.getByRole("dialog", { name: "Reconcile Piggy Bank Net" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    expect(screen.getByText("No exchanges.")).toBeInTheDocument();
    expect(screen.getByText("No attachments.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Apartment Rent/i })).toHaveAttribute(
      "href",
      "/subscriptions/8",
    );
    const markUnpaidBtn = screen.getByRole("button", { name: "Mark as unpaid" });
    expect(markUnpaidBtn).toBeInTheDocument();
    fireEvent.click(markUnpaidBtn);
    expect(screen.getByRole("dialog", { name: "Mark as unpaid" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("dialog", { name: "Confirm deletion" })).toBeInTheDocument();
  });

  it("renders C2 BudgetsPage, C3 PiggyBanksPage, and C4 SubscriptionsPage #show dashboards", async () => {
    setAccessToken("test-token");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = String(input);
      if (url.includes("/api/v1/auth/me")) {
        return jsonResp({ user: { id: 1, email: "test@example.com" }, preference: { locale: "en" } });
      }
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.includes("/api/v1/entities")) return jsonResp({ entities: [] });
      if (url.includes("/api/v1/user_bank_accounts")) {
        return jsonResp({
          accounts: [
            {
              id: 2,
              user_bank_account_name: "Piggy Savings",
              bank_id: 1,
              bank_name: "Bank",
              active: true,
              starting_balance: 0,
              balance: 500000,
              credit: false,
            },
          ],
        });
      }
      if (url.includes("/api/v1/investment_types")) {
        return jsonResp({
          investment_types: [{ id: 1, investment_type_name: "CDB", code: "cdb", built_in: true }],
        });
      }
      if (url.includes("/api/v1/budgets/55")) {
        return jsonResp({
          id: 55,
          context_id: 1,
          description: "Groceries Monthly",
          month: 12,
          year: 2026,
          value: -100000,
          starting_value: -100000,
          remaining_value: -55000,
          balance: null,
          inclusive: true,
          first_installment_only: false,
          active: true,
          category_ids: [],
          entity_ids: [],
          categories: [],
          entities: [],
          matched_transactions: [
            {
              transactable_type: "CardTransaction",
              transactable_id: 21077,
              description: "Hardware Store",
              line_item_description: "Drill Bit Set",
              comment: "Bought for workshop",
              date: "2026-12-15",
              installment_number: 1,
              installments_count: 2,
              source_name: "Nubank Violeta",
              paid: true,
              amount_cents: -45000,
              categories: [
                {
                  id: 10,
                  category_name: "Home",
                  built_in: false,
                  colour: "#0ea5e9",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
                {
                  id: 11,
                  category_name: "Tools",
                  built_in: false,
                  colour: "#16a34a",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
              ],
              entities: [
                {
                  id: 7,
                  entity_name: "Bob",
                  avatar_name: "people/1.png",
                  exchanges_count: 0,
                  price_to_be_returned: 0,
                  exchange_bound_type: null,
                },
              ],
            },
          ],
        });
      }
      if (url.includes("/api/v1/investments/77")) {
        return jsonResp({
          id: 77,
          context_id: 1,
          description: "CDB Yield Dec",
          date: "2026-12-15",
          month: 12,
          year: 2026,
          price: 15000,
          user_bank_account_id: 2,
          user_bank_account_name: "Piggy Savings",
          investment_type_id: 1,
          investment_type_name: "CDB",
          investment_type_code: "cdb",
          cash_transaction_id: 888,
          piggy_bank_return_cash_transaction_id: null,
          piggy_bank_id: null,
          piggy_bank_return_price: null,
          piggy_bank_iof_exempt_on: null,
        });
      }
      if (url.includes("/api/v1/cash_transactions/888")) {
        return jsonResp({
          transaction: {
            id: 888,
            context_id: 1,
            description: "CDB Projection",
            comment: null,
            date: "2026-12-15",
            month: 12,
            year: 2026,
            starting_price: 15000,
            price: 15000,
            paid: true,
            cash_transaction_type: "investment",
            cash_installments_count: 1,
            user_card_id: null,
            user_bank_account_id: 2,
          },
          installments: [],
          categories: [],
          entities: [],
          links: {
            subscription: null,
            reference: null,
            piggy_bank_return: null,
            piggy_bank_contributions: [],
            descendants: [],
          },
        });
      }
      if (url.includes("/api/v1/subscriptions/19")) {
        return jsonResp({
          subscription: {
            id: 19,
            description: "Fiber Internet",
            price: -12000,
            comment: "Home ISP",
            status: "active",
            subscription_kind: "expense",
            main_category_id: 10,
            main_category_name: "Utilities",
            main_category_colour: "#0ea5e9",
            main_category_text_colour: "#ffffff",
            cash_transactions_count: 1,
            card_transactions_count: 0,
            can_be_destroyed: false,
            category_ids: [],
            entity_ids: [],
            categories: [],
            entities: [],
          },
          attached_transactions: [
            {
              transactable_type: "CashTransaction",
              transactable_id: 999,
              description: "ISP Dec Bill",
              date: "2026-12-20",
              price: -12000,
              paid: false,
            },
          ],
        });
      }
      return jsonResp({});
    });

    renderWithProviders(<BudgetsPage view="show" budgetId={55} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Groceries Monthly" })).toBeInTheDocument();
    });
    expect(screen.getByText("Definition")).toBeInTheDocument();
    expect(screen.getByText("Consumption")).toBeInTheDocument();
    expect(screen.getByText("Period Progress")).toBeInTheDocument();
    expect(screen.getByText("Transactions (1)")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Hardware Store" })).toHaveAttribute(
      "href",
      "/card-transactions/21077",
    );
    expect(screen.getByRole("link", { name: "Hardware Store" })).toHaveAttribute(
      "title",
      "Bought for workshop",
    );
    expect(screen.getByText("Home")).toBeInTheDocument();
    expect(screen.getByText("+1")).toBeInTheDocument();
    expect(screen.getByText("Bob")).toBeInTheDocument();
    cleanup();

    renderWithProviders(<PiggyBanksPage view="show" investmentId={77} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "CDB Yield Dec" })).toBeInTheDocument();
    });
    expect(screen.getByText("Ordinary Investment")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "CDB Projection" })).toHaveAttribute(
      "href",
      "/cash/888",
    );
    cleanup();

    renderWithProviders(<SubscriptionsPage view="show" subscriptionId={19} />);
    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Fiber Internet" })).toBeInTheDocument();
    });
    expect(screen.getByText("Open Transactions (1)")).toBeInTheDocument();
    expect(screen.getByText("Paid History (0)")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "ISP Dec Bill" })).toHaveAttribute("href", "/cash/999");
  });
});
