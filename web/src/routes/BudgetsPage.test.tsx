import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { BudgetsPage } from "@/routes/BudgetsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("BudgetsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders C2 parity #index with period grid, filters, reworked performance card, checkboxes, and bulk bar", async () => {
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
          preference: {
            theme: "light",
            landing_page: "budgets",
            row_color_mode: "row_coloured",
            default_card_transaction_date_order: "card_installment_date",
            default_cash_transaction_date_order: "cash_installment_date",
          },
          active_context: null,
        });
      }
      if (url.includes("/api/v1/budgets/bulk") && init?.method === "POST") {
        return jsonResp({ affected_count: 1 });
      }
      if (url.includes("/api/v1/budgets")) {
        return jsonResp({
          budgets: [
            {
              id: 3,
              context_id: 1,
              description: "[ Groceries ] && ( Market )",
              month: 2,
              year: 2027,
              value: -50000,
              starting_value: -50000,
              remaining_value: -30000,
              balance: null,
              inclusive: true,
              first_installment_only: false,
              active: true,
              category_ids: [1],
              entity_ids: [2],
              categories: [
                {
                  id: 1,
                  category_name: "Groceries",
                  built_in: false,
                  colour: "#112233",
                  resolved_text_colour: "#FFFFFF",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
              ],
              entities: [
                {
                  id: 2,
                  entity_name: "Market",
                  avatar_name: null,
                  exchanges_count: 0,
                  price_to_be_returned: 0,
                  exchange_bound_type: null,
                },
              ],
            },
          ],
          month_year_counts: [
            { year: 2027, month: 2, month_year: 202702, count: 1, total_cents: -50000 },
          ],
          available_years: [2027],
          default_month_years: [202702, 202703],
          active_month_years: [202702, 202703],
          total_filtered_cents: -50000,
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({
          categories: [
            {
              id: 1,
              category_name: "Groceries",
              built_in: false,
              active: true,
              colour: "#112233",
              text_colour_mode: "automatic",
              resolved_text_colour: "#FFFFFF",
              parent_category_id: null,
            },
          ],
        });
      }
      return jsonResp({ entities: [] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <BudgetsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("BUDGET: R$ -500.00")).toBeInTheDocument();
    });

    // Period grid open without Fiscal Import; New budget link present; Filtered Total bookmark present
    expect(screen.queryByRole("button", { name: /Fiscal Import/i })).toBeNull();
    expect(screen.getByRole("link", { name: "New budget" })).toHaveAttribute("href", "/budgets/new");
    expect(screen.getByLabelText("Filtered total")).toHaveTextContent("R$ -500.00");

    // Cash-dress-code DataTable + full-width progress bar row below + INC/N/N rule chips + vertical action menu
    const budgetRow = document.querySelector('tr[data-row-kind="budget"]');
    expect(budgetRow).toBeInTheDocument();
    expect(budgetRow).toHaveTextContent("R$ -300.00");
    expect(screen.getByText("40%")).toBeInTheDocument();
    expect(screen.getByText("INC")).toBeInTheDocument();
    expect(screen.getByText("N/N")).toBeInTheDocument();
    expect(screen.queryByText("02/2027")).toBeNull();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "40");
    fireEvent.click(screen.getByRole("button", { name: "Actions for [ Groceries ] && ( Market )" }));
    expect(screen.getByRole("menuitem", { name: "Show" })).toHaveAttribute("href", "/budgets/3");
    expect(screen.getByRole("menuitem", { name: "Edit" })).toHaveAttribute(
      "href",
      "/budgets/3/edit",
    );
    expect(screen.getByRole("menuitem", { name: "Duplicate" })).toHaveAttribute(
      "href",
      "/budgets/new?duplicate_from=3",
    );

    // Search + Categories + Entities + Clear button
    expect(document.getElementById("search_term")).toBeInTheDocument();
    const clearBtn = screen.getByRole("button", { name: "Clear" });
    expect(clearBtn).toBeDisabled();

    // Checkbox reveals floating bulk bar with exclusivity, installments, Allocations, and Delete
    fireEvent.click(screen.getByLabelText("Select [ Groceries ] && ( Market )"));
    expect(screen.getByRole("region", { name: "Selected" })).toHaveTextContent("1 Selected");
    expect(screen.getByRole("button", { name: "Allocations" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Make inclusive" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Make exclusive" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "All installments" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "First installment only" })).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "Make exclusive" }));
    await waitFor(() => {
      const bulkCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).includes("/api/v1/budgets/bulk") && i?.method === "POST",
      );
      expect(bulkCall).toBeTruthy();
      expect(String(bulkCall?.[1]?.body)).toContain('"action":"make_exclusive"');
    });
  });

  it("smart-disables exclusivity/installment bulk buttons by selection and shows toast on delete", async () => {
    setAccessToken("test-token");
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
            landing_page: "budgets",
            row_color_mode: "row_coloured",
            default_card_transaction_date_order: "card_installment_date",
            default_cash_transaction_date_order: "cash_installment_date",
          },
          active_context: null,
        });
      }
      if (url.endsWith("/api/v1/budgets/4") && init?.method === "DELETE") {
        return Promise.resolve(new Response(null, { status: 204 }));
      }
      if (url.includes("/api/v1/budgets")) {
        return jsonResp({
          budgets: [
            {
              id: 3,
              context_id: 1,
              description: "Inclusive Budget",
              month: 2,
              year: 2027,
              value: -50000,
              starting_value: -50000,
              remaining_value: -30000,
              balance: null,
              inclusive: true,
              first_installment_only: false,
              active: true,
              category_ids: [],
              entity_ids: [],
              categories: [],
              entities: [],
            },
            {
              id: 4,
              context_id: 1,
              description: "Exclusive Budget",
              month: 2,
              year: 2027,
              value: -20000,
              starting_value: -20000,
              remaining_value: -10000,
              balance: null,
              inclusive: false,
              first_installment_only: true,
              active: true,
              category_ids: [],
              entity_ids: [],
              categories: [],
              entities: [],
            },
          ],
          month_year_counts: [
            { year: 2027, month: 2, month_year: 202702, count: 2, total_cents: -70000 },
          ],
          available_years: [2027],
          default_month_years: [202702],
          active_month_years: [202702],
          total_filtered_cents: -70000,
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({ categories: [] });
      }
      return jsonResp({ entities: [] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <BudgetsPage />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByLabelText("Select Exclusive Budget")).toBeInTheDocument();
    });

    // Only exclusive + 1/N budget selected -> Make exclusive & First installment only disabled
    fireEvent.click(screen.getByLabelText("Select Exclusive Budget"));
    expect(screen.getByRole("button", { name: "Make inclusive" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Make exclusive" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "First installment only" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "All installments" })).toBeEnabled();

    // Mixed selection -> all four buttons enabled
    fireEvent.click(screen.getByLabelText("Select Inclusive Budget"));
    expect(screen.getByRole("button", { name: "Make inclusive" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Make exclusive" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "First installment only" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "All installments" })).toBeEnabled();

    // Delete single budget -> shows floating success toast
    fireEvent.click(screen.getByRole("button", { name: "Actions for Exclusive Budget" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click(dialog.querySelector('button[class*="destructive"]') ?? screen.getAllByRole("button", { name: "Delete" }).at(-1)!);

    await waitFor(() => {
      expect(screen.getByText("Budget deleted.")).toBeInTheDocument();
    });
  });

  it("renders C2 parity #new and #edit form with auto description, adjust modal, and active toggle", async () => {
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
            landing_page: "budgets",
            row_color_mode: "row_coloured",
            default_card_transaction_date_order: "card_installment_date",
            default_cash_transaction_date_order: "cash_installment_date",
          },
          active_context: null,
        });
      }
      if (url.endsWith("/api/v1/budgets/3")) {
        return jsonResp({
          id: 3,
          context_id: 1,
          description: "[ Groceries ] && ( Market )",
          month: 2,
          year: 2027,
          value: -50000,
          starting_value: -50000,
          remaining_value: -30000,
          balance: null,
          inclusive: true,
          first_installment_only: false,
          active: true,
          category_ids: [1],
          entity_ids: [2],
          categories: [
            {
              id: 1,
              category_name: "Groceries",
              built_in: false,
              colour: "#112233",
              resolved_text_colour: "#FFFFFF",
              parent_category_id: null,
              parent_category_name: null,
              parent_built_in: false,
            },
          ],
          entities: [
            {
              id: 2,
              entity_name: "Market",
              avatar_name: null,
              exchanges_count: 0,
              price_to_be_returned: 0,
              exchange_bound_type: null,
            },
          ],
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({
          categories: [
            {
              id: 1,
              category_name: "Groceries",
              built_in: false,
              colour: "#112233",
              resolved_text_colour: "#FFFFFF",
              parent_category_id: null,
              parent_category_name: null,
              parent_built_in: false,
            },
          ],
        });
      }
      return jsonResp({
        entities: [
          {
            id: 2,
            entity_name: "Market",
            avatar_name: null,
            exchanges_count: 0,
            price_to_be_returned: 0,
            exchange_bound_type: null,
          },
        ],
      });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <BudgetsPage view="edit" budgetId={3} />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByDisplayValue("[ Groceries ] && ( Market )")).toBeInTheDocument();
    });
    expect(screen.getByLabelText("Remaining Value")).toBeDisabled();
    expect(screen.getByRole("switch", { name: "Active" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("link", { name: "Duplicate" })).toHaveAttribute(
      "href",
      "/budgets/new?duplicate_from=3",
    );

    fireEvent.click(screen.getByTitle("Adjust value"));
    expect(screen.getByText("Adjust Budget Value")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    fireEvent.click(screen.getByRole("button", { name: /List/i }));
    expect(screen.getByText("Budget Transactions")).toBeInTheDocument();
  });
});
