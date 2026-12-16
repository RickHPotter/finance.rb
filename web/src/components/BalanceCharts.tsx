import { useState } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { BalanceTimelinePointDto } from "@/types/generated/BalanceTimelinePointDto";
import type { MonthlyAnalysisBucketDto } from "@/types/generated/MonthlyAnalysisBucketDto";

export type BalancePreset = "from_now" | "around_now" | "until_now";
export type BalanceRange = "3m" | "6m" | "1y" | "all";

export interface MonthlyExtremePoint {
  raw_month_year: number;
  label: string;
  highCents: number;
  lowCents: number;
}

export function currentYearMonthNumber(refDate = new Date()): number {
  return refDate.getFullYear() * 100 + (refDate.getMonth() + 1);
}

function addMonthsToYm(ym: number, deltaMonths: number): number {
  const year = Math.floor(ym / 100);
  const month = ym % 100;
  const date = new Date(year, month - 1 + deltaMonths, 1);
  return date.getFullYear() * 100 + (date.getMonth() + 1);
}

export function shiftMonthString(ymStr: string, deltaMonths: number): string {
  const parts = ymStr.split("-").map(Number);
  const year = parts[0] || new Date().getFullYear();
  const month = parts[1] || new Date().getMonth() + 1;
  const d = new Date(year, month - 1 + deltaMonths, 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
}

export function filterBalancePoints(
  points: BalanceTimelinePointDto[],
  preset: BalancePreset,
  range: BalanceRange,
  nowYm = currentYearMonthNumber(),
): BalanceTimelinePointDto[] {
  const sorted = [...points].sort(
    (a, b) => a.raw_month_year - b.raw_month_year || a.x - b.x,
  );
  if (sorted.length === 0) return [];

  if (range === "all") {
    if (preset === "from_now") {
      return sorted.filter((p) => p.raw_month_year >= nowYm);
    }
    if (preset === "until_now") {
      return sorted.filter((p) => p.raw_month_year <= nowYm);
    }
    return sorted;
  }

  const months = range === "3m" ? 3 : range === "6m" ? 6 : 12;
  let startYm = nowYm;
  let endYm = nowYm;

  if (preset === "from_now") {
    endYm = addMonthsToYm(nowYm, months - 1);
  } else if (preset === "until_now") {
    startYm = addMonthsToYm(nowYm, -(months - 1));
  } else {
    const before = Math.floor(months / 2);
    const after = months - before - 1;
    startYm = addMonthsToYm(nowYm, -before);
    endYm = addMonthsToYm(nowYm, after);
  }

  return sorted.filter(
    (p) => p.raw_month_year >= startYm && p.raw_month_year <= endYm,
  );
}

export function computeMonthlyExtremes(
  points: BalanceTimelinePointDto[],
): MonthlyExtremePoint[] {
  const grouped = new Map<
    number,
    { label: string; values: number[] }
  >();

  for (const pt of points) {
    const entry = grouped.get(pt.raw_month_year);
    if (entry) {
      entry.values.push(pt.balance_cents);
    } else {
      grouped.set(pt.raw_month_year, {
        label: pt.label,
        values: [pt.balance_cents],
      });
    }
  }

  return Array.from(grouped.entries())
    .sort(([a], [b]) => a - b)
    .map(([ym, group]) => ({
      raw_month_year: ym,
      label: group.label,
      highCents: Math.max(...group.values),
      lowCents: Math.min(...group.values),
    }));
}

export function BalanceTrendSvgChart({
  points,
  currentMonthYear,
  intlLocale,
  emptyLabel,
}: {
  points: BalanceTimelinePointDto[];
  currentMonthYear: number | null;
  intlLocale: "en-US" | "pt-BR";
  emptyLabel: string;
}) {
  if (points.length === 0) {
    return (
      <div className="flex h-56 items-center justify-center rounded-xl border border-dashed border-border text-sm text-muted-foreground">
        {emptyLabel}
      </div>
    );
  }

  const width = 1200;
  const height = 220;
  const padX = 24;
  const padY = 20;
  const vals = points.map((p) => p.balance_cents);
  const minV = Math.min(...vals);
  const maxV = Math.max(...vals);
  const span = Math.max(maxV - minV, 1);

  const coords = points.map((p, i) => {
    const x =
      points.length === 1
        ? width / 2
        : padX + (i / (points.length - 1)) * (width - padX * 2);
    const y =
      height - padY - ((p.balance_cents - minV) / span) * (height - padY * 2);
    return { x, y, point: p };
  });

  const linePath = coords.map((c) => `${c.x},${c.y}`).join(" ");
  const areaPath = `${coords[0].x},${height - padY} ${linePath} ${coords[coords.length - 1].x},${height - padY}`;

  return (
    <div className="space-y-2 rounded-2xl border border-border bg-card p-3">
      <svg
        role="img"
        aria-label="Balance trend chart"
        viewBox={`0 0 ${width} ${height}`}
        className="h-56 w-full overflow-visible"
      >
        <line
          x1={padX}
          y1={height - padY}
          x2={width - padX}
          y2={height - padY}
          stroke="currentColor"
          strokeOpacity="0.15"
        />
        <polygon points={areaPath} fill="rgba(15, 118, 110, 0.16)" />
        <polyline
          fill="none"
          stroke="#0f766e"
          strokeWidth="3"
          strokeLinejoin="round"
          strokeLinecap="round"
          points={linePath}
        />
        {coords.map((c) => {
          const isCurrent =
            currentMonthYear !== null &&
            c.point.raw_month_year === currentMonthYear;
          return (
            <circle
              key={`${c.point.x}-${c.point.raw_month_year}`}
              cx={c.x}
              cy={c.y}
              r={isCurrent ? 5 : 2.5}
              fill={isCurrent ? "#2563eb" : "#0f766e"}
              stroke={isCurrent ? "#ffffff" : "none"}
              strokeWidth={isCurrent ? 2 : 0}
            >
              <title>{`${c.point.label}: ${formatCents(c.point.balance_cents, intlLocale)}`}</title>
            </circle>
          );
        })}
      </svg>
      <div className="flex justify-between px-2 text-[11px] font-medium text-muted-foreground">
        <span>{points[0].label}</span>
        {points.length > 2 && (
          <span>{points[Math.floor(points.length / 2)].label}</span>
        )}
        <span>{points[points.length - 1].label}</span>
      </div>
    </div>
  );
}

export function BalanceExtremesSvgChart({
  extremes,
  intlLocale,
  highLabel,
  lowLabel,
}: {
  extremes: MonthlyExtremePoint[];
  intlLocale: "en-US" | "pt-BR";
  highLabel: string;
  lowLabel: string;
}) {
  if (extremes.length === 0) {
    return null;
  }

  const width = 1200;
  const height = 180;
  const padX = 24;
  const padY = 18;
  const allVals = extremes.flatMap((e) => [e.highCents, e.lowCents]);
  const minV = Math.min(...allVals);
  const maxV = Math.max(...allVals);
  const span = Math.max(maxV - minV, 1);

  const coords = extremes.map((e, i) => {
    const x =
      extremes.length === 1
        ? width / 2
        : padX + (i / (extremes.length - 1)) * (width - padX * 2);
    const highY =
      height - padY - ((e.highCents - minV) / span) * (height - padY * 2);
    const lowY =
      height - padY - ((e.lowCents - minV) / span) * (height - padY * 2);
    return { x, highY, lowY, item: e };
  });

  return (
    <div className="space-y-2 rounded-2xl border border-border bg-card p-3">
      <svg
        role="img"
        aria-label="Monthly balance extremes chart"
        viewBox={`0 0 ${width} ${height}`}
        className="h-44 w-full overflow-visible"
      >
        {coords.map((c) => (
          <line
            key={`bar-${c.item.raw_month_year}`}
            x1={c.x}
            y1={c.highY}
            x2={c.x}
            y2={c.lowY}
            stroke="rgba(120, 113, 108, 0.35)"
            strokeWidth="2"
          />
        ))}
        <polyline
          fill="none"
          stroke="#0f766e"
          strokeWidth="2.5"
          points={coords.map((c) => `${c.x},${c.highY}`).join(" ")}
        />
        <polyline
          fill="none"
          stroke="#dc2626"
          strokeWidth="2.5"
          points={coords.map((c) => `${c.x},${c.lowY}`).join(" ")}
        />
        {coords.map((c) => (
          <g key={`dots-${c.item.raw_month_year}`}>
            <circle cx={c.x} cy={c.highY} r="3.5" fill="#0f766e">
              <title>{`${c.item.label} (${highLabel}): ${formatCents(c.item.highCents, intlLocale)}`}</title>
            </circle>
            <circle cx={c.x} cy={c.lowY} r="3.5" fill="#dc2626">
              <title>{`${c.item.label} (${lowLabel}): ${formatCents(c.item.lowCents, intlLocale)}`}</title>
            </circle>
          </g>
        ))}
      </svg>
      <div className="flex items-center justify-center gap-4 text-xs text-muted-foreground">
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-teal-700" />
          {highLabel}
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-red-600" />
          {lowLabel}
        </span>
      </div>
    </div>
  );
}

export function BreakdownBarsCard({
  title,
  buckets,
  intlLocale,
  barColorClass,
}: {
  title: string;
  buckets: MonthlyAnalysisBucketDto[];
  intlLocale: "en-US" | "pt-BR";
  barColorClass: string;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const [hiddenKeys, setHiddenKeys] = useState<string[]>([]);

  const visibleBuckets = buckets.filter((b) => !hiddenKeys.includes(b.key));
  const totalSelected = visibleBuckets.reduce((acc, b) => acc + b.amount, 0);

  return (
    <div className="space-y-3 rounded-xl border border-border bg-card p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-xs font-black uppercase tracking-[0.16em] text-muted-foreground">
          {title}
        </h3>
        {buckets.length > 0 && (
          <div className="flex items-center gap-2 text-xs">
            <button
              type="button"
              onClick={() => setHiddenKeys([])}
              className="font-medium text-sky-600 hover:underline dark:text-sky-400"
            >
              {t.selectAllLabel}
            </button>
            <button
              type="button"
              onClick={() => setHiddenKeys(buckets.map((b) => b.key))}
              className="font-medium text-muted-foreground hover:underline"
            >
              {t.unselectAllLabel}
            </button>
          </div>
        )}
      </div>

      {buckets.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {buckets.map((bucket) => {
            const active = !hiddenKeys.includes(bucket.key);
            return (
              <button
                key={`pill-${bucket.key}`}
                type="button"
                aria-pressed={active}
                onClick={() =>
                  setHiddenKeys((prev) =>
                    prev.includes(bucket.key)
                      ? prev.filter((k) => k !== bucket.key)
                      : [...prev, bucket.key],
                  )
                }
                className={`rounded-full border px-2.5 py-0.5 text-xs font-medium transition-colors ${
                  active
                    ? "border-sky-600 bg-sky-600/15 text-sky-900 dark:text-sky-100"
                    : "border-border text-muted-foreground opacity-60"
                }`}
              >
                {bucket.label}
              </button>
            );
          })}
        </div>
      )}

      <ul className="space-y-2.5">
        {visibleBuckets.map((bucket) => {
          const pct =
            totalSelected > 0
              ? Math.round((bucket.amount / totalSelected) * 100)
              : 0;
          return (
            <li key={bucket.key} className="space-y-1 text-sm">
              <div className="flex items-center justify-between gap-2">
                <span className="font-medium">{bucket.label}</span>
                <span className="font-mono text-xs">
                  {formatCents(bucket.amount, intlLocale)} ({pct}%)
                </span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-muted">
                <div
                  className={`h-full rounded-full ${barColorClass}`}
                  style={{ width: `${Math.max(pct, 2)}%` }}
                />
              </div>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
