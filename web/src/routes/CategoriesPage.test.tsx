import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { CategoriesPage } from "@/routes/CategoriesPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("CategoriesPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders category hierarchy, WCAG colour picker swatches, contrast ratio, and modal merge preview", async () => {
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
      if (url.includes("/merge/preview")) {
        return jsonResp({
          source_id: 11,
          destination_id: 10,
          outcome: "eligible",
          digest: "dig-1",
          transfer_count: 1,
          collapse_count: 0,
          conflict_count: 0,
          reason_code: null,
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({
          categories: [
            {
              id: 10,
              category_name: "Groceries",
              built_in: false,
              active: true,
              colour: "#0f172a",
              text_colour_mode: "auto",
              text_colour: null,
              resolved_text_colour: "#ffffff",
              colour_contrast_ratio: 17.4,
              parent_category_id: null,
              subtree_ids: [10, 11],
              subcategories_count: 1,
              rollup_card_transactions_count: 2,
              rollup_card_transactions_total: -12000,
              rollup_cash_transactions_count: 1,
              rollup_cash_transactions_total: -4500,
            },
            {
              id: 11,
              category_name: "Organic",
              built_in: false,
              active: true,
              colour: "#1e293b",
              text_colour_mode: "auto",
              text_colour: null,
              resolved_text_colour: "#ffffff",
              colour_contrast_ratio: 14.2,
              parent_category_id: 10,
              subtree_ids: [11],
              subcategories_count: 0,
              rollup_card_transactions_count: 2,
              rollup_card_transactions_total: -12000,
              rollup_cash_transactions_count: 1,
              rollup_cash_transactions_total: -4500,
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
          <CategoriesPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Categories & Hierarchy")).toBeInTheDocument();
      expect(screen.getByText("Child #10")).toBeInTheDocument();
      expect(screen.getByText("17.4:1")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New category" })).toBeInTheDocument();
      expect(screen.getAllByRole("link", { name: "2" })[0]).toHaveAttribute(
        "href",
        "/card-transactions?category_id=10",
      );
      expect(screen.getByRole("link", { name: "Add subcategory to Groceries" })).toHaveAttribute(
        "href",
        "/categories/new?parent_category_id=10",
      );
      expect(screen.getByRole("button", { name: "Strict Category Merge" })).toBeInTheDocument();
    });

    // Trigger strict merge modal from row action (preselected source 11)
    fireEvent.click(screen.getByRole("button", { name: "Merge Organic" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Strict Category Merge" })).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText("Destination Category"), { target: { value: "10" } });
    fireEvent.click(screen.getByRole("button", { name: "Preview Merge" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Confirm Merge" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole("button", { name: "Close" })[0]);

    // Dedicated /categories/new form renders WCAG ColourPickerField
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CategoriesPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Colour palette" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Colour palette" }));
    fireEvent.click(screen.getByRole("button", { name: "Emerald" }));
    expect((screen.getByLabelText("Hex Colour") as HTMLInputElement).value).toBe("#10b981");
  });
});
