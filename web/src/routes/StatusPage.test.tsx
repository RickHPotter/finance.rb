import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { StatusPage } from "@/routes/StatusPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("StatusPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders liveness, readiness, and D3 HealthCheck diagnostics with Repair & Repair All", async () => {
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
          preference: null,
          active_context: null,
        });
      }
      if (url.endsWith("/api/v1/health/ready")) {
        return jsonResp({ status: "ready", database: "ok", storage: "ok" });
      }
      if (url.endsWith("/api/v1/health")) {
        return jsonResp({
          status: "ok",
          service: "finance-web",
          env: "test",
          version: "0.1.0",
        });
      }
      if (url.endsWith("/api/v1/contract")) {
        return jsonResp({
          supported_fiscal_models: ["nfce"],
          supported_locales: ["en", "pt-BR"],
          features: { embedded_spa: false, background_worker: true },
        });
      }
      if (url.endsWith("/api/v1/health_check/diagnostics")) {
        return jsonResp({
          checked_at: "2026-12-19T12:00:00Z",
          total_checks: 2,
          passing_checks: 1,
          total_findings: 1,
          checks: [
            {
              key: "exchange_trio",
              severity: "error",
              repairable: true,
              issues_count: 0,
              findings: [],
            },
            {
              key: "allocation_rollups",
              severity: "warning",
              repairable: true,
              issues_count: 1,
              findings: [
                {
                  record_type: "Category",
                  record_id: 161,
                  label: "Groceries",
                  detail: "stored card=(1, -681993) actual=(1, -692455)",
                  link_path: "/categories/161",
                },
              ],
            },
          ],
        });
      }
      if (url.endsWith("/api/v1/health_check/checks/allocation_rollups/repair") && init?.method === "POST") {
        return jsonResp({
          total_repaired: 1,
          outcomes: [{ check_key: "allocation_rollups", repaired_count: 1 }],
        });
      }
      return jsonResp({});
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <StatusPage />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Service: finance-web")).toBeInTheDocument();
      expect(screen.getByText("Database: ok")).toBeInTheDocument();
      expect(screen.getByText("Category & Entity Rollup Totals")).toBeInTheDocument();
    });

    expect(screen.getByText("1/2 checks passing · 1 finding(s)")).toBeInTheDocument();
    expect(screen.getByText("Groceries")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open" })).toHaveAttribute(
      "href",
      "/categories/161",
    );

    fireEvent.click(screen.getByRole("button", { name: "Repair" }));
    expect(screen.getByText("Confirm Repair")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));

    await waitFor(() => {
      expect(
        fetchSpy.mock.calls.some(
          ([u, i]) =>
            String(u).endsWith("/api/v1/health_check/checks/allocation_rollups/repair") &&
            i?.method === "POST",
        ),
      ).toBe(true);
    });
  });
});
