import { useEffect, useRef, useState, type ReactNode } from "react";
import { useAuth } from "@/lib/auth-context";
import { formatCents } from "@/lib/money";

export function MonthYearHeader({
  periodLabel,
  totalCents,
}: {
  periodLabel: string;
  totalCents: number;
}) {
  const { locale } = useAuth();
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPositive = totalCents > 0;

  return (
    <div className="flex flex-wrap items-center gap-2 pt-2 pb-1 text-slate-800 dark:text-slate-100">
      <span className="rounded-lg border border-blue-600 bg-blue-200 px-3 py-1.5 text-sm font-semibold text-blue-900 dark:border-sky-500 dark:bg-slate-900 dark:text-sky-200">
        {periodLabel}
      </span>
      <span
        id="priceSum"
        className={`rounded-lg border px-3 py-1.5 font-mono text-sm font-semibold ${
          isPositive
            ? "border-emerald-600 bg-emerald-100 text-emerald-900 dark:border-emerald-500 dark:bg-slate-900 dark:text-emerald-300"
            : "border-red-600 bg-red-200 text-red-900 dark:border-red-500 dark:bg-slate-900 dark:text-red-200"
        }`}
      >
        {formatCents(totalCents, intlLocale)}
      </span>
    </div>
  );
}

function intensityColour(count: number): string {
  if (count > 99) return "bg-red-400";
  if (count > 50) return "bg-orange-400";
  if (count > 25) return "bg-yellow-300";
  if (count > 0) return "bg-green-400";
  return "bg-zinc-300 dark:bg-zinc-700";
}

export function MonthYearSelector({
  year,
  month,
  selectedMonthYears,
  years,
  countsByMonth = {},
  rightSlot,
  onChangeYear,
  onSelectMonth,
  onToggleMonthYear,
  onSelectOnlyMonthYear,
  onToggleMonthYearRange,
  onSelectAll,
}: {
  year: number;
  month: number | null;
  selectedMonthYears?: number[];
  years?: number[];
  countsByMonth?: Record<number, number>;
  rightSlot?: ReactNode;
  onChangeYear: (nextYear: number) => void;
  onSelectMonth: (nextMonth: number | null) => void;
  onToggleMonthYear?: (monthYear: number) => void;
  onSelectOnlyMonthYear?: (monthYear: number) => void;
  onToggleMonthYearRange?: (fromMonthYear: number, toMonthYear: number) => void;
  onSelectAll: () => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const dragStartRef = useRef<number | null>(null);
  const [dragEndHandled, setDragEndHandled] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || e.key.toLowerCase() !== "s") return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable) {
        return;
      }
      e.preventDefault();
      onSelectAll();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onSelectAll]);

  const availableYears =
    years && years.length > 0 ? years : [year - 1, year, year + 1];
  const minYear = Math.min(...availableYears);
  const maxYear = Math.max(...availableYears);

  const monthFmtShort = new Intl.DateTimeFormat(intlLocale, { month: "short" });
  const monthFmtLong = new Intl.DateTimeFormat(intlLocale, { month: "long" });
  const isAllActive = selectedMonthYears ? selectedMonthYears.length === 0 : month === null;

  return (
    <div className="w-full space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 sm:gap-3">
        <div className="flex items-center gap-2 sm:gap-3">
          <button
            type="button"
            aria-label="Previous year"
            disabled={year <= minYear}
            onClick={() => onChangeYear(year - 1)}
            className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-sm p-1 text-base font-bold leading-none text-slate-900 shadow-sm ring-1 ring-purple-600 transition-colors hover:bg-gray-100 disabled:pointer-events-none disabled:opacity-15 sm:text-lg dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800 dark:hover:text-white"
          >
            ←
          </button>
          <span className="inline-flex min-h-9 items-center rounded-sm px-2 text-base font-bold leading-none text-slate-900 shadow-sm ring-1 ring-zinc-200 sm:text-lg dark:bg-slate-900 dark:text-slate-100 dark:ring-slate-700">
            {year}
          </span>
          <button
            type="button"
            aria-label="Next year"
            disabled={year >= maxYear}
            onClick={() => onChangeYear(year + 1)}
            className="inline-flex min-h-9 min-w-9 items-center justify-center rounded-sm p-1 text-base font-bold leading-none text-slate-900 shadow-sm ring-1 ring-purple-600 transition-colors hover:bg-gray-100 disabled:pointer-events-none disabled:opacity-15 sm:text-lg dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800 dark:hover:text-white"
          >
            →
          </button>
          <button
            type="button"
            onClick={onSelectAll}
            title={isPt ? "Selecionar todos (s)" : "Select All (s)"}
            className={`inline-flex min-h-9 items-center rounded-sm px-2.5 text-sm leading-none shadow-sm ring-1 transition-colors sm:text-lg ${
              isAllActive
                ? "bg-blue-200 font-semibold text-blue-900 ring-purple-600 dark:bg-sky-900 dark:text-sky-100 dark:ring-slate-500"
                : "text-slate-900 ring-purple-600 hover:bg-gray-100 dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800 dark:hover:text-white"
            }`}
          >
            {isPt ? "Selecionar todos" : "Select All"}
          </button>
        </div>

        {rightSlot && <div className="hidden flex-wrap items-center gap-2 md:flex">{rightSlot}</div>}
      </div>

      <div className="grid grid-cols-3 gap-2 sm:grid-cols-4 lg:grid-cols-6 2xl:grid-cols-12">
        {Array.from({ length: 12 }, (_, idx) => idx + 1).map((m) => {
          const count = countsByMonth[m] ?? 0;
          const my = year * 100 + m;
          const active =
            (isAllActive && count > 0) ||
            (selectedMonthYears ? selectedMonthYears.includes(my) : month === m);
          const refDate = new Date(year, m - 1, 1);
          const shortName = monthFmtShort.format(refDate);
          const longName = monthFmtLong.format(refDate);

          return (
            <button
              key={m}
              type="button"
              title={`${longName}: ${count}`}
              aria-pressed={active}
              onMouseDown={() => {
                dragStartRef.current = my;
                setDragEndHandled(false);
              }}
              onMouseUp={(e) => {
                const start = dragStartRef.current;
                dragStartRef.current = null;
                if (start !== null && start !== my && !e.shiftKey && onToggleMonthYearRange) {
                  setDragEndHandled(true);
                  onToggleMonthYearRange(Math.min(start, my), Math.max(start, my));
                }
              }}
              onClick={(e) => {
                if (dragEndHandled) {
                  setDragEndHandled(false);
                  return;
                }
                if (e.shiftKey && onSelectOnlyMonthYear) {
                  onSelectOnlyMonthYear(my);
                  return;
                }
                if (onToggleMonthYear) {
                  onToggleMonthYear(my);
                } else {
                  onSelectMonth(active ? null : m);
                }
              }}
              className={`relative rounded-sm border border-transparent p-1.5 text-center text-sm font-medium shadow-sm transition-colors select-none ${
                active
                  ? "bg-blue-200 text-blue-900 dark:bg-sky-900 dark:text-sky-100"
                  : "bg-slate-100 text-slate-900 hover:bg-blue-100 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
              }`}
            >
              <span className="pointer-events-none absolute top-1 bottom-1 left-2 flex w-1">
                <span
                  className={`relative inline-flex h-full w-full rounded-full ${intensityColour(count)} opacity-80`}
                />
              </span>
              <span className="pointer-events-none pl-2 sm:hidden">{shortName}</span>
              <span className="pointer-events-none hidden pl-2 sm:inline">{longName}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
