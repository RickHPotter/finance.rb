import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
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

  it("renders subscriptions list, opens detail drawer, and reveals bulk pause when selected", async () => {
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
      if (url.endsWith("/api/v1/subscriptions/7")) {
        return jsonResp({
          subscription: {
            id: 7,
            description: "Cloud Hosting",
            price: -4900,
            comment: null,
            status: "active",
            subscription_kind: "expense",
            main_category_id: 3,
            main_category_name: "Cloud Infra",
            cash_transactions_count: 1,
            card_transactions_count: 0,
            category_ids: [3],
            entity_ids: [9],
          },
          attached_transactions: [
            {
              transactable_type: "CashTransaction",
              transactable_id: 41,
              description: "VPS January",
              date: "2027-01-10",
              price: -4900,
              paid: true,
            },
          ],
        });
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
              cash_transactions_count: 1,
              card_transactions_count: 0,
              category_ids: [3],
              entity_ids: [9],
            },
          ],
        });
      }
      return jsonResp({});
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <SubscriptionsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Subscriptions")).toBeInTheDocument();
      expect(screen.getByText("Cloud Hosting")).toBeInTheDocument();
      expect(screen.getByText("Cloud Infra")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("checkbox"));
    expect(screen.getByText("Bulk Pause (1)")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Details" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Cloud Hosting" })).toBeInTheDocument();
      expect(screen.getByText("VPS January")).toBeInTheDocument();
    });
  });
});
