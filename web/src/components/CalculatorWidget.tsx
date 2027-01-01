import { Calculator, X } from "lucide-react";
import { useState, type KeyboardEvent } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function SelectionSumBar({
  selectedCount,
  selectedSumCents,
}: {
  selectedCount: number;
  selectedSumCents: number;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  if (selectedCount === 0) {
    return null;
  }

  return (
    <div className="fixed right-4 bottom-16 z-40 rounded-lg border border-yellow-600 bg-yellow-400 px-3 py-2 text-sm font-bold text-black shadow-lg sm:bottom-20">
      <span id="totalPriceSum">
        {t.selectedTotalLabel} ({selectedCount}):{" "}
        {formatCents(selectedSumCents, intlLocale)}
      </span>
    </div>
  );
}

/** Safe recursive-descent arithmetic evaluator (+, -, *, /, decimals). */
export function evaluateArithmetic(expr: string): number | null {
  const sanitized = expr.replace(/\s+/g, "").replace(/,/g, ".");
  if (!sanitized || !/^[0-9+\-*/.()]+$/.test(sanitized)) {
    return null;
  }
  let pos = 0;

  const parseExpr = (): number | null => {
    let left = parseTerm();
    if (left === null) return null;
    while (pos < sanitized.length && (sanitized[pos] === "+" || sanitized[pos] === "-")) {
      const op = sanitized[pos++];
      const right = parseTerm();
      if (right === null) return null;
      left = op === "+" ? left + right : left - right;
    }
    return left;
  };

  const parseTerm = (): number | null => {
    let left = parseFactor();
    if (left === null) return null;
    while (pos < sanitized.length && (sanitized[pos] === "*" || sanitized[pos] === "/")) {
      const op = sanitized[pos++];
      const right = parseFactor();
      if (right === null) return null;
      if (op === "/") {
        if (right === 0) return null;
        left /= right;
      } else {
        left *= right;
      }
    }
    return left;
  };

  const parseFactor = (): number | null => {
    if (sanitized[pos] === "-") {
      pos++;
      const inner = parseFactor();
      return inner === null ? null : -inner;
    }
    if (sanitized[pos] === "(") {
      pos++;
      const inner = parseExpr();
      if (inner === null || sanitized[pos] !== ")") return null;
      pos++;
      return inner;
    }
    const start = pos;
    while (pos < sanitized.length && /[0-9.]/.test(sanitized[pos])) {
      pos++;
    }
    if (start === pos) return null;
    const num = Number(sanitized.slice(start, pos));
    return Number.isFinite(num) ? num : null;
  };

  const result = parseExpr();
  if (result === null || pos !== sanitized.length || !Number.isFinite(result)) {
    return null;
  }
  return Math.round(result * 100) / 100;
}

const KEYS = [
  "7",
  "8",
  "9",
  "/",
  "4",
  "5",
  "6",
  "*",
  "1",
  "2",
  "3",
  "-",
  "0",
  ".",
  "=",
  "+",
];

export function CalculatorWidget({ inline = false }: { inline?: boolean } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);

  const [open, setOpen] = useState(false);
  const [display, setDisplay] = useState("");
  const [history, setHistory] = useState<string[]>([]);

  const compute = () => {
    const val = evaluateArithmetic(display);
    if (val === null) return;
    const entry = `${display} = ${val}`;
    setHistory((prev) => [entry, ...prev].slice(0, 20));
    setDisplay(String(val));
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      compute();
    }
  };

  return (
    <>
      {inline ? (
        <button
          type="button"
          aria-label={t.calculatorTitle}
          onClick={() => setOpen((prev) => !prev)}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-orange-500/50 bg-orange-500/15 px-3 text-xs font-semibold text-orange-200 transition-colors hover:bg-orange-500/25 hover:text-white"
        >
          <Calculator className="h-3.5 w-3.5" />
          <span>{t.calculatorTitle}</span>
        </button>
      ) : (
        <button
          type="button"
          aria-label={t.calculatorTitle}
          onClick={() => setOpen((prev) => !prev)}
          className="fixed right-4 bottom-4 z-50 hidden h-11 w-11 items-center justify-center rounded-full bg-orange-600 text-black shadow-lg transition-transform hover:bg-orange-500 active:scale-95 sm:flex"
        >
          <Calculator className="h-5 w-5" />
        </button>
      )}

      {open && (
        <div
          role="dialog"
          aria-label={t.calculatorTitle}
          className="fixed right-4 bottom-16 z-50 flex w-[92vw] max-w-2xl flex-col overflow-hidden rounded-2xl border border-gray-700 bg-gray-900 text-white shadow-2xl sm:flex-row"
        >
          <div className="flex-1 p-5">
            <div className="mb-3 flex items-center justify-between">
              <h2 className="text-lg font-bold">{t.calculatorTitle}</h2>
              <button
                type="button"
                onClick={() => setOpen(false)}
                className="rounded-md p-1 text-gray-400 hover:bg-gray-800 hover:text-white"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <input
              type="text"
              aria-label="Calculator display"
              value={display}
              onChange={(e) => setDisplay(e.target.value.replace(/[^0-9+\-*/.,() ]/g, ""))}
              onKeyDown={handleKeyDown}
              className="mb-4 w-full rounded-md bg-gray-800 p-3 text-right font-mono text-3xl text-white outline-none"
            />

            <div className="grid grid-cols-4 gap-2">
              {KEYS.map((key) => {
                const isOp = ["/", "*", "-", "+"].includes(key);
                const isEq = key === "=";
                return (
                  <button
                    key={key}
                    type="button"
                    tabIndex={-1}
                    onClick={() => {
                      if (isEq) {
                        compute();
                      } else {
                        setDisplay((prev) => `${prev}${key}`);
                      }
                    }}
                    className={`rounded-lg p-3 text-lg font-semibold text-white transition-colors ${
                      isOp
                        ? "bg-orange-500 hover:bg-orange-600"
                        : isEq
                          ? "bg-blue-500 hover:bg-blue-600"
                          : "bg-gray-700 hover:bg-gray-600"
                    }`}
                  >
                    {key}
                  </button>
                );
              })}
              <button
                type="button"
                onClick={() => setDisplay("")}
                className="rounded-lg bg-red-500 p-3 text-lg font-semibold text-white hover:bg-red-600"
              >
                C
              </button>
              <button
                type="button"
                onClick={() => setDisplay((prev) => prev.slice(0, -1))}
                className="col-span-3 rounded-lg bg-yellow-500 p-3 text-lg font-semibold text-black hover:bg-yellow-400"
              >
                DEL
              </button>
            </div>
          </div>

          <div className="w-full border-t border-gray-700 bg-gray-800 p-5 sm:w-64 sm:border-t-0 sm:border-l">
            <h3 className="mb-3 text-sm font-semibold text-gray-300">
              {t.calculatorHistory}
            </h3>
            <ul className="max-h-64 space-y-1.5 overflow-y-auto font-mono text-sm text-gray-300">
              {history.map((item, idx) => (
                <li key={`${idx}-${item}`} className="truncate">
                  {item}
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}
    </>
  );
}
