import { useEffect, useState } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import {
  formatAbsoluteCentsInput,
  formatCents,
  parseCurrencyToCents,
} from "@/lib/money";

export function CurrencyInput({
  id,
  label,
  valueCents,
  onChangeCents,
  forceExpense = false,
  forceIncome = false,
  autoFocus = false,
  focusTrigger = 0,
}: {
  id: string;
  label: string;
  valueCents: number;
  onChangeCents: (next: number) => void;
  forceExpense?: boolean;
  forceIncome?: boolean;
  autoFocus?: boolean;
  focusTrigger?: number;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const signLocked = forceExpense || forceIncome;

  const [isExpense, setIsExpense] = useState(
    forceExpense ? true : forceIncome ? false : valueCents <= 0,
  );
  const [text, setText] = useState(() => formatAbsoluteCentsInput(valueCents));

  useEffect(() => {
    if (!autoFocus) return;
    const el = document.getElementById(id) as HTMLInputElement | null;
    el?.focus();
    el?.select();
  }, [autoFocus, focusTrigger, id]);

  useEffect(() => {
    const parsedCurrent = parseCurrencyToCents(text);
    const signedCurrent =
      parsedCurrent === null
        ? 0
        : isExpense
          ? -Math.abs(parsedCurrent)
          : Math.abs(parsedCurrent);
    const expectedExpense = forceExpense ? true : forceIncome ? false : valueCents <= 0;
    if (signedCurrent !== valueCents || isExpense !== expectedExpense) {
      setIsExpense(expectedExpense);
      setText(formatAbsoluteCentsInput(valueCents));
    }
  }, [valueCents, forceExpense, forceIncome]);

  const applySignedValue = (rawText: string, expenseMode: boolean) => {
    const parsed = parseCurrencyToCents(rawText);
    if (parsed === null) {
      onChangeCents(0);
      return;
    }
    const magnitude = Math.abs(parsed);
    onChangeCents(expenseMode ? -magnitude : magnitude);
  };

  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <Label htmlFor={id}>{label}</Label>
        <span className="font-mono text-xs text-muted-foreground">
          {formatCents(valueCents, intlLocale)}
        </span>
      </div>
      <div className="flex items-center gap-1.5">
        {!signLocked && (
          <button
            type="button"
            onClick={() => {
              const nextMode = !isExpense;
              setIsExpense(nextMode);
              applySignedValue(text, nextMode);
            }}
            className={`shrink-0 rounded-md border px-2.5 py-2 text-xs font-semibold transition-colors ${
              isExpense
                ? "border-red-500/60 bg-red-500/10 text-red-700 dark:text-red-300"
                : "border-emerald-500/60 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
            }`}
          >
            {isExpense ? t.expenseSign : t.incomeSign}
          </button>
        )}
        <div className="relative flex-1">
          <span className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-xs font-semibold text-muted-foreground">
            R$
          </span>
          <Input
            id={id}
            inputMode="decimal"
            value={text}
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={(e) => {
              if (e.ctrlKey || e.metaKey || e.altKey) return;
              if (e.key === "-") {
                e.preventDefault();
                if (!signLocked) {
                  setIsExpense(true);
                  applySignedValue(text, true);
                }
                return;
              }
              if (e.key === "+") {
                e.preventDefault();
                if (!signLocked) {
                  setIsExpense(false);
                  applySignedValue(text, false);
                }
                return;
              }
              const allowedControl = [
                "Backspace",
                "Delete",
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
              if (allowedControl.includes(e.key)) return;
              if (!/^[0-9.,]$/.test(e.key)) {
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
              const sanitized = raw.replace(/[^0-9.,]/g, "");
              setText(sanitized);
              applySignedValue(sanitized, nextMode);
            }}
            className="pl-8 font-mono"
          />
        </div>
      </div>
    </div>
  );
}
