import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "@/App";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { LoginPage } from "@/routes/LoginPage";

describe("AppShell, Theme & Rails Auth Layout", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    document.documentElement.classList.remove("dark");
    vi.restoreAllMocks();
  });

  it("toggles dark mode class and persists finance.theme in localStorage", async () => {
    window.localStorage.setItem("finance.access_token", "tok-1");
    vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "user@example.com", admin: false },
              profile: {
                display_name: "Alice",
                first_name: "Alice",
                last_name: null,
                locale: "en",
                timezone: "UTC",
                sex: "unspecified",
              },
              preference: {
                theme: "light",
                landing_page: "cash_transactions",
                active_context_id: 10,
                exchange_default_bound_type: "loan",
                row_color_mode: "default",
                default_card_transaction_date_order: "desc",
                default_cash_transaction_date_order: "desc",
                default_cash_transaction_user_bank_account_id: null,
              },
              active_context: {
                id: 10,
                name: "Household",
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
      if (url.endsWith("/api/v1/profile") && init?.method === "PATCH") {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              profile: {
                display_name: "Alice",
                first_name: "Alice",
                last_name: null,
                locale: "en",
                timezone: "UTC",
                sex: "unspecified",
              },
              preference: {
                theme: "dark",
                landing_page: "cash_transactions",
                active_context_id: 10,
                exchange_default_bound_type: "loan",
                row_color_mode: "default",
                default_card_transaction_date_order: "desc",
                default_cash_transaction_date_order: "desc",
                default_cash_transaction_user_bank_account_id: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(JSON.stringify({ status: "ok", database: "ok" }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      );
    });

    render(<App />);

    await waitFor(() => {
      expect(screen.getAllByText("Household").length).toBeGreaterThan(0);
    });
    expect(document.documentElement.classList.contains("dark")).toBe(false);

    const desktopToggle = document.getElementById("theme_toggle")!;
    fireEvent.click(desktopToggle);

    await waitFor(() => {
      expect(document.documentElement.classList.contains("dark")).toBe(true);
      expect(window.localStorage.getItem("finance.theme")).toBe("dark");
    });
  });

  it("renders Sept Mizu branding and allows pre-login PT-BR locale switching", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <LoginPage />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    expect(screen.getByAltText("Sept Mizu")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "PT-BR" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Entrar" })).toBeInTheDocument();
    });
  });

  it("handles global keyboard shortcuts f, p, and n outside inputs", async () => {
    window.localStorage.setItem("finance.access_token", "tok-1");
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "user@example.com", admin: false },
              profile: {
                display_name: "Alice",
                first_name: "Alice",
                last_name: null,
                locale: "en",
                timezone: "UTC",
                sex: "unspecified",
              },
              preference: null,
              active_context: null,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
        new Response(JSON.stringify({ rows: [], month_year_counts: [], available_years: [], pay_in_advance_windows: [], total_filtered_cents: 0, transactions: [], categories: [], entities: [], subscriptions: [] }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      );
    });
    window.history.pushState({}, "", "/card-transactions");
    const scrollSpy = vi.fn();
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: scrollSpy,
    });
    const winScrollSpy = vi.spyOn(window, "scrollTo").mockImplementation(() => {});

    render(<App />);

    await waitFor(() => {
      expect(document.getElementById("tabs")).toBeInTheDocument();
      expect(document.getElementById("search_term")).toBeInTheDocument();
    });

    fireEvent.keyUp(document, { key: "p" });
    expect(scrollSpy).toHaveBeenCalled();

    fireEvent.keyUp(document, { key: "n" });
    expect(winScrollSpy).toHaveBeenCalled();

    fireEvent.keyUp(document, { key: "f" });
    expect(document.activeElement).toBe(document.getElementById("search_term"));
  });
});
