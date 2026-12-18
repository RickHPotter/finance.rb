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
      className="fixed inset-0 z-50 flex items-center justify-center overflow-y-auto bg-black/60 p-4 backdrop-blur-xs"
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
        className={`my-auto w-full ${maxWidthClass} overflow-visible rounded-xl border border-border bg-card p-5 text-card-foreground shadow-2xl`}
      >
        <div className="mb-4 flex items-center justify-between border-b border-border pb-3">
          <h3 className="text-lg font-semibold">{title}</h3>
          <button
            type="button"
            data-modal-close="true"
            aria-label={t.closeLabel}
            onClick={onClose}
            className="rounded-md p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}
