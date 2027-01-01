import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  CalculatorWidget,
  evaluateArithmetic,
  SelectionSumBar,
} from "@/components/CalculatorWidget";
import { CurrencyInput } from "@/components/CurrencyInput";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { AuthProvider } from "@/lib/auth-context";
import { formatAbsoluteCentsInput, parseCurrencyToCents } from "@/lib/money";

function wrap(node: React.ReactNode) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return (
    <QueryClientProvider client={qc}>
      <AuthProvider>{node}</AuthProvider>
    </QueryClientProvider>
  );
}

describe("OROCHIMARU-10 Slice 1 financial inputs & chrome", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("parses Brazilian and US decimals to exact integer cents and toggles sign", () => {
    expect(parseCurrencyToCents("123,45")).toBe(12345);
    expect(parseCurrencyToCents("-1.234,56")).toBe(-123456);
    expect(parseCurrencyToCents("49.90")).toBe(4990);
    expect(formatAbsoluteCentsInput(-5025)).toBe("50.25");

    const onChange = vi.fn();
    render(
      wrap(
        <CurrencyInput
          id="amount"
          label="Amount"
          valueCents={-10000}
          onChangeCents={onChange}
        />,
      ),
    );

    const input = screen.getByLabelText("Amount");
    fireEvent.change(input, { target: { value: "250,75" } });
    expect(onChange).toHaveBeenLastCalledWith(-25075);

    fireEvent.click(screen.getByRole("button", { name: "Expense (-)" }));
    expect(onChange).toHaveBeenLastCalledWith(25075);

    // Words are stripped and '-' / '+' toggles Expense/Income
    fireEvent.change(input, { target: { value: "abc12.34-" } });
    expect((input as HTMLInputElement).value).toBe("12.34");
    expect(onChange).toHaveBeenLastCalledWith(-1234);

    fireEvent.keyDown(input, { key: "+" });
    expect(onChange).toHaveBeenLastCalledWith(1234);

    // forceIncome hides the sign toggle and ignores '-' sign switching
    cleanup();
    const onPositiveChange = vi.fn();
    render(
      wrap(
        <CurrencyInput
          id="positive-amount"
          label="Positive"
          valueCents={5000}
          onChangeCents={onPositiveChange}
          forceIncome
        />,
      ),
    );
    expect(screen.queryByRole("button", { name: /Expense|Income/ })).toBeNull();
    fireEvent.change(screen.getByLabelText("Positive"), { target: { value: "-75.00" } });
    expect(onPositiveChange).toHaveBeenLastCalledWith(7500);

    // ATM-style cents entry builds digits on the go (1 -> 0.01 -> 0.11 -> 1.11, Backspace -> 0.11)
    cleanup();
    let atmCents = 0;
    const onAtmChange = vi.fn((next: number) => {
      atmCents = next;
    });
    const { rerender } = render(
      wrap(
        <CurrencyInput
          id="atm-amount"
          label="ATM"
          valueCents={atmCents}
          onChangeCents={onAtmChange}
        />,
      ),
    );
    const atmInput = screen.getByLabelText("ATM") as HTMLInputElement;
    const typeKey = (key: string) => {
      fireEvent.keyDown(atmInput, { key });
      rerender(
        wrap(
          <CurrencyInput
            id="atm-amount"
            label="ATM"
            valueCents={atmCents}
            onChangeCents={onAtmChange}
          />,
        ),
      );
    };
    typeKey("1");
    expect(atmInput.value).toBe("0.01");
    expect(atmCents).toBe(-1);
    typeKey("1");
    expect(atmInput.value).toBe("0.11");
    expect(atmCents).toBe(-11);
    typeKey("1");
    expect(atmInput.value).toBe("1.11");
    expect(atmCents).toBe(-111);
    typeKey("Backspace");
    expect(atmInput.value).toBe("0.11");
    expect(atmCents).toBe(-11);
  });

  it("navigates years, picks months, and shows period summary header", () => {
    const onYear = vi.fn();
    const onMonth = vi.fn();
    const onAll = vi.fn();

    render(
      wrap(
        <div>
          <MonthYearHeader periodLabel="2027-04" totalCents={-33340} />
          <MonthYearSelector
            year={2027}
            month={4}
            years={[2026, 2027, 2028]}
            countsByMonth={{ 4: 120 }}
            onChangeYear={onYear}
            onSelectMonth={onMonth}
            onSelectAll={onAll}
          />
        </div>,
      ),
    );

    expect(screen.getByText("2027-04")).toBeInTheDocument();
    expect(document.getElementById("priceSum")?.textContent).toContain("333");

    fireEvent.click(screen.getByLabelText("Next year"));
    expect(onYear).toHaveBeenCalledWith(2028);

    fireEvent.click(screen.getByTitle("April: 120"));
    expect(onMonth).toHaveBeenCalledWith(null);

    fireEvent.click(screen.getByRole("button", { name: "Select All" }));
    expect(onAll).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: "s" });
    expect(onAll).toHaveBeenCalledTimes(2);

    // When Select All is active (selectedMonthYears=[]), only months with count > 0 show aria-pressed="true"
    cleanup();
    render(
      wrap(
        <MonthYearSelector
          year={2027}
          month={null}
          selectedMonthYears={[]}
          years={[2027]}
          countsByMonth={{ 4: 5 }}
          onChangeYear={vi.fn()}
          onSelectMonth={vi.fn()}
          onSelectAll={vi.fn()}
        />,
      ),
    );
    expect(screen.getByTitle("January: 0")).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByTitle("April: 5")).toHaveAttribute("aria-pressed", "true");

    const onOnly = vi.fn();
    render(
      wrap(
        <MonthYearSelector
          year={2027}
          month={null}
          selectedMonthYears={[202703, 202704]}
          years={[2027]}
          countsByMonth={{ 3: 5, 4: 8 }}
          onChangeYear={vi.fn()}
          onSelectMonth={vi.fn()}
          onSelectOnlyMonthYear={onOnly}
          onSelectAll={vi.fn()}
        />,
      ),
    );
    fireEvent.click(screen.getByTitle("March: 5"), { shiftKey: true });
    expect(onOnly).toHaveBeenCalledWith(202703);
  });

  it("evaluates calculator expressions and shows selection sum bar", () => {
    expect(evaluateArithmetic("125.50+24.50*2")).toBe(174.5);
    expect(evaluateArithmetic("10/0")).toBeNull();

    render(
      wrap(
        <div>
          <SelectionSumBar selectedCount={2} selectedSumCents={-15000} />
          <CalculatorWidget />
        </div>,
      ),
    );

    expect(document.getElementById("totalPriceSum")?.textContent).toContain("Selected sum (2)");

    fireEvent.click(screen.getByLabelText("Calculator"));
    const display = screen.getByLabelText("Calculator display");
    fireEvent.change(display, { target: { value: "100+50" } });
    fireEvent.keyDown(display, { key: "Enter" });

    expect(screen.getByText("100+50 = 150")).toBeInTheDocument();
  });

  it("renders MobileFloatingNav create button, scroll controls, and paperclip fiscal menu", () => {
    const onCreate = vi.fn();
    const scrollSpy = vi.fn();
    window.scrollTo = scrollSpy as unknown as typeof window.scrollTo;

    render(wrap(<MobileFloatingNav onCreate={onCreate} />));

    fireEvent.click(screen.getByRole("button", { name: "New transaction" }));
    expect(onCreate).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Scroll to top" }));
    expect(scrollSpy).toHaveBeenCalledWith({ top: 0, behavior: "smooth" });
  });
});
