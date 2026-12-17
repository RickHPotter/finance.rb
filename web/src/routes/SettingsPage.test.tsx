import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { SettingsPage } from "@/routes/SettingsPage";

describe("SettingsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders loaded profile, preferences, and contexts", async () => {
    setAccessToken("test-token");

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
              profile: {
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: null,
              active_context: {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/profile")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              profile: {
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: {
                theme: "dark",
                landing_page: "balance",
                active_context_id: 1,
                exchange_default_bound_type: "standalone",
                row_color_mode: "row_coloured",
                default_card_transaction_date_order: "card_installment_date",
                default_cash_transaction_date_order: "cash_installment_date",
                default_cash_transaction_user_bank_account_id: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            contexts: [
              {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            ],
            active_context_id: 1,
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
          <SettingsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByDisplayValue("Orochimaru")).toBeInTheDocument();
      expect(screen.getByDisplayValue("America/Sao_Paulo")).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Row color mode" })).toHaveTextContent(
        "Row coloured",
      );
      expect(screen.getByRole("combobox", { name: "Default exchange type" })).toHaveTextContent(
        "Standalone",
      );
      expect(screen.getAllByText("Personal Main").length).toBeGreaterThanOrEqual(1);
      expect(screen.getByText("a@b.com")).toBeInTheDocument();
      expect(screen.getByText("Internet Bill")).toBeInTheDocument();
      expect(screen.queryByText("Web Push Subscriptions")).not.toBeInTheDocument();
    });
  });

  it("defaults /contexts/new Clone from to active/main context and sends source_context_id", async () => {
    setAccessToken("test-token");
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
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
              active_context: {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/contexts") && init?.method === "POST") {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 2,
              name: "Scenario D",
              description: null,
              main: false,
              archived_at: null,
              scenario_key: "sc-2",
            }),
            { status: 201, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            contexts: [
              {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            ],
            active_context_id: 1,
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
          <SettingsPage section="contexts" view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("combobox", { name: "Clone from" })).toHaveTextContent(
        "Personal Main",
      );
    });

    fireEvent.change(screen.getByLabelText("New scenario name"), {
      target: { value: "Scenario D" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create context" }));

    await waitFor(() => {
      const postCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).endsWith("/api/v1/contexts") && i?.method === "POST",
      );
      expect(postCall).toBeTruthy();
      expect(String(postCall?.[1]?.body)).toContain('"source_context_id":1');
    });
  });
});
