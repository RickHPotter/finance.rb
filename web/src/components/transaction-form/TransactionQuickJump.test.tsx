import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  TransactionQuickJump,
  type QuickJumpField,
  type SingleQuickJumpConfig,
  type SplitQuickJumpConfig,
} from "@/components/transaction-form/TransactionQuickJump";

afterEach(cleanup);

function Harness({
  onSave,
  onFinishChainWithoutSaving,
  canFinishChainWithoutSaving = false,
  onToggleChain,
  onOpenAttachments,
  singleQuickJump,
  installmentCount = 0,
  onFocusInstallment,
  splitQuickJump,
  lineItemCount = 0,
}: {
  onSave?: () => void;
  onFinishChainWithoutSaving?: () => void;
  canFinishChainWithoutSaving?: boolean;
  onToggleChain?: () => void;
  onOpenAttachments?: () => void;
  singleQuickJump?: SingleQuickJumpConfig;
  installmentCount?: number;
  onFocusInstallment?: (num: number) => void;
  splitQuickJump?: SplitQuickJumpConfig;
  lineItemCount?: number;
}) {
  const formRef = useRef<HTMLFormElement | null>(null);
  const fields: QuickJumpField[] = [
    {
      key: "description",
      label: "Description",
      targetId: "desc",
      focus: () => document.getElementById("desc")?.focus(),
    },
  ];

  return (
    <form ref={formRef}>
      <input id="desc" />
      <button id="attachments-btn" type="button">
        Attachments
      </button>
      {singleQuickJump && (
        <>
          <div id="single-categories-stack" tabIndex={-1} />
          <div id="single-entities-stack" tabIndex={-1} />
        </>
      )}
      {splitQuickJump && (
        <>
          <button id="split-add-item-btn" type="button">
            Add Item
          </button>
          <button id="split-defaults-btn" type="button">
            Defaults
          </button>
          <button id="split-add-discount-btn" type="button">
            Add Discount
          </button>
          {Array.from({ length: lineItemCount }, (_, i) => (
            <div key={`li-${i + 1}`} data-line-item-number={i + 1} />
          ))}
        </>
      )}
      {Array.from({ length: installmentCount }, (_, i) => (
        <div key={`inst-${i + 1}`} data-installment-number={i + 1} />
      ))}
      <TransactionQuickJump
        formRef={formRef}
        fields={fields}
        onSave={onSave}
        onFinishChainWithoutSaving={onFinishChainWithoutSaving}
        canFinishChainWithoutSaving={canFinishChainWithoutSaving}
        onToggleChain={onToggleChain}
        chainLabel={onToggleChain ? "Create more" : undefined}
        onOpenAttachments={onOpenAttachments}
        attachmentsTargetId="attachments-btn"
        singleQuickJump={singleQuickJump}
        installmentCount={installmentCount}
        onFocusInstallment={onFocusInstallment}
        splitQuickJump={splitQuickJump}
      />
    </form>
  );
}

describe("TransactionQuickJump", () => {
  it("highlights root targets on ESC and clears highlights on second ESC", () => {
    render(<Harness onOpenAttachments={vi.fn()} />);

    const desc = document.getElementById("desc")!;
    const att = document.getElementById("attachments-btn")!;
    expect(desc).not.toHaveAttribute("data-quick-jump-target");

    fireEvent.keyDown(document, { key: "Escape" });
    expect(desc).toHaveAttribute("data-quick-jump-target", "true");
    expect(att).toHaveAttribute("data-quick-jump-target", "true");

    fireEvent.keyDown(document, { key: "Escape" });
    expect(desc).not.toHaveAttribute("data-quick-jump-target");
    expect(att).not.toHaveAttribute("data-quick-jump-target");
  });

  it("supports Enter to Save and Shift+Enter gated by canFinishChainWithoutSaving", () => {
    const onSave = vi.fn();
    const onFinish = vi.fn();

    const { rerender } = render(
      <Harness
        onSave={onSave}
        onFinishChainWithoutSaving={onFinish}
        canFinishChainWithoutSaving={false}
      />,
    );

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "Enter" });
    expect(onSave).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "Shift" });
    fireEvent.keyDown(document, { key: "Enter", shiftKey: true });
    expect(onFinish).not.toHaveBeenCalled();

    rerender(
      <Harness
        onSave={onSave}
        onFinishChainWithoutSaving={onFinish}
        canFinishChainWithoutSaving
      />,
    );

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "Shift" });
    fireEvent.keyDown(document, { key: "Enter", shiftKey: true });
    expect(onFinish).toHaveBeenCalledTimes(1);
  });

  it("uses O for loop, A for attachments, and ESC -> ? -> C/E for Single Purchase stacks", () => {
    const onToggleChain = vi.fn();
    const onOpenAttachments = vi.fn();
    const singleQuickJump: SingleQuickJumpConfig = {
      onFocusCategoriesStack: vi.fn(),
      onFocusEntitiesStack: vi.fn(),
    };

    render(
      <Harness
        onToggleChain={onToggleChain}
        onOpenAttachments={onOpenAttachments}
        singleQuickJump={singleQuickJump}
      />,
    );

    // D at root should no longer trigger loop
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "d" });
    expect(onToggleChain).not.toHaveBeenCalled();

    // C at root does not jump directly anymore
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "c" });
    expect(singleQuickJump.onFocusCategoriesStack).not.toHaveBeenCalled();

    // O and A at root
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "o" });
    expect(onToggleChain).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "a" });
    expect(onOpenAttachments).toHaveBeenCalledTimes(1);

    // ESC -> ? highlights stacks and jumps on C / E
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "?" });
    expect(document.getElementById("single-categories-stack")).toHaveAttribute(
      "data-quick-jump-target",
      "true",
    );
    expect(document.getElementById("single-entities-stack")).toHaveAttribute(
      "data-quick-jump-target",
      "true",
    );
    fireEvent.keyDown(document, { key: "c" });
    expect(singleQuickJump.onFocusCategoriesStack).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "?" });
    fireEvent.keyDown(document, { key: "e" });
    expect(singleQuickJump.onFocusEntitiesStack).toHaveBeenCalledTimes(1);
  });

  it("supports ESC -> I with Tab wrap-around, digit entry, live highlight, center scroll, and Enter", () => {
    const onFocusInstallment = vi.fn();
    render(<Harness installmentCount={12} onFocusInstallment={onFocusInstallment} />);

    const inst12 = document.querySelector<HTMLElement>('[data-installment-number="12"]')!;
    const inst1 = document.querySelector<HTMLElement>('[data-installment-number="1"]')!;
    const scroll12 = vi.fn();
    const scroll1 = vi.fn();
    inst12.scrollIntoView = scroll12;
    inst1.scrollIntoView = scroll1;

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "i" });

    // Shift+Tab from empty wraps to 12 and centers it
    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(inst12).toHaveAttribute("data-quick-jump-selected", "true");
    expect(scroll12).toHaveBeenCalledWith({
      behavior: "smooth",
      block: "center",
      inline: "center",
    });
    expect(screen.getByText("#12")).toBeInTheDocument();

    // Tab wraps back to 1 and centers it
    fireEvent.keyDown(document, { key: "Tab" });
    expect(inst1).toHaveAttribute("data-quick-jump-selected", "true");
    expect(scroll1).toHaveBeenCalledWith({
      behavior: "smooth",
      block: "center",
      inline: "center",
    });

    // Typing 2 turns "1" into "12"
    fireEvent.keyDown(document, { key: "2" });
    expect(screen.getByText("#12")).toBeInTheDocument();
    expect(onFocusInstallment).not.toHaveBeenCalled();

    fireEvent.keyDown(document, { key: "Enter" });
    expect(onFocusInstallment).toHaveBeenCalledWith(12);
  });

  it("handles ESC -> / for Split actions and ESC -> / -> L with Tab wrap-around over >9 items", () => {
    const split: SplitQuickJumpConfig = {
      lineItemCount: 12,
      onAddItem: vi.fn(),
      onOpenDefaults: vi.fn(),
      onAddDiscount: vi.fn(),
      onFocusLineItem: vi.fn(),
    };

    render(<Harness splitQuickJump={split} lineItemCount={12} />);

    // Highlight split toolbar buttons on ESC -> /
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "/" });
    expect(document.getElementById("split-add-item-btn")).toHaveAttribute(
      "data-quick-jump-target",
      "true",
    );
    expect(document.getElementById("split-defaults-btn")).toHaveAttribute(
      "data-quick-jump-target",
      "true",
    );
    expect(document.getElementById("split-add-discount-btn")).toHaveAttribute(
      "data-quick-jump-target",
      "true",
    );
    fireEvent.keyDown(document, { key: "a" });
    expect(split.onAddItem).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "/" });
    fireEvent.keyDown(document, { key: "s" });
    expect(split.onOpenDefaults).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "/" });
    fireEvent.keyDown(document, { key: "d" });
    expect(split.onAddDiscount).toHaveBeenCalledTimes(1);

    // ESC -> / -> L -> Tab cycling & multi-digit entry -> Enter
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "/" });
    fireEvent.keyDown(document, { key: "l" });

    // Shift+Tab from empty wraps to 12
    fireEvent.keyDown(document, { key: "Tab", shiftKey: true });
    expect(
      document.querySelector('[data-line-item-number="12"]'),
    ).toHaveAttribute("data-quick-jump-selected", "true");

    // Tab wraps back to 1
    fireEvent.keyDown(document, { key: "Tab" });
    expect(
      document.querySelector('[data-line-item-number="1"]'),
    ).toHaveAttribute("data-quick-jump-selected", "true");

    // Type 1 -> 1 (since 11 <= 12) -> actually pressing 1 appends to "1" -> "11"
    fireEvent.keyDown(document, { key: "1" });
    expect(screen.getByText("#11")).toBeInTheDocument();
    expect(split.onFocusLineItem).not.toHaveBeenCalled();

    fireEvent.keyDown(document, { key: "Enter" });
    expect(split.onFocusLineItem).toHaveBeenCalledWith(11);
  });

  it("selects existing description text when quick-jumping to description", () => {
    render(<Harness />);
    const desc = document.getElementById("desc") as HTMLInputElement;
    desc.value = "Existing description";

    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.keyDown(document, { key: "1" });

    expect(desc).toHaveFocus();
    expect(desc.selectionStart).toBe(0);
    expect(desc.selectionEnd).toBe("Existing description".length);
  });
});
