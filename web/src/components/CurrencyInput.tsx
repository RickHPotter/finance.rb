import { useEffect, useState, type ReactNode } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function CurrencyInput({
  id,
  label,
  valueCents,
  onChangeCents,
  forceExpense = false,
  forceIncome = false,
  autoFocus = false,
  focusTrigger = 0,
  hideLabel = false,
  compactSign = false,
  disabled = false,
  inputClassName,
  endAdornment,
}: {
  id: string;
  label: string;
  valueCents: number;
  onChangeCents: (next: number) => void;
  forceExpense?: boolean;
  forceIncome?: boolean;
  autoFocus?: boolean;
  focusTrigger?: number;
  hideLabel?: boolean;
  compactSign?: boolean;
  disabled?: boolean;
  inputClassName?: string;
  endAdornment?: ReactNode;
}) {
  const { locale, me } = useAuth();
  const t = getTranslations(locale);
  const region = me?.preference?.region;
  const intlLocale: "pt-BR" | "en-US" =
    region === "us" || region === "iso"
      ? "en-US"
      : region === "br"
        ? "pt-BR"
        : locale === "pt-BR"
          ? "pt-BR"
          : "en-US";
  const signLocked = forceExpense || forceIncome;

  const formatGroupedAbsCents = (absCents: number) =>
    new Intl.NumberFormat(intlLocale, {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(Math.abs(absCents) / 100);

  const [isExpense, setIsExpense] = useState(
    forceExpense ? true : forceIncome ? false : valueCents <= 0,
  );
  const [text, setText] = useState(() => formatGroupedAbsCents(valueCents));

  useEffect(() => {
    if (!autoFocus && focusTrigger === 0) return;
    const el = document.getElementById(id) as HTMLInputElement | null;
    el?.focus();
    el?.select();
  }, [autoFocus, focusTrigger, id]);

  useEffect(() => {
    const digits = text.replace(/\D/g, "");
    const absCurrent = digits ? Number.parseInt(digits, 10) : 0;
    const signedCurrent = isExpense ? -absCurrent : absCurrent;
    const expectedExpense = forceExpense ? true : forceIncome ? false : valueCents <= 0;
    const expectedText = formatGroupedAbsCents(valueCents);
    if (
      signedCurrent !== valueCents ||
      isExpense !== expectedExpense ||
      text !== expectedText
    ) {
      setIsExpense(expectedExpense);
      setText(expectedText);
    }
  }, [valueCents, forceExpense, forceIncome, intlLocale]);

  const currentAbsCents = () => {
    const digits = text.replace(/\D/g, "");
    return digits ? Number.parseInt(digits, 10) : Math.abs(valueCents);
  };

  const applyAtmCents = (nextAbs: number, expenseMode: boolean) => {
    const clamped = Math.min(Math.max(0, Math.trunc(nextAbs)), 999_999_999);
    setText(formatGroupedAbsCents(clamped));
    onChangeCents(expenseMode ? -clamped : clamped);
  };

  return (
    <div className="space-y-1">
      {!hideLabel && (
        <div className="flex items-center justify-between gap-2">
          <Label htmlFor={id}>{label}</Label>
          <span className="font-mono text-xs text-muted-foreground">
            {formatCents(valueCents, intlLocale)}
          </span>
        </div>
      )}
      <div className={`flex items-center ${compactSign ? "gap-0" : "gap-1.5"}`}>
        {!signLocked && (
          <button
            type="button"
            tabIndex={-1}
            disabled={disabled}
            aria-label={isExpense ? t.expenseSign : t.incomeSign}
            title={isExpense ? t.expenseSign : t.incomeSign}
            onClick={() => {
              if (disabled) return;
              const nextMode = !isExpense;
              setIsExpense(nextMode);
              applyAtmCents(currentAbsCents(), nextMode);
            }}
            className={`h-10 shrink-0 cursor-pointer border font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
              compactSign
                ? "w-8 rounded-l-sm rounded-r-none border-r-0 px-0 font-mono text-base font-bold"
                : "rounded-sm px-3 text-xs"
            } ${
              isExpense
                ? "border-red-500/60 bg-red-500/10 text-red-700 dark:text-red-300"
                : "border-emerald-500/60 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
            }`}
          >
            {compactSign ? (isExpense ? "-" : "+") : isExpense ? t.expenseSign : t.incomeSign}
          </button>
        )}
        <div className="flex min-w-0 flex-1 items-stretch">
          <div className="relative min-w-0 flex-1">
            <span className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-xs font-semibold text-muted-foreground">
              R$
            </span>
            <Input
              id={id}
              aria-label={hideLabel ? label : undefined}
              inputMode="numeric"
              disabled={disabled}
              value={text}
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={(e) => {
              if (e.ctrlKey || e.metaKey || e.altKey) return;
              if (e.key === "-") {
                e.preventDefault();
                if (!signLocked) {
                  setIsExpense(true);
                  applyAtmCents(currentAbsCents(), true);
                }
                return;
              }
              if (e.key === "+") {
                e.preventDefault();
                if (!signLocked) {
                  setIsExpense(false);
                  applyAtmCents(currentAbsCents(), false);
                }
                return;
              }
              if (/^[0-9]$/.test(e.key)) {
                e.preventDefault();
                const digit = Number(e.key);
                const el = e.currentTarget;
                const allSelected =
                  el.selectionStart === 0 && el.selectionEnd === el.value.length;
                const nextAbs = allSelected ? digit : currentAbsCents() * 10 + digit;
                applyAtmCents(nextAbs, isExpense);
                return;
              }
              if (e.key === "Backspace" || e.key === "Delete") {
                e.preventDefault();
                const el = e.currentTarget;
                const allSelected =
                  el.selectionStart === 0 && el.selectionEnd === el.value.length;
                const nextAbs = allSelected ? 0 : Math.floor(currentAbsCents() / 10);
                applyAtmCents(nextAbs, isExpense);
                return;
              }
              const allowedControl = [
                "Tab",
                "Enter",
                "Escape",
                "ArrowLeft",
                "ArrowRight",
                "ArrowUp",
                "ArrowDown",
                "Home",
                "End",
              ];
              if (!allowedControl.includes(e.key)) {
                e.preventDefault();
              }
            }}
            onChange={(e) => {
              const raw = e.target.value;
              let nextMode = isExpense;
              if (!signLocked) {
                if (raw.includes("-")) nextMode = true;
                else if (raw.includes("+")) nextMode = false;
              }
              if (nextMode !== isExpense) {
                setIsExpense(nextMode);
              }
              const digits = raw.replace(/\D/g, "");
              const nextAbs = digits ? Number.parseInt(digits, 10) : 0;
              applyAtmCents(nextAbs, nextMode);
            }}
            className={`pl-9 font-mono ${compactSign && !signLocked ? "rounded-l-none" : ""} ${endAdornment ? "rounded-r-none" : ""} ${inputClassName ?? ""}`}
          />
          </div>
          {endAdornment}
        </div>
      </div>
    </div>
  );
}
