import { useEffect, useState, type RefObject } from "react";

export interface QuickJumpField {
  key: string;
  label: string;
  focus: () => void;
  targetId?: string;
}

export interface QuickJumpAction {
  key: string;
  label: string;
  onTrigger: () => void;
  targetId?: string;
  disabled?: boolean;
}

export interface SingleQuickJumpConfig {
  onFocusCategoriesStack: () => void;
  onFocusEntitiesStack: () => void;
  categoriesTargetId?: string;
  entitiesTargetId?: string;
}

export interface SplitQuickJumpConfig {
  lineItemCount: number;
  onAddItem: () => void;
  onOpenDefaults: () => void;
  onAddDiscount: () => void;
  onFocusLineItem: (num: number) => void;
}

type QuickJumpStage = "idle" | "root" | "single" | "split" | "installment" | "line_item";

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta"]);

export function TransactionQuickJump({
  formRef,
  fields,
  onSave,
  onFinishChainWithoutSaving,
  canFinishChainWithoutSaving = false,
  onToggleChain,
  chainLabel,
  onOpenAttachments,
  attachmentsTargetId,
  singleQuickJump,
  installmentCount = 0,
  onFocusInstallment,
  splitQuickJump,
  customActions,
}: {
  formRef: RefObject<HTMLFormElement | null>;
  fields: QuickJumpField[];
  onSave?: () => void;
  onFinishChainWithoutSaving?: () => void;
  canFinishChainWithoutSaving?: boolean;
  onToggleChain?: () => void;
  chainLabel?: string;
  onOpenAttachments?: () => void;
  attachmentsTargetId?: string;
  singleQuickJump?: SingleQuickJumpConfig;
  installmentCount?: number;
  onFocusInstallment?: (num: number) => void;
  splitQuickJump?: SplitQuickJumpConfig;
  customActions?: QuickJumpAction[];
}) {
  const [stage, setStage] = useState<QuickJumpStage>("idle");
  const [numberDigits, setNumberDigits] = useState("");
  const [badges, setBadges] = useState<
    Array<{ id: string; text: string; top: number; left: number; selected: boolean }>
  >([]);
  const armed = stage !== "idle";

  const reset = () => {
    setStage("idle");
    setNumberDigits("");
    setBadges([]);
  };

  const activateQuickJumpField = (field: QuickJumpField) => {
    field.focus();
    if (field.key === "description") {
      const active = document.activeElement;
      if (
        active instanceof HTMLInputElement ||
        active instanceof HTMLTextAreaElement
      ) {
        active.select();
      }
    }
  };

  // Live DOM highlighting, floating keycap badges, and center-scrolling
  useEffect(() => {
    if (stage === "idle" || typeof document === "undefined") {
      setBadges([]);
      return;
    }

    const marked: HTMLElement[] = [];
    const badgeEntries: Array<{ id: string; el: HTMLElement; text: string; selected: boolean }> =
      [];

    const markTarget = (el: HTMLElement | null, badgeText?: string, badgeSelected = false) => {
      if (!el) return;
      el.setAttribute("data-quick-jump-target", "true");
      if (!marked.includes(el)) marked.push(el);
      if (badgeText) {
        badgeEntries.push({
          id: `${badgeText}-${badgeEntries.length}`,
          el,
          text: badgeText,
          selected: badgeSelected,
        });
      }
    };

    const markSelected = (el: HTMLElement | null) => {
      if (!el) return;
      el.setAttribute("data-quick-jump-selected", "true");
      if (!marked.includes(el)) marked.push(el);
      if (typeof el.scrollIntoView === "function") {
        el.scrollIntoView({
          behavior: "smooth",
          block: "center",
          inline: "center",
        });
      }
    };

    if (stage === "root") {
      fields.slice(0, 9).forEach((field, idx) => {
        if (field.targetId) {
          markTarget(document.getElementById(field.targetId), String(idx + 1));
        }
      });
      if (singleQuickJump) {
        markTarget(document.getElementById("single-purchase-tab"), "?");
      }
      if (splitQuickJump) {
        markTarget(document.getElementById("split-purchase-tab"), "/");
      }
      if (onFocusInstallment && installmentCount > 0) {
        markTarget(document.getElementById("installments-section-heading"), "I");
      }
      if (attachmentsTargetId) {
        markTarget(document.getElementById(attachmentsTargetId), "A");
      }
      for (const action of customActions ?? []) {
        if (!action.disabled && action.targetId) {
          markTarget(document.getElementById(action.targetId), action.key.toUpperCase());
        }
      }
    } else if (stage === "single" && singleQuickJump) {
      markTarget(
        document.getElementById(singleQuickJump.categoriesTargetId ?? "single-categories-stack"),
        "C",
      );
      markTarget(
        document.getElementById(singleQuickJump.entitiesTargetId ?? "single-entities-stack"),
        "E",
      );
    } else if (stage === "split") {
      markTarget(document.getElementById("split-add-item-btn"), "A");
      markTarget(document.getElementById("split-defaults-btn"), "S");
      markTarget(document.getElementById("split-add-discount-btn"), "D");
    } else if (stage === "installment") {
      const parsed = Number.parseInt(numberDigits, 10);
      document
        .querySelectorAll<HTMLElement>("[data-installment-number]")
        .forEach((el) => {
          const rawNum = el.dataset.installmentNumber ?? "";
          const num = Number.parseInt(rawNum, 10);
          markTarget(el, rawNum, num >= 1 && num === parsed);
        });
      if (parsed >= 1 && parsed <= installmentCount) {
        markSelected(
          document.querySelector<HTMLElement>(`[data-installment-number="${parsed}"]`),
        );
      }
    } else if (stage === "line_item" && splitQuickJump) {
      const parsed = Number.parseInt(numberDigits, 10);
      document
        .querySelectorAll<HTMLElement>("[data-line-item-number]")
        .forEach((el) => {
          const rawNum = el.dataset.lineItemNumber ?? "";
          const num = Number.parseInt(rawNum, 10);
          markTarget(el, rawNum, num >= 1 && num === parsed);
        });
      if (parsed >= 1 && parsed <= splitQuickJump.lineItemCount) {
        markSelected(
          document.querySelector<HTMLElement>(`[data-line-item-number="${parsed}"]`),
        );
      }
    }

    const updateBadgePositions = () => {
      const next = badgeEntries.flatMap((entry) => {
        const rect = entry.el.getBoundingClientRect();
        if (rect.width === 0 && rect.height === 0) return [];
        return [
          {
            id: entry.id,
            text: entry.text,
            top: Math.max(4, rect.top - 10),
            left: Math.max(4, rect.left - 6),
            selected: entry.selected,
          },
        ];
      });
      setBadges(next);
    };

    updateBadgePositions();
    const rafId = window.requestAnimationFrame(updateBadgePositions);
    window.addEventListener("scroll", updateBadgePositions, { capture: true, passive: true });
    window.addEventListener("resize", updateBadgePositions);

    return () => {
      window.cancelAnimationFrame(rafId);
      window.removeEventListener("scroll", updateBadgePositions, true);
      window.removeEventListener("resize", updateBadgePositions);
      for (const el of marked) {
        el.removeAttribute("data-quick-jump-target");
        el.removeAttribute("data-quick-jump-selected");
      }
    };
  }, [stage, numberDigits, fields, attachmentsTargetId, singleQuickJump, installmentCount, onFocusInstallment, splitQuickJump, customActions]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const formEl = formRef.current;
      if (!formEl) return;

      if (document.querySelector('[role="dialog"]')) {
        if (armed) reset();
        return;
      }

      if (event.key === "Escape") {
        if (fields.length === 0) return;
        event.preventDefault();
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent("finance:close-selects"));
        if (armed) {
          reset();
        } else {
          setNumberDigits("");
          setStage("root");
        }
        return;
      }

      if (!armed) return;
      if (MODIFIER_KEYS.has(event.key)) return;

      const lower = event.key.toLowerCase();

      if (stage === "installment" || stage === "line_item") {
        const maxCount =
          stage === "installment" ? installmentCount : (splitQuickJump?.lineItemCount ?? 0);
        const onAccept =
          stage === "installment" ? onFocusInstallment : splitQuickJump?.onFocusLineItem;

        if (event.key === "Tab" && maxCount > 0) {
          event.preventDefault();
          event.stopPropagation();
          const current = Number.parseInt(numberDigits, 10);
          let next: number;
          if (event.shiftKey) {
            next = current >= 1 && current <= maxCount ? (current === 1 ? maxCount : current - 1) : maxCount;
          } else {
            next = current >= 1 && current <= maxCount ? (current === maxCount ? 1 : current + 1) : 1;
          }
          setNumberDigits(String(next));
          return;
        }

        if (/^[0-9]$/.test(event.key) && maxCount > 0) {
          event.preventDefault();
          event.stopPropagation();
          const combined = Number.parseInt(`${numberDigits}${event.key}`, 10);
          if (combined >= 1 && combined <= maxCount) {
            setNumberDigits(String(combined));
          } else {
            const single = Number.parseInt(event.key, 10);
            if (single >= 1 && single <= maxCount) {
              setNumberDigits(String(single));
            }
          }
          return;
        }

        if (event.key === "Backspace") {
          event.preventDefault();
          event.stopPropagation();
          setNumberDigits((prev) => prev.slice(0, -1));
          return;
        }

        if (event.key === "Enter") {
          event.preventDefault();
          event.stopPropagation();
          const parsed = Number.parseInt(numberDigits, 10);
          if (onAccept && parsed >= 1 && parsed <= maxCount) {
            onAccept(parsed);
          }
          reset();
          return;
        }

        reset();
        return;
      }

      if (stage === "single") {
        if (singleQuickJump) {
          if (lower === "c") {
            event.preventDefault();
            event.stopPropagation();
            singleQuickJump.onFocusCategoriesStack();
            reset();
            return;
          }
          if (lower === "e") {
            event.preventDefault();
            event.stopPropagation();
            singleQuickJump.onFocusEntitiesStack();
            reset();
            return;
          }
        }
        reset();
        return;
      }

      if (stage === "split") {
        if (splitQuickJump) {
          if (lower === "a") {
            event.preventDefault();
            event.stopPropagation();
            splitQuickJump.onAddItem();
            reset();
            return;
          }
          if (lower === "s") {
            event.preventDefault();
            event.stopPropagation();
            splitQuickJump.onOpenDefaults();
            reset();
            return;
          }
          if (lower === "d") {
            event.preventDefault();
            event.stopPropagation();
            splitQuickJump.onAddDiscount();
            reset();
            return;
          }
          if (lower === "l" && splitQuickJump.lineItemCount > 0) {
            event.preventDefault();
            event.stopPropagation();
            setNumberDigits("");
            setStage("line_item");
            return;
          }
        }
        reset();
        return;
      }

      // stage === "root"
      if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent("finance:close-selects"));
        if (event.shiftKey) {
          if (canFinishChainWithoutSaving && onFinishChainWithoutSaving) {
            onFinishChainWithoutSaving();
          }
        } else if (onSave) {
          onSave();
        } else {
          formEl.requestSubmit();
        }
        reset();
        return;
      }

      if (event.key === "?" && singleQuickJump) {
        event.preventDefault();
        event.stopPropagation();
        setStage("single");
        return;
      }

      if (event.key === "/" && splitQuickJump) {
        event.preventDefault();
        event.stopPropagation();
        setStage("split");
        return;
      }

      if (lower === "o" && onToggleChain) {
        event.preventDefault();
        event.stopPropagation();
        onToggleChain();
        reset();
        return;
      }

      if (lower === "a" && onOpenAttachments) {
        event.preventDefault();
        event.stopPropagation();
        onOpenAttachments();
        reset();
        return;
      }

      if (lower === "i" && onFocusInstallment && installmentCount > 0) {
        event.preventDefault();
        event.stopPropagation();
        setNumberDigits("");
        setStage("installment");
        return;
      }

      const matchedAction = (customActions ?? []).find(
        (action) => !action.disabled && action.key.toLowerCase() === lower,
      );
      if (matchedAction) {
        event.preventDefault();
        event.stopPropagation();
        matchedAction.onTrigger();
        reset();
        return;
      }

      if (/^[1-9]$/.test(event.key)) {
        const idx = Number.parseInt(event.key, 10) - 1;
        const target = fields[idx];
        event.preventDefault();
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent("finance:close-selects"));
        reset();
        if (target) {
          activateQuickJumpField(target);
        }
        return;
      }

      reset();
    };

    const onPointerDown = () => {
      reset();
    };

    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [
    formRef,
    fields,
    stage,
    armed,
    numberDigits,
    installmentCount,
    onSave,
    onFinishChainWithoutSaving,
    canFinishChainWithoutSaving,
    onToggleChain,
    onOpenAttachments,
    singleQuickJump,
    onFocusInstallment,
    splitQuickJump,
    customActions,
  ]);

  if (!armed || fields.length === 0) return null;

  const activeMaxCount =
    stage === "installment" ? installmentCount : (splitQuickJump?.lineItemCount ?? 0);
  const parsedNumber = Number.parseInt(numberDigits, 10);
  const hasValidNumber = parsedNumber >= 1 && parsedNumber <= activeMaxCount;

  return (
    <>
      {badges.length > 0 && (
        <div className="pointer-events-none fixed inset-0 z-[60]" aria-hidden="true">
          {badges.map((badge) => (
            <span
              key={badge.id}
              data-quick-jump-badge={badge.text}
              style={{ top: badge.top, left: badge.left }}
              className={
                badge.selected
                  ? "fixed rounded-md border border-orange-300 bg-orange-500 px-1.5 py-0.5 font-mono text-[10px] font-bold leading-none text-slate-950 shadow-lg"
                  : "fixed rounded-md border border-amber-400/80 bg-slate-950/95 px-1.5 py-0.5 font-mono text-[10px] font-bold leading-none text-amber-200 shadow-lg"
              }
            >
              {badge.text}
            </span>
          ))}
        </div>
      )}
      <div
        role="status"
        aria-live="polite"
        data-quick-jump-active="true"
        className="fixed inset-x-0 bottom-4 z-[90] mx-auto w-fit max-w-[calc(100vw-2rem)] rounded-2xl border border-slate-700 bg-slate-950/95 px-4 py-3 text-xs shadow-2xl ring-1 ring-slate-800 backdrop-blur-md"
      >
      <div className="mb-2 flex items-center gap-2 border-b border-slate-800 pb-2">
        <span className="rounded-md border border-amber-400/60 bg-amber-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold tracking-wide text-amber-200">
          ESC
        </span>
        {stage === "single" && (
          <span className="rounded-md border border-emerald-400/60 bg-emerald-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
            ?
          </span>
        )}
        {stage === "split" && (
          <span className="rounded-md border border-emerald-400/60 bg-emerald-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
            /
          </span>
        )}
        {stage === "installment" && (
          <span className="rounded-md border border-sky-400/60 bg-sky-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold text-sky-200">
            I {numberDigits || "_"}
          </span>
        )}
        {stage === "line_item" && (
          <span className="rounded-md border border-emerald-400/60 bg-emerald-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
            / › L {numberDigits || "_"}
          </span>
        )}
        <span className="text-[11px] font-medium uppercase tracking-[0.18em] text-slate-400">
          Quick Jump
        </span>
      </div>

      {(stage === "installment" || stage === "line_item") && (
        <div className="flex flex-wrap items-center gap-2 text-slate-200">
          <span className="text-[11px] text-slate-300">
            Tab / Shift+Tab or type 1–{activeMaxCount}, then Enter
          </span>
          {hasValidNumber && (
            <button
              type="button"
              onClick={() => {
                if (stage === "installment") {
                  onFocusInstallment?.(parsedNumber);
                } else {
                  splitQuickJump?.onFocusLineItem(parsedNumber);
                }
                reset();
              }}
              className="flex cursor-pointer items-center gap-1.5 rounded-lg border border-amber-400/50 bg-amber-400/10 px-2.5 py-1 font-mono text-[11px] font-semibold text-amber-200"
            >
              <span>ENTER</span>
              <span>#{parsedNumber}</span>
            </button>
          )}
        </div>
      )}

      {stage === "single" && singleQuickJump && (
        <div className="flex flex-wrap gap-2 text-slate-200">
          <button
            type="button"
            onClick={() => {
              singleQuickJump.onFocusCategoriesStack();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
          >
            <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
              C
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Categories
            </span>
          </button>
          <button
            type="button"
            onClick={() => {
              singleQuickJump.onFocusEntitiesStack();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
          >
            <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
              E
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Entities
            </span>
          </button>
        </div>
      )}

      {stage === "split" && splitQuickJump && (
        <div className="flex flex-wrap gap-2 text-slate-200">
          <button
            type="button"
            onClick={() => {
              splitQuickJump.onAddItem();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
          >
            <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
              A
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Add Item
            </span>
          </button>
          <button
            type="button"
            onClick={() => {
              splitQuickJump.onOpenDefaults();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
          >
            <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
              S
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Defaults
            </span>
          </button>
          <button
            type="button"
            onClick={() => {
              splitQuickJump.onAddDiscount();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
          >
            <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
              D
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Add Discount
            </span>
          </button>
          {splitQuickJump.lineItemCount > 0 && (
            <button
              type="button"
              onClick={() => {
                setNumberDigits("");
                setStage("line_item");
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-sky-500/60"
            >
              <span className="rounded-md border border-sky-400/40 bg-sky-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-sky-200">
                L #
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Line Item
              </span>
            </button>
          )}
        </div>
      )}

      {stage === "root" && (
        <div className="flex flex-wrap gap-2 text-slate-200">
          {fields.slice(0, 9).map((field, index) => (
            <button
              key={field.key}
              type="button"
              onClick={() => {
                reset();
                activateQuickJumpField(field);
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-sky-500/60"
            >
              <span className="rounded-md border border-sky-400/40 bg-sky-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-sky-200">
                {index + 1}
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                {field.label}
              </span>
            </button>
          ))}
          {singleQuickJump && (
            <button
              type="button"
              onClick={() => setStage("single")}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
            >
              <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
                ?
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Single
              </span>
            </button>
          )}
          {splitQuickJump && (
            <button
              type="button"
              onClick={() => setStage("split")}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-emerald-500/60"
            >
              <span className="rounded-md border border-emerald-400/40 bg-emerald-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-emerald-200">
                /
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Split
              </span>
            </button>
          )}
          {onOpenAttachments && (
            <button
              type="button"
              onClick={() => {
                reset();
                onOpenAttachments();
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-sky-500/60"
            >
              <span className="rounded-md border border-sky-400/40 bg-sky-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-sky-200">
                A
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Attachments
              </span>
            </button>
          )}
          {onFocusInstallment && installmentCount > 0 && (
            <button
              type="button"
              onClick={() => {
                setNumberDigits("");
                setStage("installment");
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-sky-500/60"
            >
              <span className="rounded-md border border-sky-400/40 bg-sky-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-sky-200">
                I #
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Installment
              </span>
            </button>
          )}
          {(customActions ?? []).map((action) => (
            <button
              key={action.key}
              type="button"
              disabled={action.disabled}
              onClick={() => {
                if (!action.disabled) {
                  action.onTrigger();
                  reset();
                }
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-violet-500/60 disabled:cursor-not-allowed disabled:opacity-45"
            >
              <span className="rounded-md border border-violet-400/40 bg-violet-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-violet-200">
                {action.key.toUpperCase()}
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                {action.label}
              </span>
            </button>
          ))}
          {onToggleChain && chainLabel && (
            <button
              type="button"
              onClick={() => {
                onToggleChain();
                reset();
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-violet-500/60"
            >
              <span className="rounded-md border border-violet-400/40 bg-violet-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-violet-200">
                O
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                {chainLabel}
              </span>
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              if (onSave) onSave();
              else formRef.current?.requestSubmit();
              reset();
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-amber-500/60"
          >
            <span className="rounded-md border border-amber-400/40 bg-amber-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-amber-200">
              ENTER
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              Save
            </span>
          </button>
          {canFinishChainWithoutSaving && onFinishChainWithoutSaving && (
            <button
              type="button"
              onClick={() => {
                onFinishChainWithoutSaving();
                reset();
              }}
              className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-rose-500/60"
            >
              <span className="rounded-md border border-rose-400/40 bg-rose-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-rose-200">
                SHIFT+ENTER
              </span>
              <span className="text-[11px] font-medium tracking-wide text-slate-100">
                Finish without Saving
              </span>
            </button>
          )}
        </div>
      )}
      </div>
    </>
  );
}
