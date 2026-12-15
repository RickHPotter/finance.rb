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
}: {
  id: string;
  label: string;
  valueCents: number;
  onChangeCents: (next: number) => void;
  forceExpense?: boolean;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const [isExpense, setIsExpense] = useState(forceExpense || valueCents <= 0);
  const [text, setText] = useState(() => formatAbsoluteCentsInput(valueCents));

  useEffect(() => {
    const parsedCurrent = parseCurrencyToCents(text);
    const signedCurrent =
      parsedCurrent === null
        ? 0
        : isExpense
          ? -Math.abs(parsedCurrent)
          : Math.abs(parsedCurrent);
    if (signedCurrent !== valueCents) {
      setIsExpense(forceExpense || valueCents <= 0);
      setText(formatAbsoluteCentsInput(valueCents));
    }
  }, [valueCents, forceExpense]);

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
        {!forceExpense && (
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
            onChange={(e) => {
              const next = e.target.value;
              setText(next);
              applySignedValue(next, isExpense);
            }}
            className="pl-8 font-mono"
          />
        </div>
      </div>
    </div>
  );
}
