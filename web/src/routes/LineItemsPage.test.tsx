import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { LineItemsPage } from "@/routes/LineItemsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("LineItemsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders composite line item editor and persisted line items", async () => {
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
      if (url.includes("/api/v1/cash_transactions")) {
        return jsonResp({
          transactions: [
            {
              id: 5,
              context_id: 1,
              description: "Dinner bill",
              price: -8000,
              transaction_date: "2027-02-01",
              installments: 1,
              installment_number: 1,
              paid: true,
              category_id: 1,
              category_name: "Dining",
              entity_id: 1,
              entity_name: "Bistro",
            },
          ],
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({ categories: [] });
      }
      if (url.includes("/api/v1/entities")) {
        return jsonResp({ entities: [] });
      }
      if (url.includes("/api/v1/line_items")) {
        return jsonResp({
          line_items: [
            {
              id: 21,
              transactable_type: "CashTransaction",
              transactable_id: 5,
              description: "Friend shared appetizer",
              item_kind: "product",
              price: -2500,
              comment: null,
              friend_notification_intent: "loan",
              category_id: 1,
              category_name: "Dining",
              entity_id: 1,
              entity_name: "Bistro",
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
          <LineItemsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Composite Line Items")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New line items" })).toBeInTheDocument();
      expect(screen.getByText("Friend shared appetizer")).toBeInTheDocument();
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <LineItemsPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Save Line Items" })).toBeInTheDocument();
    });
  });
});
