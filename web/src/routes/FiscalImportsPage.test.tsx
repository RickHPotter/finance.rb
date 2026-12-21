import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { FiscalImportsPage } from "@/routes/FiscalImportsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("FiscalImportsPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders fiscal import form and saved drafts with retry OCR", async () => {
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
      if (url.includes("/api/v1/fiscal_drafts")) {
        return jsonResp({
          drafts: [
            {
              id: 41,
              status: "ready",
              ocr_error: null,
              payload: { issuer: "SUPERMERCADO EXEMPLO", total_cents: 8529 },
              created_at: "2026-12-15T12:00:00Z",
              updated_at: "2026-12-15T12:00:00Z",
            },
            {
              id: 42,
              status: "failed",
              ocr_error: "temporary timeout",
              payload: {},
              created_at: "2026-12-15T12:01:00Z",
              updated_at: "2026-12-15T12:01:00Z",
            },
          ],
        });
      }
      if (url.includes("/api/v1/categories")) {
        return jsonResp({
          categories: [
            {
              id: 3,
              category_name: "Groceries",
              built_in: false,
              active: true,
              colour: "#0f172a",
              text_colour_mode: "auto",
              text_colour: null,
              resolved_text_colour: "#ffffff",
              colour_contrast_ratio: 17.4,
              parent_category_id: null,
              subtree_ids: [3],
              subcategories_count: 0,
              rollup_card_transactions_count: 0,
              rollup_card_transactions_total: 0,
              rollup_cash_transactions_count: 0,
              rollup_cash_transactions_total: 0,
            },
          ],
        });
      }
      if (url.includes("/api/v1/cash_transactions")) {
        return jsonResp({
          transactions: [
            {
              id: 7,
              context_id: 1,
              description: "Market Run",
              price: -8529,
              transaction_date: "2026-12-15",
              installments: 1,
              installment_number: 1,
              paid: true,
              category_id: 3,
              category_name: "Groceries",
              entity_id: null,
              entity_name: null,
            },
          ],
        });
      }
      if (url.includes("/api/v1/attachments")) {
        return jsonResp({
          attachments: [
            {
              id: 99,
              blob_id: 55,
              name: "receipts",
              record_type: "CashTransaction",
              record_id: 7,
              filename: "cupom.xml",
              content_type: "application/xml",
              byte_size: 769,
              checksum: "abc==",
              created_at: "2026-12-15T12:05:00Z",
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
          <FiscalImportsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Fiscal Imports & OCR Receipts")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "New fiscal import" })).toBeInTheDocument();
      expect(screen.getByText("SUPERMERCADO EXEMPLO")).toBeInTheDocument();
      expect(screen.getByText("Retry OCR")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Open in Cash" })).toHaveAttribute(
        "href",
        "/cash/new?fiscal_receipt_draft_id=41",
      );
      expect(screen.getByRole("link", { name: "Open in Card" })).toHaveAttribute(
        "href",
        "/card-transactions/new?fiscal_receipt_draft_id=41",
      );
      expect(screen.queryByText("Receipt Attachments")).not.toBeInTheDocument();
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <FiscalImportsPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByLabelText("Upload NF-e XML, PDF, or Receipt Image")).toBeInTheDocument();
    });
  });
});
