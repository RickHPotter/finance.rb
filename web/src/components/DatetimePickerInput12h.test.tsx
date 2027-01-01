import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";

vi.mock("@/lib/auth-context", () => ({
  useAuth: () => ({
    locale: "en",
    me: { preference: { time_format: "12h", region: "us" } },
  }),
}));

afterEach(cleanup);

function Harness({ initial = "2026-12-15T14:30" }) {
  const [val, setVal] = useState(initial);
  return (
    <>
      <DatetimePickerInput id="dt12" label="Date" value={val} onChange={setVal} showTime />
      <output data-testid="dt-value">{val}</output>
    </>
  );
}

describe("DatetimePickerInput (12h mode)", () => {
  it("displays 12h time with AM/PM toggle while emitting 24h ISO value", () => {
    render(<Harness initial="2026-12-15T14:30" />);

    const timeInput = screen.getByLabelText("Time") as HTMLInputElement;
    expect(timeInput.value).toBe("02:30");

    const toggle = screen.getByRole("button", { name: "Toggle AM/PM" });
    expect(toggle).toHaveTextContent("PM");

    fireEvent.click(toggle);
    expect(screen.getByTestId("dt-value")).toHaveTextContent("2026-12-15T02:30");
    expect(toggle).toHaveTextContent("AM");

    fireEvent.change(timeInput, { target: { value: "11:45" } });
    fireEvent.click(toggle);
    expect(screen.getByTestId("dt-value")).toHaveTextContent("2026-12-15T23:45");
  });
});
