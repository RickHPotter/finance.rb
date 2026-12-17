import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NotificationProvider, useNotifications } from "@/lib/notifications";

function TriggerButtons() {
  const { notifyError, notifySuccess } = useNotifications();
  return (
    <div>
      <button type="button" onClick={() => notifyError("Generic save failure")}>
        Trigger Error
      </button>
      <button type="button" onClick={() => notifyError("Validation: amount cannot be zero")}>
        Trigger Detail
      </button>
      <button type="button" onClick={() => notifySuccess("Queued async OCR")}>
        Trigger Success
      </button>
      <button
        type="button"
        onClick={() =>
          notifyError("Transactions with paid history cannot be deleted.", {
            title: "Attention!",
            suggestedFix: {
              label: "Suggested fix",
              text: "Do not delete settled history.",
            },
          })
        }
      >
        Trigger Fix
      </button>
    </div>
  );
}

describe("NotificationProvider", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("stacks multiple failure and status notifications and dismisses independently", () => {
    render(
      <NotificationProvider>
        <TriggerButtons />
      </NotificationProvider>,
    );

    fireEvent.click(screen.getByText("Trigger Error"));
    fireEvent.click(screen.getByText("Trigger Detail"));
    fireEvent.click(screen.getByText("Trigger Success"));

    const stack = screen.getByTestId("notification-stack");
    expect(stack).toBeInTheDocument();
    expect(screen.getByText("Generic save failure")).toBeInTheDocument();
    expect(screen.getByText("Validation: amount cannot be zero")).toBeInTheDocument();
    expect(screen.getByText("Queued async OCR")).toBeInTheDocument();

    const dismissButtons = screen.getAllByRole("button", { name: "Dismiss notification" });
    expect(dismissButtons).toHaveLength(3);
    fireEvent.click(dismissButtons[0]);
    expect(screen.queryByText("Generic save failure")).not.toBeInTheDocument();
    expect(screen.getByText("Validation: amount cannot be zero")).toBeInTheDocument();
  });

  it("auto-dismisses floating notifications after 3 seconds", () => {
    vi.useFakeTimers();
    render(
      <NotificationProvider>
        <TriggerButtons />
      </NotificationProvider>,
    );

    fireEvent.click(screen.getByText("Trigger Success"));
    expect(screen.getByText("Queued async OCR")).toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(3000);
    });
    expect(screen.queryByText("Queued async OCR")).not.toBeInTheDocument();
  });

  it("renders title and suggested fix callout when provided", () => {
    render(
      <NotificationProvider>
        <TriggerButtons />
      </NotificationProvider>,
    );

    fireEvent.click(screen.getByText("Trigger Fix"));
    expect(screen.getByText("Attention!")).toBeInTheDocument();
    expect(
      screen.getByText("Transactions with paid history cannot be deleted."),
    ).toBeInTheDocument();
    expect(screen.getByText("Suggested fix")).toBeInTheDocument();
    expect(screen.getByText("Do not delete settled history.")).toBeInTheDocument();
  });
});
