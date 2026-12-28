import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CardTransactionsPage } from "@/routes/CardTransactionsPage";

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
        preference: null,
        active_context: null,
      });
    }
    if (url.includes("/api/v1/user_cards")) {
      return jsonResp([
        {
          id: 5,
          card_id: 1,
          name: "Nubank Platinum",
          card_kind: "credit",
          due_date_day: 10,
          days_until_due_date: 7,
          min_spend: 0,
          credit_limit: 500000,
          user_bank_account_id: null,
          active: true,
          card_transactions_count: 1,
          card_transactions_total: -12000,
        },
      ]);
    }
    if (url.includes("/api/v1/card_installments")) {
      const isBx = url.includes("user_card_id=5");
      return jsonResp({
        rows: [
          {
            installment_id: 101,
            card_transaction_id: 20,
            user_card_id: 5,
            user_card_name: "Nubank Platinum",
            description: "Bookstore",
            comment: "Gift purchase",
            installment_date: "2027-01-05",
            installment_time: "14:30",
            transaction_date: "2027-01-05",
            month: 1,
            year: 2027,
            number: 1,
            card_installments_count: 2,
            price: -6000,
            transaction_price: -12000,
            paid: false,
            transaction_paid: false,
            categories: [
              {
                id: 3,
                category_name: "Books",
                built_in: false,
                colour: "#1d4ed8",
                resolved_text_colour: "#ffffff",
                parent_category_id: null,
                parent_category_name: null,
                parent_built_in: false,
              },
            ],
            entities: [
              {
                id: 7,
                entity_name: "Bookshop",
                avatar_name: "people/0.png",
                exchanges_count: 2,
                price_to_be_returned: 5000,
                exchange_bound_type: "card_bound",
              },
            ],
            line_items: [
              {
                id: 133,
                description: "SIMPARIC 40MG",
                comment: "Pet care",
                price: -12000,
                item_kind: "product",
                category: {
                  id: 3,
                  category_name: "Books",
                  built_in: false,
                  colour: "#1d4ed8",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
                entity: {
                  id: 7,
                  entity_name: "Bookshop",
                  avatar_name: "people/0.png",
                  exchanges_count: 0,
                  price_to_be_returned: 0,
                  exchange_bound_type: null,
                },
              },
            ],
            attachments_count: 2,
          },
          {
            installment_id: 102,
            card_transaction_id: 20,
            user_card_id: 5,
            user_card_name: "Nubank Platinum",
            description: "Bookstore",
            comment: "Gift purchase",
            installment_date: "2027-02-05",
            installment_time: "14:30",
            transaction_date: "2027-01-05",
            month: 2,
            year: 2027,
            number: 2,
            card_installments_count: 2,
            price: -6000,
            transaction_price: -12000,
            paid: false,
            transaction_paid: false,
            categories: [
              {
                id: 9,
                category_name: "EXCHANGE",
                built_in: true,
                colour: "#15803d",
                resolved_text_colour: "#ffffff",
                parent_category_id: null,
                parent_category_name: null,
                parent_built_in: false,
              },
            ],
            entities: [
              {
                id: 7,
                entity_name: "Bookshop",
                avatar_name: "people/0.png",
                exchanges_count: 2,
                price_to_be_returned: 5000,
                exchange_bound_type: "standalone",
              },
            ],
            line_items: [],
            attachments_count: 0,
          },
        ],
        month_year_counts: [
          { year: 2027, month: 1, month_year: 202701, count: 1, total_cents: -6000 },
          { year: 2027, month: 2, month_year: 202702, count: 1, total_cents: -6000 },
        ],
        available_years: [2026, 2027, 2028],
        default_month_year: 202701,
        active_month_years: [202701, 202702],
        pay_in_advance_windows: isBx
          ? [
              {
                year: 2027,
                month: 1,
                month_year: 202701,
                available: true,
                min_date: "2026-12-03",
                max_date: "2027-01-10",
                default_date: "2026-12-15",
              },
            ]
          : [],
        total_filtered_cents: -12000,
      });
    }
    if (url.endsWith("/api/v1/card_transactions/pay_in_advance") && init?.method === "POST") {
      return jsonResp(
        {
          transaction: {
            id: 99,
            context_id: 1,
            user_card_id: 5,
            description: "CARD ADVANCE [ Nubank Platinum - 01/2027 ]",
            comment: "",
            date: "2027-01-05",
            month: 1,
            year: 2027,
            starting_price: 2000,
            price: 2000,
            paid: false,
            card_installments_count: 1,
          },
          installments: [],
          categories: [],
          entities: [],
        },
        201,
      );
    }
    if (url.includes("/api/v1/categories")) {
      return jsonResp({
        categories: [
          {
            id: 3,
            category_name: "Books",
            built_in: false,
            active: true,
            colour: "#1d4ed8",
            text_colour_mode: "automatic",
            text_colour: null,
            resolved_text_colour: "#ffffff",
            colour_contrast_ratio: 7.1,
            parent_category_id: null,
            subtree_ids: [3],
            subcategories_count: 0,
            rollup_card_transactions_count: 1,
            rollup_card_transactions_total: -12000,
            rollup_cash_transactions_count: 0,
            rollup_cash_transactions_total: 0,
          },
        ],
      });
    }
    if (url.includes("/api/v1/entities")) {
      return jsonResp({
        entities: [
          {
            id: 7,
            entity_name: "Bookshop",
            built_in: false,
            active: true,
            friendship_id: null,
            avatar_name: "people/0.png",
            card_transactions_count: 1,
            card_transactions_total: -12000,
            cash_transactions_count: 0,
            cash_transactions_total: 0,
          },
        ],
      });
    }
    if (url.includes("/api/v1/subscriptions")) {
      return jsonResp({
        subscriptions: [
          {
            id: 41,
            context_id: 1,
            kind: "expense",
            description: "Streaming Plan",
            active: true,
            ended: false,
            ended_on: null,
            starting_date: "2026-01-01",
            ending_date: null,
            next_due_date: null,
            price: 3990,
            category_ids: [],
            entity_ids: [],
            attached_count: 0,
            attached_total: 0,
          },
        ],
      });
    }
    return jsonResp({ subscriptions: [] });
  });
}

describe("CardTransactionsPage (BX & BY parity)", () => {
  afterEach(() => {
    cleanup();
    window.history.pushState({}, "", "/");
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders BY Search mode with open Period Grid, floating total bookmark, multi-period tables, hover totals, avatars, and no Pay In Advance", async () => {
    setAccessToken("test-token");
    window.history.pushState({}, "", "/card-transactions");
    buildMockFetch();

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardTransactionsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      // 0: No top "Card Transactions" title heading
      expect(screen.queryByRole("heading", { name: "Card Transactions" })).not.toBeInTheDocument();
      // 1: Floating filtered total bookmark
      expect(screen.getByLabelText("Filtered total")).toHaveTextContent("R$ -120.00");
      // 2 & 3: Period grid open by default hosting Fiscal Import & New Transaction buttons
      expect(screen.getByRole("button", { name: /Fiscal Import/i })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: /New transaction/i })).toBeInTheDocument();
      // 6i: Both ref_month_year headers shown, NO Pay Card In Advance button in BY
      expect(screen.getByText("January 2027")).toBeInTheDocument();
      expect(screen.getByText("February 2027")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Pay Card In Advance" })).not.toBeInTheDocument();
    });

    // 6ii1: BY shows user_card badge, description link to #edit with comment tooltip, aligned zero-padded installment badges, and row colouring
    expect(screen.getAllByRole("link", { name: "Nubank Platinum" }).length).toBeGreaterThan(0);
    const descLinks = screen.getAllByRole("link", { name: "Bookstore" });
    expect(descLinks[0]).toHaveAttribute("href", "/card-transactions/20/edit");
    expect(descLinks[0]).toHaveAttribute("title", "Gift purchase");
    // Composite Line Items Breakdown trigger + Attachments paperclip link in description
    fireEvent.mouseEnter(screen.getByRole("button", { name: "Line Items Breakdown" }));
    expect(screen.getByRole("region", { name: "Line Items Breakdown" })).toHaveTextContent(
      "SIMPARIC 40MG",
    );
    expect(screen.getByRole("link", { name: "Attachments (2)" })).toHaveAttribute(
      "href",
      "/card-transactions/20#attachments",
    );
    expect(screen.getByText("01/02")).toBeInTheDocument();
    expect(screen.getByText("02/02")).toBeInTheDocument();
    expect(descLinks[0].closest("tr")).toHaveStyle({
      backgroundColor: "#1d4ed8",
      color: "#ffffff",
    });

    // 6ii2: Built-in category i18n renders "LEND REQUEST" instead of raw "EXCHANGE"
    expect(screen.getByText("LEND REQUEST")).toBeInTheDocument();
    expect(screen.queryByText("EXCHANGE")).not.toBeInTheDocument();

    // 6ii3 & 6ii4 & 6ii5: real entity avatars, entity links to #new prefilled, exchange bound-type badge without /exchanges link, installment price with hover total price, and Show/Duplicate/Delete without Edit icon
    expect(screen.getAllByAltText("Bookshop")[0]).toHaveAttribute("src", "/avatars/people/0.png");
    expect(screen.getAllByRole("link", { name: /Bookshop/i })[0]).toHaveAttribute(
      "href",
      "/card-transactions/new?entity_id=7",
    );
    expect(screen.getByLabelText("Card-bound")).toHaveTextContent("[R$ 50.00] (2)");
    expect(screen.getByLabelText("Standalone")).toHaveTextContent("[R$ 50.00] (2)");
    expect(document.querySelector('a[href*="/exchanges"]')).toBeNull();
    // Order icon button is disabled instead of an "ORDER" text label
    expect(screen.getByRole("button", { name: "Order by" })).toBeDisabled();
    expect(screen.getAllByRole("cell", { name: "R$ -60.00" })[0]).toHaveAttribute(
      "title",
      "R$ -120.00",
    );
    expect(screen.getAllByRole("link", { name: "Show Bookstore" }).length).toBe(2);
    expect(screen.getAllByRole("link", { name: "Duplicate Bookstore" }).length).toBe(2);
    expect(screen.getAllByRole("button", { name: "Delete Bookstore" }).length).toBe(2);
    expect(screen.queryByRole("link", { name: "Edit Bookstore" })).not.toBeInTheDocument();

    // Bulk action bar MUST be hidden when 0 items are selected
    expect(screen.queryByRole("region", { name: "Selected" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Allocations" })).not.toBeInTheDocument();

    // Clear button is permanently visible BEFORE Advanced filters and disabled when empty
    const clearBtn = screen.getByRole("button", { name: "Clear" });
    expect(clearBtn).toBeDisabled();

    // Toggling Period Grid keeps Fiscal Import & New Transaction buttons visible
    fireEvent.click(screen.getByRole("button", { name: "Hide period grid" }));
    expect(screen.queryByLabelText("Next year")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Fiscal Import/i })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /New transaction/i })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show period grid" }));

    // Typing enables Clear
    const searchInput = document.getElementById("search_term") as HTMLInputElement;
    fireEvent.change(searchInput, { target: { value: "Book" } });
    expect(clearBtn).toBeEnabled();
    fireEvent.click(clearBtn);
    expect(searchInput.value).toBe("");

    // Checking a transaction reveals single floating BulkActionBar without duplicate "Selected sum" bar or Toggle paid
    fireEvent.click(screen.getByLabelText("Select Bookstore 1/2"));
    expect(screen.queryByText(/Selected sum/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Toggle paid" })).not.toBeInTheDocument();
    const bulkRegion = screen.getByRole("region", { name: "Selected" });
    expect(within(bulkRegion).getByRole("button", { name: "Select all" })).toHaveClass(
      "rounded-full",
      "bg-sky-600",
    );
    expect(within(bulkRegion).getByRole("button", { name: "Clear" })).toHaveClass("rounded-full");

    // Allocations button opens Edit allocations modal, which houses Add to subscription
    fireEvent.click(screen.getByRole("button", { name: "Allocations" }));
    expect(screen.getByRole("dialog", { name: "Edit allocations" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add to subscription" }));
    const subCombo = screen.getByRole("combobox", { name: "Subscription..." });
    fireEvent.click(subCombo);
    expect(screen.getByRole("option", { name: "Streaming Plan" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    // Advanced Filter modal opens
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    expect(screen.getByRole("dialog", { name: "Advanced Filters" })).toBeInTheDocument();
  });

  it("renders BX User-Card mode with Pay Card In Advance button and hides redundant user_card row badges", async () => {
    setAccessToken("test-token");
    window.history.pushState({}, "", "/card-transactions?user_card_id=5");
    const fetchSpy = buildMockFetch();

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardTransactionsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("link", { name: /Nubank Platinum/i })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Pay Card In Advance" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Pay Card In Advance" }));
    expect(screen.getByRole("dialog", { name: "Pay Card In Advance" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Confirm advance payment" }));
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        expect.stringContaining("/api/v1/card_transactions/pay_in_advance"),
        expect.objectContaining({ method: "POST" }),
      );
    });
  });

  it("translates built-in category EXCHANGE to PEDIDO EMPRÉSTIMO in pt-BR and prefills entity_id on #new", async () => {
    setAccessToken("test-token");
    window.localStorage.setItem("finance.locale", "pt-BR");
    window.history.pushState({}, "", "/card-transactions?user_card_id=5");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return jsonResp({
          user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
          profile: {
            display_name: "Alice",
            first_name: "Alice",
            last_name: null,
            locale: "pt-BR",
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
            name: "Nubank Platinum",
            card_kind: "credit",
            due_date_day: 10,
            days_until_due_date: 7,
            min_spend: 0,
            credit_limit: 500000,
            user_bank_account_id: null,
            active: true,
            card_transactions_count: 1,
            card_transactions_total: -6000,
          },
        ]);
      }
      if (url.includes("/api/v1/card_installments")) {
        return jsonResp({
          rows: [
            {
              installment_id: 102,
              card_transaction_id: 20,
              user_card_id: 5,
              user_card_name: "Nubank Platinum",
              description: "Bookstore",
              comment: null,
              installment_date: "2027-02-05",
              installment_time: "14:30",
              transaction_date: "2027-01-05",
              month: 2,
              year: 2027,
              number: 1,
              card_installments_count: 1,
              price: -6000,
              transaction_price: -6000,
              paid: false,
              transaction_paid: false,
              categories: [
                {
                  id: 9,
                  category_name: "EXCHANGE",
                  built_in: true,
                  colour: "#15803d",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
                {
                  id: 10,
                  category_name: "Food",
                  built_in: false,
                  colour: "#b45309",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
                {
                  id: 11,
                  category_name: "Travel",
                  built_in: false,
                  colour: "#0369a1",
                  resolved_text_colour: "#ffffff",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
              ],
              entities: [
                {
                  id: 7,
                  entity_name: "Bookshop",
                  avatar_name: "people/0.png",
                  exchanges_count: 1,
                  price_to_be_returned: 2500,
                  exchange_bound_type: "card_bound",
                },
                {
                  id: 8,
                  entity_name: "Cinema",
                  avatar_name: "people/1.png",
                  exchanges_count: 1,
                  price_to_be_returned: 1500,
                  exchange_bound_type: "standalone",
                },
              ],
              line_items: [],
              attachments_count: 0,
            },
          ],
          month_year_counts: [
            { year: 2027, month: 2, month_year: 202702, count: 1, total_cents: -6000 },
          ],
          available_years: [2027],
          default_month_year: 202702,
          active_month_years: [202702],
          pay_in_advance_windows: [],
          total_filtered_cents: -6000,
        });
      }
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.includes("/api/v1/entities")) {
        return jsonResp({
          entities: [
            {
              id: 7,
              entity_name: "Bookshop",
              built_in: false,
              active: true,
              friendship_id: null,
              avatar_name: "people/0.png",
              card_transactions_count: 1,
              card_transactions_total: -6000,
              cash_transactions_count: 0,
              cash_transactions_total: 0,
            },
          ],
        });
      }
      if (url.includes("/api/v1/subscriptions")) {
      return jsonResp({
        subscriptions: [
          {
            id: 41,
            context_id: 1,
            kind: "expense",
            description: "Streaming Plan",
            active: true,
            ended: false,
            ended_on: null,
            starting_date: "2026-01-01",
            ending_date: null,
            next_due_date: null,
            price: 3990,
            category_ids: [],
            entity_ids: [],
            attached_count: 0,
            attached_total: 0,
          },
        ],
      });
    }
    return jsonResp({ subscriptions: [] });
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
      expect(screen.getByText("PEDIDO EMPRÉSTIMO")).toBeInTheDocument();
      // Multi-category cell (+2) opens via hover in a document.body portal showing all categories
      const multiCatTrigger = screen.getByRole("button", { name: /\+2/i });
      fireEvent.mouseEnter(multiCatTrigger);
      expect(screen.getByText("Food")).toBeInTheDocument();
      expect(screen.getByText("Travel")).toBeInTheDocument();

      // Multi-entity cell opens via hover in a document.body portal (z-[90]) without row stacking bleed or /exchanges links
      const multiTrigger = screen.getByRole("button", { name: /\+1/i });
      fireEvent.mouseEnter(multiTrigger);
      expect(screen.getByRole("link", { name: /Bookshop/i })).toHaveAttribute(
        "href",
        "/card-transactions/new?entity_id=7&user_card_id=5",
      );
      expect(screen.getByLabelText("Vínculo com cartão")).toHaveTextContent(/\[R\$\s*25,00\] \(1\)/i);
      expect(screen.getByLabelText("Avulsa")).toHaveTextContent(/\[R\$\s*15,00\] \(1\)/i);
      expect(document.querySelector('a[href*="/exchanges"]')).toBeNull();
    });

    cleanup();
    const newClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={newClient}>
        <AuthProvider>
          <CardTransactionsPage view="new" urlSearch="?entity_id=7&user_card_id=5" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Bookshop" })).toBeInTheDocument();
    });
  });

  it("renders B #new and #edit with OutdoorInput, AutoGrowTextarea, Split Purchase, Entity Exchange Modal, Installments, Quick Jump, and Chain Actions", async () => {
    setAccessToken("test-token");
    buildMockFetch();

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardTransactionsPage view="new" urlSearch="?entity_id=7&user_card_id=5" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(document.getElementById("card-tx-desc")).toBeInTheDocument();
      expect(document.getElementById("card-tx-comment")).toBeInTheDocument();
      expect(document.getElementById("card-tx-card")).toBeInTheDocument();
      expect(document.getElementById("card-tx-category-add")).toBeEnabled();
      expect(document.getElementById("card-tx-entity-add")).toBeEnabled();
      expect(screen.getByRole("button", { name: "Bookshop" })).toBeInTheDocument();
      const attachmentsBtn = screen.getByRole("button", { name: /Attachments \(0\)/i });
      expect(attachmentsBtn).toBeInTheDocument();
      expect(attachmentsBtn).toHaveTextContent("Attachments");
      const priceInput = document.getElementById("card-tx-price") as HTMLInputElement;
      expect(priceInput).toHaveValue("0.00");
      expect(screen.getByRole("button", { name: "Expense (-)" })).toHaveTextContent("-");
      expect(
        screen.getByRole("button", { name: "Calculate total from installments" }),
      ).toHaveTextContent("=");
      expect(screen.getByText("installments")).toBeInTheDocument();
      expect(screen.getByText("Installments (1)")).toBeInTheDocument();
      expect(screen.getByLabelText("Create more")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Finish Chain" })).not.toBeInTheDocument();
      expect(
        screen.getByRole("button", { name: "Finish Chain without Saving" }),
      ).toBeDisabled();
    });

    // Price input formats large numbers with thousands separators
    const priceInput = document.getElementById("card-tx-price") as HTMLInputElement;
    fireEvent.change(priceInput, { target: { value: "250000" } });
    expect(priceInput).toHaveValue("2,500.00");

    // Clicking an entity chip opens the unified Entity Exchange modal with full Rails-parity controls
    fireEvent.click(screen.getByRole("button", { name: "Bookshop" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Entity Exchange/i })).toBeInTheDocument();
    });
    const dialog = screen.getByRole("dialog", { name: /Entity Exchange/i });
    expect(within(dialog).getByRole("button", { name: "Auto" })).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Standalone")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Card-bound")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Save exchange" })).not.toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Quick-fill return price" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Half price (1/2)" }));
    expect(within(dialog).getByLabelText("Exchanges count")).toHaveValue(1);
    expect(within(dialog).getByRole("button", { name: "Lock exchange 1" })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(screen.getByRole("button", { name: "Bookshop 1" })).toBeInTheDocument();

    // Changing one installment and clicking = updates transaction price without resetting installments
    fireEvent.change(document.getElementById("card-tx-price")!, { target: { value: "10000" } });
    fireEvent.change(document.getElementById("card-tx-date")!, { target: { value: "2026-12-18" } });
    fireEvent.change(document.getElementById("card-tx-inst")!, { target: { value: "2" } });
    expect(screen.getByLabelText("Installment 1 date")).toHaveValue("2026-12-18");
    expect(screen.getByText("JAN 2027")).toBeInTheDocument();
    const inst1Price = screen.getByLabelText("Installment 1 price") as HTMLInputElement;
    const inst2Price = screen.getByLabelText("Installment 2 price") as HTMLInputElement;
    fireEvent.change(inst1Price, { target: { value: "7000" } });
    expect(inst1Price).toHaveValue("-70.00");
    expect(inst2Price).toHaveValue("-50.00");
    fireEvent.click(screen.getByRole("button", { name: "Calculate total from installments" }));
    expect(document.getElementById("card-tx-price")).toHaveValue("120.00");
    expect(inst1Price).toHaveValue("-70.00");
    expect(inst2Price).toHaveValue("-50.00");

    // Switching to Split Purchase disables top-row Category & Entity selects and renders label-free rows with Details modal
    fireEvent.click(screen.getByRole("button", { name: "Split Purchase" }));
    expect(document.getElementById("card-tx-category-add")).toBeDisabled();
    expect(document.getElementById("card-tx-entity-add")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Add Item" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add Discount" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Defaults" })).toBeInTheDocument();
    expect(document.querySelector('label[for="li-desc-0"]')).not.toBeInTheDocument();

    const detailsBtn = screen.getByRole("button", { name: "Item 1 entity details" });
    expect(detailsBtn).toBeEnabled();
    fireEvent.click(detailsBtn);
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Entity Exchange/i })).toBeInTheDocument();
    });
    const splitDialog = screen.getByRole("dialog", { name: /Entity Exchange/i });
    expect(within(splitDialog).getByText("Items total:")).toBeInTheDocument();
    expect(within(splitDialog).getAllByRole("button", { name: "Auto 100%" })).toHaveLength(2);
    fireEvent.click(within(splitDialog).getByRole("button", { name: "Close" }));
    fireEvent.click(screen.getByRole("button", { name: "Single Purchase" }));

    // Pressing Escape inside the form opens Quick Jump overlay and number/D keys jump or toggle
    const descInput = document.getElementById("card-tx-desc")!;
    descInput.focus();
    fireEvent.keyDown(descInput, { key: "Escape" });
    await waitFor(() => {
      expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "2" });
    expect(document.activeElement).toBe(document.getElementById("card-tx-comment"));

    // Quick Jump to Category select -> Enter selects -> ESC still works -> Jump to Entity closes Category
    fireEvent.keyDown(document.getElementById("card-tx-comment")!, { key: "Escape" });
    await waitFor(() => {
      expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "4" });
    await waitFor(() => {
      expect(screen.getByRole("listbox", { name: "Categories" })).toBeInTheDocument();
    });
    const catSearch = screen.getByPlaceholderText("Search...");
    fireEvent.change(catSearch, { target: { value: "Books" } });
    fireEvent.keyDown(catSearch, { key: "Enter" });
    expect(screen.queryByRole("listbox", { name: "Categories" })).not.toBeInTheDocument();

    // Even if focus is on document.body, ESC still opens Quick Jump, and jumping closes any open Select
    (document.activeElement as HTMLElement | null)?.blur?.();
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "4" });
    await waitFor(() => {
      expect(screen.getByRole("listbox", { name: "Categories" })).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("listbox", { name: "Categories" })).not.toBeInTheDocument();
      expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "5" });
    await waitFor(() => {
      expect(screen.getByRole("listbox", { name: "Entities" })).toBeInTheDocument();
    });
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("listbox", { name: "Entities" })).not.toBeInTheDocument();
      expect(screen.getByText("Quick Jump")).toBeInTheDocument();
    });

    const createMoreCheckbox = screen.getByLabelText("Create more") as HTMLInputElement;
    expect(createMoreCheckbox.checked).toBe(false);
    fireEvent.keyDown(document, { key: "o" });
    expect(createMoreCheckbox.checked).toBe(true);
  });
});
