import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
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
    </div>
  );
}

describe("NotificationProvider", () => {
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
});
