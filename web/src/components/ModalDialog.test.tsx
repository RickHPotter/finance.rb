import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PayInAdvanceModal } from "@/components/CardTransactionWidgets";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { ModalDialog } from "@/components/ModalDialog";
import { AuthProvider } from "@/lib/auth-context";

function renderWithProviders(ui: ReactNode) {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <AuthProvider>{ui}</AuthProvider>
    </QueryClientProvider>,
  );
}

function formatLocalDateTime(dt: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())}T${pad(dt.getHours())}:${pad(dt.getMinutes())}`;
}

describe("ModalDialog autofocus & PayInAdvanceModal +6h guard", () => {
  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("autofocuses the first enabled editable input inside ModalDialog", async () => {
    renderWithProviders(
      <ModalDialog open={true} title="Edit item" onClose={() => {}}>
        <input aria-label="Disabled field" disabled />
        <input aria-label="Readonly field" readOnly />
        <input aria-label="First editable" />
        <input aria-label="Second editable" />
      </ModalDialog>,
    );

    await waitFor(() => {
      expect(screen.getByLabelText("First editable")).toHaveFocus();
    });
  });

  it("autofocuses the destructive Delete button in ConfirmDeleteDialog", async () => {
    renderWithProviders(
      <ConfirmDeleteDialog
        open={true}
        targetName="Groceries"
        pending={false}
        onConfirm={() => {}}
        onClose={() => {}}
      />,
    );

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Delete" })).toHaveFocus();
    });
  });

  it("allows PayInAdvanceModal within +6h and blocks dates more than +6h in the future", () => {
    const withinSixHours = formatLocalDateTime(new Date(Date.now() + 2 * 60 * 60 * 1000));
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { rerender } = render(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <PayInAdvanceModal
            windowInfo={{
              year: 2026,
              month: 12,
              month_year: 202612,
              available: true,
              min_date: "2026-12-01",
              max_date: "2026-12-31",
              default_date: withinSixHours,
            }}
            isPt={false}
            pending={false}
            onClose={() => {}}
            onSubmit={() => {}}
          />
        </AuthProvider>
      </QueryClientProvider>,
    );

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: "Confirm advance payment" })).toBeEnabled();

    const tooFarInFuture = formatLocalDateTime(new Date(Date.now() + 12 * 60 * 60 * 1000));
    rerender(
      <QueryClientProvider client={queryClient}>
        <AuthProvider>
          <PayInAdvanceModal
            windowInfo={{
              year: 2026,
              month: 12,
              month_year: 202612,
              available: true,
              min_date: "2026-12-01",
              max_date: "2026-12-31",
              default_date: tooFarInFuture,
            }}
            isPt={false}
            pending={false}
            onClose={() => {}}
            onSubmit={() => {}}
          />
        </AuthProvider>
      </QueryClientProvider>,
    );

    expect(screen.getByRole("alert")).toHaveTextContent(
      "Advance payment date cannot be more than 6 hours in the future.",
    );
    expect(screen.getByRole("button", { name: "Confirm advance payment" })).toBeDisabled();
  });

  it("syncs default HH:MM time when submitting PayInAdvanceModal without touching date/time", async () => {
    const onSubmit = vi.fn();
    renderWithProviders(
      <PayInAdvanceModal
        windowInfo={{
          year: 2026,
          month: 12,
          month_year: 202612,
          available: true,
          min_date: "2026-12-01",
          max_date: "2026-12-31",
          default_date: "2026-12-18",
        }}
        isPt={false}
        pending={false}
        onClose={() => {}}
        onSubmit={onSubmit}
      />,
    );

    await waitFor(() => {
      const dateInput = screen.getByLabelText("Payment date") as HTMLInputElement;
      const timeInput = screen.getByLabelText("Time") as HTMLInputElement;
      expect(dateInput.value).toBe("2026-12-18");
      expect(timeInput.value).toMatch(/^\d{2}:\d{2}$/);
    });

    // Wait for DatetimePickerInput's mount effect to sync HH:MM back to parent state
    await new Promise((r) => setTimeout(r, 0));

    fireEvent.click(screen.getByRole("button", { name: "Confirm advance payment" }));
    expect(onSubmit).toHaveBeenCalledWith(
      expect.stringMatching(/^2026-12-18T\d{2}:\d{2}$/),
      10000,
    );
  });
});
