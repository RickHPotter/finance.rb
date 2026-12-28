import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CardsAccountsPage } from "@/routes/CardsAccountsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("CardsAccountsPage (A1 Accounts & A2 Cards DataTable parity)", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders A1/A2 DataTables with filters, hover tooltips, count links, and moves Billing References strictly into #edit", async () => {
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
      if (url.endsWith("/api/v1/banks")) {
        return jsonResp([{ id: 1, bank_name: "Nubank", bank_code: 260 }]);
      }
      if (url.endsWith("/api/v1/cards")) {
        return jsonResp([{ id: 1, card_name: "Nu Gold", bank_id: 1 }]);
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return jsonResp([
          {
            id: 2,
            bank_id: 1,
            bank_name: "Nubank",
            name: "Main Checking",
            agency_number: 1,
            account_number: 9876,
            active: true,
            balance: 100000,
            cash_transactions_count: 3,
            cash_transactions_total: 4000,
            income_total: 10000,
            outcome_total: -6000,
          },
        ]);
      }
      if (url.endsWith("/api/v1/user_cards/5")) {
        return jsonResp({
          id: 5,
          card_id: 1,
          card_brand_name: "Nu Gold",
          name: "Nu Platinum",
          card_kind: "credit",
          due_date_day: 10,
          days_until_due_date: 7,
          min_spend: 0,
          credit_limit: 500000,
          user_bank_account_id: null,
          active: true,
          card_transactions_count: 4,
          card_transactions_total: -12000,
          current_closing_date: "2027-02-03",
          current_due_date: "2027-02-10",
        });
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return jsonResp([
          {
            id: 5,
            card_id: 1,
            card_brand_name: "Nu Gold",
            name: "Nu Platinum",
            card_kind: "credit",
            due_date_day: 10,
            days_until_due_date: 7,
            min_spend: 0,
            credit_limit: 500000,
            user_bank_account_id: null,
            active: true,
            card_transactions_count: 4,
            card_transactions_total: -12000,
            current_closing_date: "2027-02-03",
            current_due_date: "2027-02-10",
          },
        ]);
      }
      return jsonResp([
        {
          id: 10,
          user_card_id: 5,
          context_id: 1,
          month: 3,
          year: 2027,
          reference_closing_date: "2027-03-03",
          reference_date: "2027-03-10",
          has_unpaid_invoice: true,
        },
        {
          id: 9,
          user_card_id: 5,
          context_id: 1,
          month: 2,
          year: 2027,
          reference_closing_date: "2027-02-03",
          reference_date: "2027-02-10",
          has_unpaid_invoice: true,
        },
        {
          id: 2,
          user_card_id: 5,
          context_id: 1,
          month: 5,
          year: 2023,
          reference_closing_date: "2023-05-03",
          reference_date: "2023-05-10",
          has_unpaid_invoice: false,
        },
      ]);
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { unmount } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Nubank - Main Checking")).toBeInTheDocument();
      expect(screen.getByText("Nu Gold - Nu Platinum")).toBeInTheDocument();
      expect(screen.getByText("credit")).toBeInTheDocument();
      expect(screen.getByText("03 Feb")).toBeInTheDocument();
      expect(screen.getByText("10 Feb")).toBeInTheDocument();
      expect(screen.getByRole("columnheader", { name: "Bank" })).toHaveClass("text-center");
      expect(screen.getByRole("columnheader", { name: "Card" })).toHaveClass("text-center");
      expect(screen.getByRole("link", { name: "3" })).toHaveAttribute(
        "href",
        "/cash?user_bank_account_id=2",
      );
      expect(screen.getByRole("link", { name: "4" })).toHaveAttribute(
        "href",
        "/card-transactions?user_card_id=5&all_months=1",
      );
      expect(screen.getByRole("link", { name: "New bank account" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New card" })).toBeInTheDocument();
      expect(
        screen.getByRole("link", { name: "Edit references for Nu Gold - Nu Platinum" }),
      ).toHaveAttribute("href", "/cards/5/references");
      // A2 iv: Billing References & Merge MUST NOT appear on #index
      expect(screen.queryByText("Billing References & Merge")).not.toBeInTheDocument();
      expect(screen.queryByText("02/2027")).not.toBeInTheDocument();
    });

    // Type filter works on A2 via stylized Select
    fireEvent.click(screen.getByRole("combobox", { name: "Card kind" }));
    fireEvent.click(screen.getByRole("option", { name: "debit" }));
    expect(screen.queryByText("Nu Gold - Nu Platinum")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("combobox", { name: "Card kind" }));
    fireEvent.click(screen.getByRole("option", { name: "All kinds" }));
    expect(screen.getByText("Nu Gold - Nu Platinum")).toBeInTheDocument();

    unmount();

    // A2 #edit displays OutdoorInput, 4-col credit fields, Active switch, Save, Edit References link, Delete
    const { unmount: unmountEdit } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage section="cards" view="edit" resourceId={5} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Updating")).toBeInTheDocument();
      expect(document.getElementById("card-name")).toHaveValue("Nu Platinum");
      expect(document.getElementById("card-catalog")).toBeInTheDocument();
      expect(document.getElementById("card-kind")).toBeInTheDocument();
      expect(document.getElementById("card-closing-date")).toBeInTheDocument();
      expect(document.getElementById("card-due-date")).toBeInTheDocument();
      expect(document.getElementById("card-min-spend")).toBeInTheDocument();
      expect(document.getElementById("card-credit-limit")).toBeInTheDocument();
      expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Edit References" })).toHaveAttribute(
        "href",
        "/cards/5/references",
      );
      expect(screen.getByRole("button", { name: "Delete" })).toBeInTheDocument();
      expect(screen.queryByText("Billing References & Merge")).not.toBeInTheDocument();
    });

    unmountEdit();

    // Dedicated A2 Edit References screen
    const { unmount: unmountRefs } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage section="cards" view="references" resourceId={5} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Billing References & Merge")).toBeInTheDocument();
      expect(document.getElementById("ref-src")).toHaveValue("2027-02");
      expect(document.getElementById("ref-dst")).toHaveValue("2027-03");
      expect(screen.getByText("02/2027")).toBeInTheDocument();
      expect(screen.getByText("03/2027")).toBeInTheDocument();
      expect(screen.queryByText("05/2023")).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Edit reference 02/2027" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Edit reference 02/2027" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Edit reference" })).toBeInTheDocument();
      expect(document.getElementById("edit-ref-closing")).toHaveValue("2027-02-03");
      expect(document.getElementById("edit-ref-due")).toHaveValue("2027-02-10");
    });

    unmountRefs();
  });

  it("renders A1 #new and #edit with mode badge, outdoor input, active switch, and Save/Delete actions", async () => {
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
      if (url.endsWith("/api/v1/banks")) {
        return jsonResp([{ id: 1, bank_name: "Nubank", bank_code: 260 }]);
      }
      if (url.endsWith("/api/v1/user_bank_accounts/2")) {
        return jsonResp({
          id: 2,
          bank_id: 1,
          bank_name: "Nubank",
          name: "Main Checking",
          agency_number: 1,
          account_number: 9876,
          active: true,
          balance: 100000,
          cash_transactions_count: 3,
          cash_transactions_total: 4000,
          income_total: 10000,
          outcome_total: -6000,
        });
      }
      return jsonResp([]);
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    const { unmount } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage section="accounts" view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(document.getElementById("acc-name")).toBeInTheDocument();
      expect(document.getElementById("acc-bank")).toBeInTheDocument();
      expect(document.getElementById("acc-agency")).toBeInTheDocument();
      expect(document.getElementById("acc-number")).toBeInTheDocument();
      expect(document.getElementById("acc-initial-balance")).not.toBeInTheDocument();
      expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
    });

    unmount();

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CardsAccountsPage section="accounts" view="edit" resourceId={2} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Updating")).toBeInTheDocument();
      expect(document.getElementById("acc-name")).toHaveValue("Main Checking");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Delete" })).toBeInTheDocument();
    });
  });
});
