import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { AuditsPage } from "@/routes/AuditsPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("AuditsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders audit operations, inspects field diffs, and previews rollback", async () => {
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
          preference: null,
          active_context: null,
        });
      }
      if (url.includes("/rollback/preview") && init?.method === "POST") {
        return jsonResp({
          operation_id: "11111111-1111-1111-1111-111111111111",
          preview_digest: "digest-123",
          state: "previewable",
          global_issues: [],
          rows: [
            {
              key: "CashTransaction#55",
              action: "delete",
              conflicts: [],
              prohibitions: [],
            },
          ],
        });
      }
      if (url.endsWith("/api/v1/audit_operations/11111111-1111-1111-1111-111111111111")) {
        return jsonResp({
          operation: {
            id: "11111111-1111-1111-1111-111111111111",
            actor_id: 1,
            context_id: 1,
            request_id: null,
            source: "api",
            result: "committed",
            parent_operation_id: null,
            rollback_of_operation_id: null,
            selected_version_id: null,
            metadata: { action: "update_cash_transaction" },
            created_at: "2026-12-15T10:00:00",
          },
          versions: [
            {
              id: 9,
              item_type: "CashTransaction",
              item_subtype: null,
              item_id: 55,
              event: "update",
              whodunnit: "1",
              object: { id: 55, price: -1200 },
              object_changes: { price: [-1000, -1200] },
              operation_id: "11111111-1111-1111-1111-111111111111",
              owner_id: 1,
              context_id: 1,
              mutation_source: "api",
              metadata: {},
              created_at: "2026-12-15T10:00:00",
            },
          ],
        });
      }
      return jsonResp({
        operations: [
          {
            id: "11111111-1111-1111-1111-111111111111",
            actor_id: 1,
            context_id: 1,
            request_id: null,
            source: "api",
            result: "committed",
            parent_operation_id: null,
            rollback_of_operation_id: null,
            selected_version_id: null,
            metadata: { action: "update_cash_transaction" },
            created_at: "2026-12-15T10:00:00",
          },
        ],
      });
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <AuditsPage />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Audit & Rollback Explorer")).toBeInTheDocument();
      expect(screen.getByText("update cash transaction")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Preview Rollback" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Back to Audit Operations" })).toBeInTheDocument();
      expect(screen.queryByText("Audit & Rollback Explorer")).toBeNull();
      expect(screen.getByText("CashTransaction#55")).toBeInTheDocument();
      expect(screen.getByText("-1000")).toBeInTheDocument();
      expect(screen.getByText("-1200")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Preview Rollback" }));
    await waitFor(() => {
      expect(screen.getByText("Rollback Preview")).toBeInTheDocument();
      expect(screen.getByText("previewable")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Back to Audit Operations" }));
    await waitFor(() => {
      expect(screen.getByText("Audit & Rollback Explorer")).toBeInTheDocument();
    });
  });
});
