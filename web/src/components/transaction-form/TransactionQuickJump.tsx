import { useEffect, useState, type RefObject } from "react";

export interface QuickJumpField {
  key: string;
  label: string;
  focus: () => void;
}

export function TransactionQuickJump({
  formRef,
  fields,
  onToggleChain,
  chainLabel,
}: {
  formRef: RefObject<HTMLFormElement | null>;
  fields: QuickJumpField[];
  onToggleChain?: () => void;
  chainLabel?: string;
}) {
  const [armed, setArmed] = useState(false);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const formEl = formRef.current;
      if (!formEl) return;

      if (document.querySelector('[role="dialog"]')) {
        if (armed) setArmed(false);
        return;
      }

      if (event.key === "Escape") {
        if (fields.length === 0) return;
        event.preventDefault();
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent("finance:close-selects"));
        setArmed((prev) => !prev);
        return;
      }

      const active = document.activeElement;
      const inside =
        formEl.contains(event.target as Node) ||
        (active !== null && formEl.contains(active));
      if (!armed && !inside) {
        return;
      }

      if (!armed) return;

      if (event.key.toLowerCase() === "d" && onToggleChain) {
        event.preventDefault();
        event.stopPropagation();
        onToggleChain();
        setArmed(false);
        return;
      }

      if (/^[1-9]$/.test(event.key)) {
        const idx = Number.parseInt(event.key, 10) - 1;
        const target = fields[idx];
        event.preventDefault();
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent("finance:close-selects"));
        setArmed(false);
        if (target) {
          target.focus();
        }
        return;
      }

      setArmed(false);
    };

    const onPointerDown = () => {
      setArmed(false);
    };

    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [formRef, fields, armed, onToggleChain]);

  if (!armed || fields.length === 0) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      data-quick-jump-active="true"
      className="fixed inset-x-0 bottom-4 z-50 mx-auto w-fit max-w-[calc(100vw-2rem)] rounded-2xl border border-slate-700 bg-slate-950/95 px-4 py-3 text-xs shadow-2xl ring-1 ring-slate-800 backdrop-blur-md"
    >
      <div className="mb-2 flex items-center gap-2 border-b border-slate-800 pb-2">
        <span className="rounded-md border border-amber-400/60 bg-amber-300/10 px-2 py-0.5 font-mono text-[11px] font-semibold tracking-wide text-amber-200">
          ESC
        </span>
        <span className="text-[11px] font-medium uppercase tracking-[0.18em] text-slate-400">
          Quick Jump
        </span>
      </div>
      <div className="flex flex-wrap gap-2 text-slate-200">
        {fields.slice(0, 9).map((field, index) => (
          <button
            key={field.key}
            type="button"
            onClick={() => {
              setArmed(false);
              field.focus();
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
        {onToggleChain && chainLabel && (
          <button
            type="button"
            onClick={() => {
              onToggleChain();
              setArmed(false);
            }}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-800 bg-slate-900/80 px-2.5 py-1.5 hover:border-violet-500/60"
          >
            <span className="rounded-md border border-violet-400/40 bg-violet-300/10 px-1.5 py-0.5 font-mono text-[11px] font-semibold text-violet-200">
              D
            </span>
            <span className="text-[11px] font-medium tracking-wide text-slate-100">
              {chainLabel}
            </span>
          </button>
        )}
      </div>
    </div>
  );
}
