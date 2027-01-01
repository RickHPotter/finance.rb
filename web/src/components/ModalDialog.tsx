import { X } from "lucide-react";
import { useEffect, useRef, type ReactNode } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

const AUTOFOCUS_FIELD_SELECTOR = [
  'input:not([type="hidden"]):not([type="checkbox"]):not([type="radio"]):not([type="file"]):not(:disabled):not([readonly])',
  "textarea:not(:disabled):not([readonly])",
  "select:not(:disabled)",
].join(", ");

export function ModalDialog({
  open,
  title,
  onClose,
  maxWidthClass = "max-w-2xl",
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  maxWidthClass?: string;
  children: ReactNode;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const dialogRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  useEffect(() => {
    if (!open) return;
    const frameId = window.requestAnimationFrame(() => {
      const dialog = dialogRef.current;
      if (!dialog) return;

      const explicitTarget = dialog.querySelector<HTMLElement>(
        "[data-autofocus]:not(:disabled)",
      );
      if (explicitTarget) {
        explicitTarget.focus();
        return;
      }

      const firstInput = dialog.querySelector<HTMLElement>(AUTOFOCUS_FIELD_SELECTOR);
      if (firstInput) {
        firstInput.focus();
        return;
      }

      const actionButtons = Array.from(
        dialog.querySelectorAll<HTMLButtonElement>(
          'button:not([data-modal-close="true"]):not(:disabled)',
        ),
      );
      const fallbackButton = actionButtons.at(-1);
      fallbackButton?.focus();
    });

    return () => window.cancelAnimationFrame(frameId);
  }, [open]);

  if (!open) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-black/60 p-2 pt-[max(0.5rem,env(safe-area-inset-top))] pb-[max(0.5rem,env(safe-area-inset-bottom))] backdrop-blur-xs sm:p-4"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={`my-auto flex max-h-[calc(100dvh-1rem)] w-full ${maxWidthClass} flex-col overflow-hidden rounded-xl border border-border bg-card p-4 text-card-foreground shadow-2xl sm:max-h-[calc(100dvh-2rem)] sm:overflow-visible sm:p-5`}
      >
        <div className="mb-3 flex shrink-0 items-center justify-between border-b border-border pb-2.5 sm:mb-4 sm:pb-3">
          <h3 className="truncate pr-2 text-base font-semibold sm:text-lg">{title}</h3>
          <button
            type="button"
            data-modal-close="true"
            aria-label={t.closeLabel}
            onClick={onClose}
            className="shrink-0 rounded-md p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto sm:overflow-visible">
          {children}
        </div>
      </div>
    </div>
  );
}
