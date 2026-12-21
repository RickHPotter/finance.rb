import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { EntitiesPage } from "@/routes/EntitiesPage";

function jsonResp(payload: unknown) {
  return Promise.resolve(
    new Response(JSON.stringify(payload), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

describe("EntitiesPage (A4 DataTable, filters, count links & Entity Merge)", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("renders A4 DataTable columns, transaction drill-down links, and strict entity merge modal", async () => {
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
      if (url.includes("/merge/preview") && init?.method === "POST") {
        return jsonResp({
          source_id: 21,
          destination_id: 20,
          outcome: "eligible",
          reason_code: null,
          transfer_count: 2,
          collapse_count: 0,
          conflict_count: 0,
          rows: [],
          digest: "ent-merge-digest",
        });
      }
      return jsonResp({
        entities: [
          {
            id: 20,
            entity_name: "Supermarket",
            built_in: false,
            active: true,
            friendship_id: null,
            avatar_name: "people/0.png",
            card_transactions_count: 5,
            card_transactions_total: -32000,
            cash_transactions_count: 2,
            cash_transactions_total: -8000,
          },
          {
            id: 21,
            entity_name: "Corner Market",
            built_in: false,
            active: false,
            friendship_id: null,
            avatar_name: "people/1.png",
            card_transactions_count: 0,
            card_transactions_total: 0,
            cash_transactions_count: 0,
            cash_transactions_total: 0,
          },
        ],
      });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <EntitiesPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Entities")).toBeInTheDocument();
      expect(screen.getByText("Supermarket")).toBeInTheDocument();
      expect(screen.getByText("Corner Market")).toBeInTheDocument();
      expect(screen.getByRole("columnheader", { name: "Entity" })).toHaveClass("text-center");
      expect(screen.getByAltText("Supermarket")).toHaveAttribute("src", "/avatars/people/0.png");
      expect(screen.getByRole("link", { name: "5" })).toHaveAttribute(
        "href",
        "/card-transactions?entity_id=20",
      );
      expect(screen.getByRole("link", { name: "2" })).toHaveAttribute(
        "href",
        "/cash?entity_id=20",
      );
      expect(screen.getByRole("link", { name: "New entity" })).toBeInTheDocument();
    });

    // Pressing 'f' hotkey focuses the search input
    fireEvent.keyDown(window, { key: "f" });
    expect(document.activeElement).toBe(document.getElementById("data-index-search"));

    // Status filter works via stylized Select
    fireEvent.click(screen.getByRole("combobox", { name: "Status" }));
    fireEvent.click(screen.getByRole("option", { name: "Inactive" }));
    expect(screen.queryByText("Supermarket")).not.toBeInTheDocument();
    expect(screen.getByText("Corner Market")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("combobox", { name: "Status" }));
    fireEvent.click(screen.getByRole("option", { name: "All" }));

    // Open merge modal from row action (preselected source 21)
    fireEvent.click(screen.getByRole("button", { name: "Merge Corner Market" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Merge Entity" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByLabelText("Destination Entity"));
    fireEvent.click(screen.getByRole("option", { name: "Supermarket" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview Merge" }));

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Confirm Merge" })).toBeInTheDocument();
    });

    // Dedicated A4 #new form renders Creating badge, OutdoorInput, AvatarPicker, Active switch, Save, and Flaticon credits
    const { unmount: unmountNew } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <EntitiesPage view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Creating")).toBeInTheDocument();
      expect(document.getElementById("entity-name-input")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Choose avatar" })).toBeInTheDocument();
      expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByText("Vitaly Gorbachev - Flaticon")).toBeInTheDocument();
      expect(screen.getByText("Freepik - Flaticon")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Choose avatar" }));
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: "Avatar picker" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Animals" })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Animals" }));
    fireEvent.click(screen.getByRole("button", { name: "animals/fox.png" }));
    expect(screen.getByAltText("Selected avatar")).toHaveAttribute("src", "/avatars/animals/fox.png");

    unmountNew();

    // Dedicated A4 #edit renders Updating badge, Delete button, and prefilled name
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <EntitiesPage view="edit" entityId={20} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByText("Updating")).toBeInTheDocument();
      expect(document.getElementById("entity-name-input")).toHaveValue("Supermarket");
      expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Delete" })).toBeInTheDocument();
    });
  });

  it("renders 3-tab avatar picker on edit with Default disabled unless shared friend has pfp", async () => {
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
      if (url.includes("/api/v1/attachments")) {
        return jsonResp({ attachments: [] });
      }
      const shop = {
        id: 30,
        entity_name: "Local Shop",
        built_in: false,
        active: true,
        friendship_id: null,
        avatar_name: "people/0.png",
        custom_avatar_attachment_id: null,
        friend_avatar_attachment_id: null,
        avatar_attachment_id: null,
        card_transactions_count: 0,
        card_transactions_total: 0,
        cash_transactions_count: 0,
        cash_transactions_total: 0,
      };
      const friend = {
        id: 31,
        entity_name: "Best Friend",
        built_in: false,
        active: true,
        friendship_id: 9,
        avatar_name: "default",
        custom_avatar_attachment_id: null,
        friend_avatar_attachment_id: 777,
        avatar_attachment_id: 777,
        card_transactions_count: 0,
        card_transactions_total: 0,
        cash_transactions_count: 0,
        cash_transactions_total: 0,
      };
      if (url.endsWith("/api/v1/entities/30")) return jsonResp(shop);
      if (url.endsWith("/api/v1/entities/31")) return jsonResp(friend);
      return jsonResp({ entities: [shop, friend] });
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { unmount } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <EntitiesPage view="edit" entityId={30} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Default" })).toBeDisabled();
      expect(screen.getByRole("tab", { name: "Presets" })).toHaveAttribute("aria-selected", "true");
      expect(screen.getByRole("tab", { name: "Custom" })).toBeEnabled();
    });
    unmount();

    const queryClient2 = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient2}>
        <AuthProvider>
          <EntitiesPage view="edit" entityId={31} />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("tab", { name: "Default" })).toBeEnabled();
      expect(screen.getByRole("tab", { name: "Default" })).toHaveAttribute("aria-selected", "true");
    });
  });
});
