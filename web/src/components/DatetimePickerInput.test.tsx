import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { AuthProvider } from "@/lib/auth-context";

afterEach(cleanup);

function Harness({ initial = "2026-12-15T09:30", showTime = true }) {
  const [queryClient] = useState(() => new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  const [val, setVal] = useState(initial);
  return (
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <DatetimePickerInput
          id="test-dt"
          label="Date"
          value={val}
          onChange={setVal}
          showTime={showTime}
        />
        <output data-testid="dt-value">{val}</output>
      </AuthProvider>
    </QueryClientProvider>
  );
}

describe("DatetimePickerInput", () => {
  it("opens calendar modal, picks a day, switches to clock tab, and confirms time", () => {
    render(<Harness />);

    fireEvent.click(screen.getByRole("button", { name: /Open calendar|Abrir calendário/i }));
    expect(screen.getByRole("dialog", { name: "Date" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "2026-12-20" }));
    // Switches to clock tab automatically when showTime is enabled
    fireEvent.click(screen.getByRole("button", { name: "16" }));
    fireEvent.click(screen.getByRole("button", { name: "45" }));
    fireEvent.click(screen.getByRole("button", { name: /Confirm|Confirmar/i }));

    expect(screen.getByTestId("dt-value")).toHaveTextContent("2026-12-20T16:45");
  });

  it("opens clock modal directly from clock button and adjusts minute steppers", () => {
    render(<Harness initial="2026-12-15T10:15" />);

    fireEvent.click(screen.getByRole("button", { name: /Open time picker|Abrir relógio/i }));
    fireEvent.click(screen.getByRole("button", { name: /Increase minute|Aumentar minuto/i }));
    fireEvent.click(screen.getByRole("button", { name: /Confirm|Confirmar/i }));

    expect(screen.getByTestId("dt-value")).toHaveTextContent("2026-12-15T10:16");
  });

  it("marks icons and Today button untabbable and opens calendar via Space", () => {
    render(<Harness initial="2026-12-15T10:15" />);

    expect(screen.getByRole("button", { name: /Today|Hoje/i })).toHaveAttribute("tabindex", "-1");
    expect(screen.getByRole("button", { name: /Open calendar|Abrir calendário/i })).toHaveAttribute(
      "tabindex",
      "-1",
    );
    expect(screen.getByRole("button", { name: /Open time picker|Abrir relógio/i })).toHaveAttribute(
      "tabindex",
      "-1",
    );

    const dateInput = screen.getByLabelText("Date");
    fireEvent.keyDown(dateInput, { key: " " });
    expect(screen.getByRole("dialog", { name: "Date" })).toBeInTheDocument();
  });
});
