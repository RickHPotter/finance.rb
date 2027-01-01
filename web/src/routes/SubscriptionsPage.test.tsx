import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { SubscriptionsPage } from "@/routes/SubscriptionsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("SubscriptionsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders C4 parity #index with category/entity/status filters, category row colours, icon actions, and floating bulk bar", async () => {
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
            landing_page: "subscriptions",
            row_color_mode: "row_coloured",
            default_card_transaction_date_order: "card_installment_date",
            default_cash_transaction_date_order: "cash_installment_date",
          },
          active_context: null,
        });
      }
      if (url.includes("/api/v1/subscriptions/bulk") && init?.method === "POST") {
        return jsonResp({ updated_count: 1 });
      }
      if (url.includes("/api/v1/subscriptions")) {
        return jsonResp({
          subscriptions: [
            {
              id: 7,
              description: "Cloud Hosting",
              price: -4900,
              comment: null,
              status: "active",
              subscription_kind: "expense",
              main_category_id: 3,
              main_category_name: "Cloud Infra",
              main_category_colour: "#112233",
              main_category_text_colour: "#FFFFFF",
              cash_transactions_count: 1,
              card_transactions_count: 0,
              can_be_destroyed: false,
              category_ids: [3],
              entity_ids: [9],
              categories: [
                {
                  id: 3,
                  category_name: "Cloud Infra",
                  built_in: false,
                  colour: "#112233",
                  resolved_text_colour: "#FFFFFF",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
                {
                  id: 4,
                  category_name: "DevOps",
                  built_in: false,
                  colour: "#224466",
                  resolved_text_colour: "#FFFFFF",
                  parent_category_id: null,
                  parent_category_name: null,
                  parent_built_in: false,
                },
              ],
              entities: [
                {
                  id: 9,
                  entity_name: "AWS",
                  avatar_name: null,
                  exchanges_count: 0,
                  price_to_be_returned: 0,
                  exchange_bound_type: null,
                },
              ],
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
          <NotificationProvider>
            <SubscriptionsPage />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Cloud Hosting")).toBeInTheDocument();
    });

    // Category colour applied to row in row_coloured mode
    const row = screen.getByText("Cloud Hosting").closest("tr");
    expect(row).toHaveStyle({ backgroundColor: "rgb(17, 34, 51)" });

    // Categories sit on a single horizontal row (main_category deduplicated + extra categories)
    const mainCatChip = screen.getAllByText("Cloud Infra");
    expect(mainCatChip).toHaveLength(1);
    const categoriesWrapper = mainCatChip[0].parentElement;
    expect(categoriesWrapper).toHaveClass("flex-nowrap");
    expect(categoriesWrapper).not.toHaveClass("flex-col");
    expect(screen.getByText("DevOps")).toBeInTheDocument();

    // Refined status & kind pills
    const activePill = screen.getByText("Active").parentElement;
    expect(activePill).toHaveClass("rounded-full", "bg-emerald-100/95");
    const expensePill = screen.getByText("Expense").parentElement;
    expect(expensePill).toHaveClass("rounded-full", "bg-rose-50/95");

    // Description links to #edit; compact icon actions include Show (Edit removed as redundant); Delete hidden when can_be_destroyed == false
    expect(screen.getByRole("link", { name: "Cloud Hosting" })).toHaveAttribute(
      "href",
      "/subscriptions/7/edit",
    );
    expect(screen.getByRole("link", { name: "Show Cloud Hosting" })).toHaveAttribute(
      "href",
      "/subscriptions/7",
    );
    expect(screen.queryByRole("link", { name: "Edit Cloud Hosting" })).toBeNull();
    expect(screen.getByRole("button", { name: "Pause Cloud Hosting" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Finish Cloud Hosting" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete Cloud Hosting" })).toBeNull();

    // Filters: search_term, Categories, Entities, Status, Clear
    expect(document.getElementById("search_term")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Status" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Clear" })).toBeDisabled();

    // Check row -> floating BulkActionBar appears with Pause/Resume/Finish
    fireEvent.click(screen.getByLabelText("Select Cloud Hosting"));
    expect(screen.getByRole("region", { name: "Selected" })).toHaveTextContent("1 Selected");
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));

    await waitFor(() => {
      const bulkCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).includes("/api/v1/subscriptions/bulk") && i?.method === "POST",
      );
      expect(bulkCall).toBeTruthy();
      expect(String(bulkCall?.[1]?.body)).toContain('"value":"pause"');
    });

    // Only the floating notification toast renders "Updated 1 subscription(s)." (no duplicate inline banner)
    await waitFor(() => {
      expect(screen.getAllByText("Updated 1 subscription(s).")).toHaveLength(1);
    });
  });

  it("renders C4 parity #edit form with OutdoorInput, AutoGrowTextarea, Status, and TRANSACTIONS section", async () => {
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
            landing_page: "subscriptions",
            row_color_mode: "row_coloured",
            default_card_transaction_date_order: "card_installment_date",
            default_cash_transaction_date_order: "cash_installment_date",
          },
          active_context: null,
        });
      }
      if (url.endsWith("/api/v1/subscriptions/7")) {
        return jsonResp({
          subscription: {
            id: 7,
            description: "Cloud Hosting",
            price: -4900,
            comment: "Monthly infra",
            status: "active",
            subscription_kind: "expense",
            main_category_id: 3,
            main_category_name: "SUBSCRIPTION",
            main_category_colour: "#112233",
            main_category_text_colour: "#FFFFFF",
            cash_transactions_count: 1,
            card_transactions_count: 0,
            can_be_destroyed: false,
            category_ids: [3],
            entity_ids: [9],
            categories: [],
            entities: [],
          },
          attached_transactions: [
            {
              transactable_type: "CashTransaction",
              transactable_id: 91,
              description: "Cloud Hosting",
              date: "2027-02-01",
              reference_month_year: "2027-02",
              price: -4900,
              paid: true,
            },
            {
              transactable_type: "CardTransaction",
              transactable_id: 92,
              description: "Cloud Card Paid",
              date: "2027-03-01",
              reference_month_year: "2027-03",
              price: -4900,
              paid: true,
            },
          ],
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({
          categories: [
            {
              id: 3,
              category_name: "SUBSCRIPTION",
              built_in: true,
              colour: "#112233",
              resolved_text_colour: "#FFFFFF",
              parent_category_id: null,
              parent_category_name: null,
              parent_built_in: false,
            },
          ],
        });
      }
      if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
      if (url.includes("/api/v1/user_cards")) return jsonResp([]);
      return jsonResp({ entities: [] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <SubscriptionsPage view="edit" subscriptionId={7} />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByDisplayValue("Cloud Hosting")).toBeInTheDocument();
    });
    expect(screen.getByDisplayValue("Monthly infra")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "TRANSACTIONS" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cloud Hosting" })).toHaveAttribute(
      "href",
      "/cash/91/edit",
    );
    expect(screen.getByText("2027-02")).toBeInTheDocument();
    expect(screen.getByText("2027-03")).toBeInTheDocument();

    // Newest ref_month_year (2027-03) appears before 2027-02
    const links = screen
      .getAllByRole("link")
      .filter((el) => el.getAttribute("href")?.includes("/edit"));
    expect(links.map((l) => l.textContent)).toEqual(["Cloud Card Paid", "Cloud Hosting"]);

    // Paid CardTransaction cannot be edited or deleted
    expect(screen.getByRole("button", { name: "Edit Cloud Card Paid" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Delete Cloud Card Paid" })).toBeDisabled();

    // Paid CashTransaction opens paid confirmation modal before editing
    fireEvent.click(screen.getByRole("button", { name: "Edit Cloud Hosting" }));
    expect(screen.getByText("Confirm editing paid transaction")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: "Next" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "New" })).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "New" }));
    expect(screen.getByText("New Subscription Transaction")).toBeInTheDocument();
  });

  it("enables New on #new and stages multiple monthly occurrences with reference_month_year", async () => {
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
      if (url.includes("/api/v1/categories")) return jsonResp({ categories: [] });
      if (url.includes("/api/v1/entities")) return jsonResp({ entities: [] });
      if (url.includes("/api/v1/user_bank_accounts")) return jsonResp([]);
      if (url.includes("/api/v1/user_cards")) return jsonResp([]);
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <SubscriptionsPage view="new" />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    const newBtn = screen.getByRole("button", { name: "New" });
    expect(newBtn).toBeEnabled();
    fireEvent.click(newBtn);

    fireEvent.change(screen.getByLabelText("Start Reference Month/Year"), {
      target: { value: "2027-01" },
    });
    fireEvent.change(screen.getByLabelText("End Reference Month/Year"), {
      target: { value: "2027-03" },
    });
    expect(screen.getByText("3 occurrence(s) will be added.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(screen.getByText("2027-01")).toBeInTheDocument();
    expect(screen.getByText("2027-02")).toBeInTheDocument();
    expect(screen.getByText("2027-03")).toBeInTheDocument();
  });
});
