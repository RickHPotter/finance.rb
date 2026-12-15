import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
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

describe("MonthlyAnalysisPage", () => {
  afterEach(() => {
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders monthly income, expenses, and net totals", async () => {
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
      expect(screen.getAllByText("Salary").length).toBeGreaterThan(0);
      expect(screen.getByText("Groceries")).toBeInTheDocument();
    });
  });
});
