import { Quote, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, type InputHTMLAttributes, type ReactNode, type TextareaHTMLAttributes } from "react";
import { Button } from "@/components/ui/button";
import { useAuth } from "@/lib/auth-context";
import { cn } from "@/lib/utils";

export type FormMode = "new" | "edit" | "duplicate";

const MODE_BADGE_CLASSES: Record<FormMode, string> = {
  new: "border-purple-500 bg-purple-100 text-purple-900 dark:border-purple-500 dark:bg-slate-900 dark:text-purple-300",
  edit: "border-sky-500 bg-sky-100 text-sky-900 dark:border-sky-500 dark:bg-slate-900 dark:text-sky-300",
  duplicate:
    "border-orange-500 bg-orange-100 text-orange-900 dark:border-orange-500 dark:bg-slate-900 dark:text-orange-300",
};

export function FormModeBadge({
  mode,
  label,
  className,
}: {
  mode: FormMode;
  label?: string;
  className?: string;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";

  const defaultLabel =
    mode === "new"
      ? isPt
        ? "Criando"
        : "Creating"
      : mode === "edit"
        ? isPt
          ? "Atualizando"
          : "Updating"
        : isPt
          ? "Duplicando"
          : "Duplicating";

  return (
    <span
      className={cn(
        "inline-flex items-center border-l-4 px-2.5 py-1 text-xs font-bold uppercase tracking-wide sm:text-sm dark:rounded-md dark:font-mono dark:font-semibold dark:tracking-wide",
        MODE_BADGE_CLASSES[mode],
        className,
      )}
    >
      {label ?? defaultLabel}
    </span>
  );
}

export function OutdoorInput({
  className,
  placeholder,
  value,
  blinkPlaceholder = true,
  type = "text",
  ...props
}: InputHTMLAttributes<HTMLInputElement> & {
  blinkPlaceholder?: boolean;
}) {
  const [cursorOn, setCursorOn] = useState(true);
  const isEmpty = value === undefined || value === null || String(value) === "";

  useEffect(() => {
    if (!blinkPlaceholder || !placeholder || !isEmpty) return;
    const timer = window.setInterval(() => {
      setCursorOn((prev) => !prev);
    }, 500);
    return () => window.clearInterval(timer);
  }, [blinkPlaceholder, placeholder, isEmpty]);

  const effectivePlaceholder =
    blinkPlaceholder && placeholder && isEmpty
      ? `${placeholder}${cursorOn ? "█" : " "}`
      : placeholder;

  return (
    <input
      type={type}
      value={value}
      placeholder={effectivePlaceholder}
      className={cn(
        "w-full rounded-sm border border-transparent bg-transparent px-2 py-2 text-center text-ellipsis text-xl font-extrabold text-foreground sm:px-4 sm:py-3 sm:text-2xl sm:tracking-tight lg:text-3xl xl:text-4xl 2xl:text-5xl placeholder:text-slate-600 focus:border-transparent focus:outline-none focus:ring-0 disabled:cursor-not-allowed disabled:opacity-60 dark:border-transparent dark:bg-transparent dark:font-semibold dark:text-slate-100 dark:placeholder:text-slate-700",
        className,
      )}
      {...props}
    />
  );
}

export function ActiveStatusCard({
  id,
  cardId,
  checked,
  onChange,
  label,
  description,
  activeLabel,
  inactiveLabel,
  disabled = false,
  className,
}: {
  id?: string;
  cardId?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  activeLabel?: string;
  inactiveLabel?: string;
  disabled?: boolean;
  className?: string;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const statusText = checked
    ? (activeLabel ?? (isPt ? "Ativo" : "Active"))
    : (inactiveLabel ?? (isPt ? "Inativo" : "Inactive"));

  return (
    <div
      id={cardId}
      className={cn(
        "flex items-center justify-between gap-4 rounded-lg border border-border/80 bg-muted/25 px-4 py-3 dark:border-slate-800 dark:bg-slate-950/40",
        className,
      )}
    >
      <div className="min-w-0">
        <label
          htmlFor={id}
          className="block cursor-pointer text-sm font-medium text-foreground"
        >
          {label}
        </label>
        {description && (
          <p className="mt-0.5 text-xs text-muted-foreground">{description}</p>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-2.5">
        <span
          className={cn(
            "text-xs font-semibold",
            checked
              ? "text-emerald-700 dark:text-emerald-400"
              : "text-muted-foreground",
          )}
        >
          {statusText}
        </span>
        <button
          id={id}
          type="button"
          role="switch"
          aria-checked={checked}
          disabled={disabled}
          onClick={() => onChange(!checked)}
          className={cn(
            "relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/50 focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:cursor-not-allowed disabled:opacity-50",
            checked ? "bg-emerald-600 dark:bg-emerald-500" : "bg-slate-300 dark:bg-slate-700",
          )}
        >
          <span
            className={cn(
              "pointer-events-none inline-block size-5 rounded-full bg-white shadow-sm transition-transform",
              checked ? "translate-x-5" : "translate-x-0.5",
            )}
          />
        </button>
      </div>
    </div>
  );
}

export function FormActionRow({
  submitting = false,
  submitLabel,
  extraActions,
  onDelete,
  deleting = false,
  deleteLabel,
  className,
}: {
  submitting?: boolean;
  submitLabel?: string;
  extraActions?: ReactNode;
  onDelete?: () => void;
  deleting?: boolean;
  deleteLabel?: string;
  className?: string;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";

  return (
    <div className={cn("flex flex-col-reverse items-stretch justify-center gap-2.5 pt-2 sm:flex-row sm:flex-wrap sm:items-center sm:gap-3", className)}>
      <Button
        type="submit"
        className="w-full sm:w-auto sm:min-w-44 md:min-w-56"
        disabled={submitting || deleting}
      >
        {submitLabel ?? (isPt ? "Salvar" : "Save")}
      </Button>
      {extraActions}
      {onDelete && (
        <Button
          type="button"
          variant="destructive"
          className="w-full sm:w-auto sm:min-w-44 md:min-w-56"
          onClick={onDelete}
          disabled={submitting || deleting}
        >
          <Trash2 className="h-4 w-4" />
          <span>{deleteLabel ?? (isPt ? "Excluir" : "Delete")}</span>
        </Button>
      )}
    </div>
  );
}

export function AutoGrowTextarea({
  className,
  placeholder,
  value,
  blinkPlaceholder = true,
  rows = 2,
  ...props
}: TextareaHTMLAttributes<HTMLTextAreaElement> & {
  blinkPlaceholder?: boolean;
}) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const [cursorOn, setCursorOn] = useState(true);
  const isEmpty = value === undefined || value === null || String(value) === "";

  useEffect(() => {
    if (!blinkPlaceholder || !placeholder || !isEmpty) return;
    const timer = window.setInterval(() => {
      setCursorOn((prev) => !prev);
    }, 500);
    return () => window.clearInterval(timer);
  }, [blinkPlaceholder, placeholder, isEmpty]);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.max(el.scrollHeight, 56)}px`;
  }, [value]);

  const effectivePlaceholder =
    blinkPlaceholder && placeholder && isEmpty
      ? `${placeholder}${cursorOn ? "█" : " "}`
      : placeholder;

  return (
    <div className="relative w-full">
      <Quote className="pointer-events-none absolute top-3.5 left-3.5 h-4 w-4 text-muted-foreground/70" />
      <textarea
        ref={textareaRef}
        rows={rows}
        value={value}
        placeholder={effectivePlaceholder}
        className={cn(
          "w-full resize-none overflow-hidden rounded-sm border border-slate-300/90 bg-white py-3 pr-4 pl-10 text-sm text-foreground shadow-sm transition-[border-color,box-shadow,background-color] placeholder:text-muted-foreground/80 hover:border-slate-400/90 focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-60 dark:border-slate-700/90 dark:bg-slate-900/70 dark:text-slate-200 dark:italic dark:placeholder:text-slate-500 dark:hover:border-slate-600 dark:focus-visible:border-sky-400/80 dark:focus-visible:ring-sky-400/25",
          className,
        )}
        {...props}
      />
    </div>
  );
}
