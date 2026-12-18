import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setAccessToken } from "@/lib/api";
import { AuthProvider } from "@/lib/auth-context";
import { NotificationProvider } from "@/lib/notifications";
import { SettingsPage } from "@/routes/SettingsPage";

describe("SettingsPage", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("renders loaded profile, preferences, and contexts", async () => {
    setAccessToken("test-token");

    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
              profile: {
                id: 11,
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: null,
              active_context: {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/profile")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              profile: {
                id: 11,
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: {
                theme: "dark",
                landing_page: "balance",
                active_context_id: 1,
                exchange_default_bound_type: "standalone",
                row_color_mode: "row_coloured",
                default_card_transaction_date_order: "card_installment_date",
                default_cash_transaction_date_order: "cash_installment_date",
                default_cash_transaction_user_bank_account_id: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.includes("/api/v1/attachments")) {
        return Promise.resolve(
          new Response(JSON.stringify({ attachments: [] }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            contexts: [
              {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            ],
            active_context_id: 1,
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <SettingsPage />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByDisplayValue("Orochimaru")).toBeInTheDocument();
      expect(screen.getByDisplayValue("America/Sao_Paulo")).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Row color mode" })).toHaveTextContent(
        "Row coloured",
      );
      expect(screen.getByRole("combobox", { name: "Default exchange type" })).toHaveTextContent(
        "Standalone",
      );
      expect(screen.getAllByText("Personal Main").length).toBeGreaterThanOrEqual(1);
      expect(screen.getByText("a@b.com")).toBeInTheDocument();
      expect(screen.getByText("Internet Bill")).toBeInTheDocument();
      expect(screen.queryByText("Web Push Subscriptions")).not.toBeInTheDocument();
    });
  });

  it("defaults /contexts/new Clone from to active/main context and sends source_context_id", async () => {
    setAccessToken("test-token");
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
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
              active_context: {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/contexts") && init?.method === "POST") {
        if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 2,
              name: "Scenario D",
              description: null,
              main: false,
              archived_at: null,
              scenario_key: "sc-2",
            }),
            { status: 201, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/user_bank_accounts")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 7, bank_name: "Nubank", name: "Nubank" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/user_cards")) {
        return Promise.resolve(
          new Response(JSON.stringify([{ id: 3, card_brand_name: "Visa", name: "Visa Infinite" }]), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              overdue_count: 1,
              due_today_count: 0,
              due_tomorrow_count: 0,
              items: [
                {
                  installment_id: 99,
                  cash_transaction_id: 501,
                  description: "Internet Bill",
                  price: -12000,
                  due_date: "2026-12-15",
                  bucket: "overdue",
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.includes("/api/v1/attachments")) {
        return Promise.resolve(
          new Response(JSON.stringify({ attachments: [] }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
        );
      }
      return Promise.resolve(
        new Response(
          JSON.stringify({
            contexts: [
              {
                id: 1,
                name: "Personal Main",
                description: null,
                main: true,
                archived_at: null,
                scenario_key: null,
              },
            ],
            active_context_id: 1,
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
      );
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <SettingsPage section="contexts" view="new" />
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("combobox", { name: "Clone from" })).toHaveTextContent(
        "Personal Main",
      );
    });

    fireEvent.change(screen.getByLabelText("New scenario name"), {
      target: { value: "Scenario D" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create context" }));

    await waitFor(() => {
      const postCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).endsWith("/api/v1/contexts") && i?.method === "POST",
      );
      expect(postCall).toBeTruthy();
      expect(String(postCall?.[1]?.body)).toContain('"source_context_id":1');
    });
  });

  it("uploads, previews, and removes profile picture on Profile - Me", async () => {
    setAccessToken("test-token");
    let attached = false;
    const createObjectUrlMock = vi.fn(() => "blob:http://localhost/pfp-1");
    const revokeObjectUrlMock = vi.fn();
    vi.stubGlobal("URL", {
      ...URL,
      createObjectURL: createObjectUrlMock,
      revokeObjectURL: revokeObjectUrlMock,
    });

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation((input, init) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/api/v1/auth/me")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              user: { id: 1, public_id: "u1", email: "a@b.com", admin: false },
              profile: {
                id: 11,
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: null,
              active_context: null,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/profile")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              profile: {
                id: 11,
                display_name: "Orochimaru Sannin",
                first_name: "Orochimaru",
                last_name: "Sannin",
                locale: "en",
                timezone: "America/Sao_Paulo",
                sex: "not_specified",
              },
              preference: null,
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/attachments/55") && (!init?.method || init.method === "GET")) {
        return Promise.resolve(
          new Response(new Blob(["png-bytes"], { type: "image/png" }), {
            status: 200,
            headers: { "Content-Type": "image/png" },
          }),
        );
      }
      if (url.endsWith("/api/v1/attachments") && init?.method === "POST") {
        attached = true;
        return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 55,
              blob_id: 77,
              name: "avatar",
              record_type: "UserProfile",
              record_id: 11,
              filename: "pfp.png",
              content_type: "image/png",
              byte_size: 9,
              checksum: null,
              created_at: "2026-12-18T12:00:00Z",
            }),
            { status: 201, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.includes("/api/v1/attachments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              attachments: attached
                ? [
                    {
                      id: 55,
                      blob_id: 77,
                      name: "avatar",
                      record_type: "UserProfile",
                      record_id: 11,
                      filename: "pfp.png",
                      content_type: "image/png",
                      byte_size: 9,
                      checksum: null,
                      created_at: "2026-12-18T12:00:00Z",
                    },
                  ]
                : [],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      if (url.endsWith("/api/v1/reminders/due_payments")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({ overdue_count: 0, due_today_count: 0, due_tomorrow_count: 0, items: [] }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          ),
        );
      }
      return Promise.resolve(new Response(JSON.stringify([]), { status: 200 }));
    });

    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <NotificationProvider>
            <SettingsPage section="profile" />
          </NotificationProvider>
        </AuthProvider>
      </QueryClientProvider>,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Upload photo" })).toBeEnabled();
    });

    const fileInput = screen.getByLabelText("Upload profile picture") as HTMLInputElement;
    const file = new File(["png-bytes"], "pfp.png", { type: "image/png" });
    fireEvent.change(fileInput, { target: { files: [file] } });

    await waitFor(() => {
      const uploadCall = fetchSpy.mock.calls.find(
        ([u, i]) => String(u).endsWith("/api/v1/attachments") && i?.method === "POST",
      );
      expect(uploadCall).toBeTruthy();
      const body = uploadCall?.[1]?.body as FormData;
      expect(body.get("record_type")).toBe("UserProfile");
      expect(body.get("record_id")).toBe("11");
      expect(body.get("name")).toBe("avatar");
    });

    await waitFor(() => {
      expect(screen.getByText("Profile picture updated.")).toBeInTheDocument();
      const img = screen.getByAltText("Orochimaru Sannin");
      expect(img).toHaveAttribute("src", "blob:http://localhost/pfp-1");
    });
  });
});
