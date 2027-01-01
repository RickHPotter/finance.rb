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
              id: 12,
              category_name: "Utilities",
              built_in: false,
              active: true,
              colour: "#1d4ed8",
              text_colour_mode: "auto",
              text_colour: null,
              resolved_text_colour: "#ffffff",
              colour_contrast_ratio: 8.1,
              parent_category_id: null,
              subtree_ids: [12],
              subcategories_count: 0,
              rollup_card_transactions_count: 0,
              rollup_card_transactions_total: 0,
              rollup_cash_transactions_count: 0,
              rollup_cash_transactions_total: 0,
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
      expect(screen.queryByText("17.4:1")).not.toBeInTheDocument();
      expect(screen.getByRole("columnheader", { name: "Category" })).toHaveClass("text-center");
      expect(screen.getByRole("link", { name: "New category" })).toBeInTheDocument();
      expect(screen.getAllByRole("link", { name: "2" })[0]).toHaveAttribute(
        "href",
        "/card-transactions?category_id=10",
      );
      expect(screen.getByRole("link", { name: "Add subcategory to Groceries" })).toHaveAttribute(
        "href",
        "/categories/new?parent_category_id=10",
      );
      // Top header must NOT have a Strict Category Merge button
      expect(screen.queryByRole("button", { name: "Strict Category Merge" })).not.toBeInTheDocument();
    });

    // Parent x ("Groceries") must appear immediately followed by its child ("Organic") before next root ("Utilities")
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("Groceries");
    expect(rows[1]).toHaveTextContent("Organic");
    expect(rows[2]).toHaveTextContent("Utilities");

    // Trigger strict merge modal from row action (preselected source 11)
    fireEvent.click(screen.getByRole("button", { name: "Merge Organic" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Strict Category Merge" })).toBeInTheDocument();
      expect(screen.getByLabelText("Source Category")).toHaveTextContent("Groceries → Organic");
    });

    fireEvent.click(screen.getByLabelText("Destination Category"));
    fireEvent.click(screen.getByRole("option", { name: "Groceries" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview Merge" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Confirm Merge" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole("button", { name: "Close" })[0]);

    // Dedicated /categories/new form renders mode badge, OutdoorInput, Parent Select, Accessible Category Colours, Active switch, and Save
    const { unmount: unmountNew } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CategoriesPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(document.getElementById("cat-name")).toBeInTheDocument();
      expect(document.getElementById("cat-parent")).toBeInTheDocument();
      expect(screen.getByText("Accessible Category Colours")).toBeInTheDocument();
      expect(screen.getByText("Light theme preview")).toBeInTheDocument();
      expect(screen.getByText("Dark theme preview")).toBeInTheDocument();
      expect(screen.getByText("Interaction states")).toBeInTheDocument();
      expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Colour palette" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Colour palette" }));
    fireEvent.click(screen.getByRole("button", { name: "Emerald" }));
    expect((screen.getByLabelText("Hex Colour") as HTMLInputElement).value).toBe("#10b981");

    unmountNew();

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <CategoriesPage view="edit" categoryId={12} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Updating")).toBeInTheDocument();
      expect(document.getElementById("cat-name")).toHaveValue("Utilities");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Delete" })).toBeInTheDocument();
    });
  });
});
