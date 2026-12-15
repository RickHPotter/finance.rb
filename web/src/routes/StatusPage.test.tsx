import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { StatusPage } from "@/routes/StatusPage";

describe("StatusPage", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders liveness and readiness from the Rust API", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/health/ready")) {
        return Promise.resolve(
          new Response(JSON.stringify({ status: "ready", database: "ok" }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            status: "ok",
            service: "finance-web",
            env: "test",
            version: "0.1.0",
          }),
          {
            status: 200,
            headers: { "Content-Type": "application/json" },
          },
        ),
      );
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <StatusPage />
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Service: finance-web")).toBeInTheDocument();
      expect(screen.getByText("Database: ok")).toBeInTheDocument();
    });
  });
});
