import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { filterBalancePoints } from "@/components/BalanceCharts";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { MonthlyAnalysisPage } from "@/routes/MonthlyAnalysisPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("MonthlyAnalysisPage & Balance Overview Charts", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("filters timeline points by preset and range windows accurately", () => {
    const pts = [
      { x: 0, balance_cents: 10000, label: "NOV 2026", raw_month_year: 202611 },
      { x: 1, balance_cents: 20000, label: "DEC 2026", raw_month_year: 202612 },
      { x: 2, balance_cents: 30000, label: "JAN 2027", raw_month_year: 202701 },
      { x: 3, balance_cents: 40000, label: "FEB 2027", raw_month_year: 202702 },
    ];
    expect(filterBalancePoints(pts, "from_now", "all", 202612).map((p) => p.raw_month_year)).toEqual([
      202612, 202701, 202702,
    ]);
    expect(filterBalancePoints(pts, "until_now", "3m", 202701).map((p) => p.raw_month_year)).toEqual([
      202611, 202612, 202701,
    ]);
  });

  it("renders Overview trend/extremes charts and switches to Monthly Analysis breakdown bars", async () => {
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
      if (url.endsWith("/api/v1/balances/overview")) {
        return jsonResp({
          current_cents: 300000,
          previous_cents: 250000,
          current_month_year: 202702,
          points: [
            { x: 0, balance_cents: 120000, label: "JAN 2027", raw_month_year: 202701 },
            { x: 1, balance_cents: 300000, label: "FEB 2027", raw_month_year: 202702 },
          ],
        });
      }
      return jsonResp({
        month: "2027-02",
        year: 2027,
        month_number: 2,
        income: {
          total: 500000,
          categories: [{ key: "categories:1", label: "Salary", amount: 500000 }],
          entities: [],
        },
        outcome: {
          total: 20000,
          categories: [{ key: "categories:2", label: "Groceries", amount: 20000 }],
          entities: [],
        },
        net: 480000,
      });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <MonthlyAnalysisPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      const trendSvg = screen.getByRole("img", { name: "Balance trend chart" });
      expect(trendSvg).toBeInTheDocument();
      expect(trendSvg).toHaveAttribute("viewBox", "0 0 1200 220");
      expect(screen.getByRole("img", { name: "Monthly balance extremes chart" })).toHaveAttribute(
        "viewBox",
        "0 0 1200 180",
      );
      expect(screen.getAllByText("Low").length).toBeGreaterThan(0);
      expect(screen.getByText("Current")).toBeInTheDocument();
      expect(screen.getAllByText("High").length).toBeGreaterThan(0);
    });

    fireEvent.click(screen.getByRole("tab", { name: "Monthly Analysis" }));

    await waitFor(() => {
      expect(screen.getAllByText("Salary").length).toBeGreaterThan(0);
      expect(screen.getAllByText("Groceries").length).toBeGreaterThan(0);
    });
  });
});
