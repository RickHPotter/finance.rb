import type { ReactNode } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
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
  onSelectAll: () => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const availableYears =
    years && years.length > 0 ? years : [year - 1, year, year + 1];
  const minYear = Math.min(...availableYears);
  const maxYear = Math.max(...availableYears);

  const monthFmtShort = new Intl.DateTimeFormat(intlLocale, { month: "short" });
  const monthFmtLong = new Intl.DateTimeFormat(intlLocale, { month: "long" });
  const isAllActive = selectedMonthYears ? selectedMonthYears.length === 0 : month === null;

  return (
    <div className="w-full space-y-3 rounded-lg border border-border bg-card p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            aria-label="Previous year"
            disabled={year <= minYear}
            onClick={() => onChangeYear(year - 1)}
            className="rounded-sm p-1.5 text-base font-bold text-slate-900 ring-1 ring-purple-600 transition-colors hover:bg-gray-100 disabled:pointer-events-none disabled:opacity-20 dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800"
          >
            ←
          </button>
          <span className="rounded-sm px-2.5 py-1 text-base font-bold text-slate-900 ring-1 ring-zinc-200 dark:bg-slate-900 dark:text-slate-100 dark:ring-slate-700">
            {year}
          </span>
          <button
            type="button"
            aria-label="Next year"
            disabled={year >= maxYear}
            onClick={() => onChangeYear(year + 1)}
            className="rounded-sm p-1.5 text-base font-bold text-slate-900 ring-1 ring-purple-600 transition-colors hover:bg-gray-100 disabled:pointer-events-none disabled:opacity-20 dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800"
          >
            →
          </button>
          <button
            type="button"
            onClick={onSelectAll}
            className={`rounded-sm px-2.5 py-1 text-sm font-medium ring-1 transition-colors ${
              isAllActive
                ? "bg-sky-500 text-white ring-sky-500"
                : "text-slate-900 ring-purple-600 hover:bg-gray-100 dark:bg-slate-900 dark:text-slate-200 dark:ring-slate-700 dark:hover:bg-slate-800"
            }`}
          >
            {t.allMonths}
          </button>
        </div>

        {rightSlot && <div className="flex flex-wrap items-center gap-2">{rightSlot}</div>}
      </div>

      <div className="grid grid-cols-3 gap-2 sm:grid-cols-4 lg:grid-cols-6 2xl:grid-cols-12">
        {Array.from({ length: 12 }, (_, idx) => idx + 1).map((m) => {
          const count = countsByMonth[m] ?? 0;
          const my = year * 100 + m;
          const active = selectedMonthYears ? selectedMonthYears.includes(my) : month === m;
          const refDate = new Date(year, m - 1, 1);
          const shortName = monthFmtShort.format(refDate);
          const longName = monthFmtLong.format(refDate);

          return (
            <button
              key={m}
              type="button"
              title={`${longName}: ${count}`}
              aria-pressed={active}
              onClick={() => {
                if (onToggleMonthYear) {
                  onToggleMonthYear(my);
                } else {
                  onSelectMonth(active ? null : m);
                }
              }}
              className={`relative rounded-lg border px-2 py-1.5 text-center text-xs font-medium shadow-xs transition-colors ${
                active
                  ? "border-sky-500 bg-sky-500/15 text-sky-900 dark:bg-sky-500/25 dark:text-sky-100"
                  : "border-border bg-background text-foreground hover:bg-blue-100/70 dark:hover:bg-slate-800"
              }`}
            >
              <span className="pointer-events-none absolute top-1 bottom-1 left-1.5 flex w-1">
                <span
                  className={`h-full w-full rounded-full ${intensityColour(count)} opacity-80`}
                />
              </span>
              <span className="sm:hidden">{shortName}</span>
              <span className="hidden sm:inline">{longName}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
