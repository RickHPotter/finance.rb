import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SharedLedgerPage } from "@/routes/SharedLedgerPage";

vi.mock("@/lib/auth-context", () => ({
  useAuth: () => ({ locale: "en" }),
}));

const sampleBook = {
  entity_name: "Lala",
  entity_avatar_name: "cats/animal (1).png",
  entity_public_id: "11111111-1111-1111-1111-111111111111",
  kind: "cash",
  is_external_share: true,
  months: [{ month_year: 202612, count: 1, total_cents: 15000 }],
  selected_month_year: 202612,
  total_count: 1,
  total_cents: 15000,
  page: 1,
  per_page: 50,
  rows: [
    {
      installment_id: 1,
      transaction_id: 10,
      date: "2026-12-15 10:00:00",
      description: "Dinner split",
      comment: "Sushi",
      number: 1,
      total_installments: 1,
      price_cents: 15000,
      paid: false,
      category_names: ["EXCHANGE RETURN"],
      categories: [
        {
          id: 5,
          category_name: "EXCHANGE RETURN",
          built_in: true,
          colour: "#0ea5e9",
          resolved_text_colour: "#ffffff",
          parent_category_id: null,
          parent_category_name: null,
          parent_built_in: false,
        },
      ],
      entities: [
        {
          id: 8,
          entity_name: "Alice",
          avatar_name: "people/1.png",
          avatar_attachment_id: null,
          exchanges_count: 1,
          price_to_be_returned: 7500,
          exchange_bound_type: "standalone",
        },
      ],
      owner_label: "Main Bank",
    },
  ],
};

function renderPage(ui: React.ReactNode) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

describe("SharedLedgerPage", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders MonthYearSelector, colored article cards with categories/entities/return amount, and switches Cash/Card and Select All", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(() =>
      Promise.resolve(
        new Response(JSON.stringify(sampleBook), {
          status: 200,
          headers: { "content-type": "application/json" },
        }),
      ),
    );

    renderPage(<SharedLedgerPage source={{ mode: "alias", alias: "lalas" }} />);

    expect(await screen.findByText("Lala")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Select All" })).toBeInTheDocument();
    const article = screen.getByRole("article");
    expect(article).toHaveTextContent("Dinner split");
    expect(article).toHaveStyle({ backgroundColor: "rgb(14, 165, 233)", color: "rgb(255, 255, 255)" });
    expect(article).toHaveTextContent("LEND RETURN");
    expect(article).toHaveTextContent("Alice");
    expect(article).toHaveTextContent("R$ 75.00");
    expect(screen.getAllByText("Pending").length).toBeGreaterThanOrEqual(2);

    fireEvent.click(screen.getByRole("button", { name: "Select All" }));
    await waitFor(() => {
      const lastUrl = String(fetchMock.mock.calls.at(-1)?.[0] ?? "");
      expect(lastUrl).toContain("all_months=true");
    });

    fireEvent.click(screen.getByRole("button", { name: "Card" }));
    await waitFor(() => {
      const lastUrl = String(fetchMock.mock.calls.at(-1)?.[0] ?? "");
      expect(lastUrl).toContain("/api/v1/public/ledgers/alias/lalas");
      expect(lastUrl).toContain("kind=card");
    });
  });

  it("shows unavailable state on 404", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response("", { status: 404 }));

    renderPage(<SharedLedgerPage source={{ mode: "shared", shareToken: "bad-token" }} />);

    expect(await screen.findByText("Shared book unavailable")).toBeInTheDocument();
  });
});
