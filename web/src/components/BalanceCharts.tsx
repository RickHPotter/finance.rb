import {
  CategoryScale,
  Chart,
  Filler,
  Legend,
  LinearScale,
  LineController,
  LineElement,
  PointElement,
  Tooltip,
  type Plugin,
} from "chart.js";
import { useEffect, useRef, useState } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { BalanceTimelinePointDto } from "@/types/generated/BalanceTimelinePointDto";
import type { MonthlyAnalysisBucketDto } from "@/types/generated/MonthlyAnalysisBucketDto";

Chart.register(
  LineController,
  LineElement,
  PointElement,
  LinearScale,
  CategoryScale,
  Tooltip,
  Legend,
  Filler,
);

const monthlyRangeConnectorPlugin: Plugin<"line"> = {
  id: "monthlyRangeConnector",
  afterDatasetsDraw(chart) {
    const highMeta = chart.getDatasetMeta(0);
    const lowMeta = chart.getDatasetMeta(1);
    if (!highMeta?.data?.length || !lowMeta?.data?.length) return;

    const { ctx } = chart;
    ctx.save();
    ctx.strokeStyle = "rgba(120, 113, 108, 0.35)";
    ctx.lineWidth = 2;

    highMeta.data.forEach((highPoint, index) => {
      const lowPoint = lowMeta.data[index];
      if (!highPoint || !lowPoint) return;

      ctx.beginPath();
      ctx.moveTo(highPoint.x, highPoint.y);
      ctx.lineTo(lowPoint.x, lowPoint.y);
      ctx.stroke();
    });

    ctx.restore();
  },
};

function formatShortCurrency(cents: number, intlLocale: "en-US" | "pt-BR"): string {
  const units = cents / 100;
  const abs = Math.abs(units);
  if (abs >= 1000) {
    const k = units / 1000;
    const formatted = Math.abs(k) >= 10 ? k.toFixed(0) : k.toFixed(1).replace(/\.0$/, "");
    return `R$${formatted}k`;
  }
  return formatCents(cents, intlLocale);
}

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
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const chartRef = useRef<Chart | null>(null);

  useEffect(() => {
    chartRef.current?.destroy();
    chartRef.current = null;
    if (points.length === 0) return;
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;

    const labels = points.map((p) => p.label);
    const values = points.map((p) => p.balance_cents);
    const currentIndex = points.findIndex(
      (p) => currentMonthYear !== null && p.raw_month_year === currentMonthYear,
    );

    chartRef.current = new Chart(ctx, {
      type: "line",
      data: {
        labels,
        datasets: [
          {
            data: values,
            borderColor: "#0f766e",
            backgroundColor: "rgba(15, 118, 110, 0.15)",
            fill: true,
            tension: 0.35,
            pointRadius: points.map((_, idx) => (idx === currentIndex ? 4 : 0)),
            pointHoverRadius: points.map((_, idx) => (idx === currentIndex ? 6 : 4)),
            pointHitRadius: 20,
            pointBackgroundColor: points.map((_, idx) =>
              idx === currentIndex ? "#2563eb" : "#0f766e",
            ),
            pointBorderColor: points.map((_, idx) =>
              idx === currentIndex ? "#ffffff" : "#0f766e",
            ),
            pointBorderWidth: points.map((_, idx) => (idx === currentIndex ? 2 : 0)),
            borderWidth: 3,
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        interaction: { mode: "index", intersect: false },
        plugins: {
          legend: { display: false },
          tooltip: {
            displayColors: false,
            callbacks: {
              label: (context) => formatCents(Number(context.parsed.y ?? 0), intlLocale),
            },
          },
        },
        scales: {
          x: {
            ticks: {
              color: "#57534e",
              maxRotation: 0,
              autoSkip: true,
              maxTicksLimit: 8,
            },
            grid: { display: false },
          },
          y: {
            ticks: {
              color: "#57534e",
              callback: (value) => formatShortCurrency(Number(value), intlLocale),
            },
            grid: { color: "rgba(120, 113, 108, 0.12)" },
          },
        },
      },
    });

    return () => {
      chartRef.current?.destroy();
      chartRef.current = null;
    };
  }, [points, currentMonthYear, intlLocale]);

  if (points.length === 0) {
    return (
      <div className="flex h-56 items-center justify-center rounded-xl border border-dashed border-border text-sm text-muted-foreground">
        {emptyLabel}
      </div>
    );
  }

  return (
    <div className="h-64 w-full rounded-2xl border border-border bg-card p-3">
      <canvas ref={canvasRef} role="img" aria-label="Balance trend chart" />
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
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const chartRef = useRef<Chart | null>(null);

  useEffect(() => {
    chartRef.current?.destroy();
    chartRef.current = null;
    if (extremes.length === 0) return;
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;

    chartRef.current = new Chart(ctx, {
      type: "line",
      plugins: [monthlyRangeConnectorPlugin],
      data: {
        labels: extremes.map((e) => e.label),
        datasets: [
          {
            label: highLabel,
            data: extremes.map((e) => e.highCents),
            borderColor: "#0f766e",
            backgroundColor: "rgba(15, 118, 110, 0.12)",
            tension: 0.35,
            pointRadius: 4,
            pointHoverRadius: 6,
            pointHitRadius: 20,
            pointBackgroundColor: "#0f766e",
            borderWidth: 3,
            fill: false,
          },
          {
            label: lowLabel,
            data: extremes.map((e) => e.lowCents),
            borderColor: "#dc2626",
            backgroundColor: "rgba(220, 38, 38, 0.12)",
            tension: 0.35,
            pointRadius: 4,
            pointHoverRadius: 6,
            pointHitRadius: 20,
            pointBackgroundColor: "#dc2626",
            borderWidth: 3,
            fill: false,
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        interaction: { mode: "index", intersect: false },
        plugins: {
          legend: {
            display: true,
            position: "bottom",
            labels: {
              usePointStyle: true,
              boxWidth: 10,
              color: "#57534e",
            },
          },
          tooltip: {
            displayColors: true,
            callbacks: {
              label: (context) =>
                `${context.dataset.label}: ${formatCents(Number(context.parsed.y ?? 0), intlLocale)}`,
            },
          },
        },
        scales: {
          x: {
            ticks: {
              color: "#57534e",
              maxRotation: 0,
              autoSkip: true,
              maxTicksLimit: 8,
            },
            grid: { display: false },
          },
          y: {
            ticks: {
              color: "#57534e",
              callback: (value) => formatShortCurrency(Number(value), intlLocale),
            },
            grid: { color: "rgba(120, 113, 108, 0.12)" },
          },
        },
      },
    });

    return () => {
      chartRef.current?.destroy();
      chartRef.current = null;
    };
  }, [extremes, intlLocale, highLabel, lowLabel]);

  if (extremes.length === 0) {
    return null;
  }

  return (
    <div className="h-56 w-full rounded-2xl border border-border bg-card p-3">
      <canvas ref={canvasRef} role="img" aria-label="Monthly balance extremes chart" />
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
