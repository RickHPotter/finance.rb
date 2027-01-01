import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { useState } from "react";
import {
  BalanceExtremesSvgChart,
  BalanceTrendSvgChart,
  BreakdownBarsCard,
  computeMonthlyExtremes,
  filterBalancePoints,
  shiftMonthString,
  type BalancePreset,
  type BalanceRange,
} from "@/components/BalanceCharts";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { fetchBalanceOverview, fetchMonthlyAnalysis } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

type BalanceTab = "overview" | "monthly_analysis";

function defaultMonthString(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

function valueToneClass(cents: number): string {
  if (cents > 0) return "text-emerald-700 dark:text-emerald-400";
  if (cents < 0) return "text-red-700 dark:text-red-400";
  return "text-foreground";
}

export function MonthlyAnalysisPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const initialTab: BalanceTab =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("tab") === "monthly_analysis"
      ? "monthly_analysis"
      : "overview";

  const [tab, setTab] = useState<BalanceTab>(initialTab);
  const [preset, setPreset] = useState<BalancePreset>("from_now");
  const [range, setRange] = useState<BalanceRange>("1y");
  const [month, setMonth] = useState(defaultMonthString);

  const overviewQuery = useQuery({
    queryKey: ["balances_overview"],
    queryFn: fetchBalanceOverview,
  });

  const analysisQuery = useQuery({
    queryKey: ["monthly_analysis", month],
    queryFn: () => fetchMonthlyAnalysis(month),
  });

  const rawPoints = Array.isArray(overviewQuery.data?.points)
    ? overviewQuery.data.points
    : [];
  const filteredPoints = filterBalancePoints(rawPoints, preset, range);
  const displayPoints =
    filteredPoints.length > 0 ? filteredPoints : rawPoints;
  const highCents =
    displayPoints.length > 0
      ? Math.max(...displayPoints.map((p) => p.balance_cents))
      : 0;
  const lowCents =
    displayPoints.length > 0
      ? Math.min(...displayPoints.map((p) => p.balance_cents))
      : 0;
  const currentCents = overviewQuery.data?.current_cents ?? 0;
  const extremes = computeMonthlyExtremes(displayPoints);

  const data = analysisQuery.data;

  return (
    <div className="w-full space-y-5">
      <div
        role="tablist"
        aria-label={t.subBalance}
        className="flex gap-2 overflow-x-auto border-b border-border pb-3"
      >
        <button
          type="button"
          role="tab"
          aria-selected={tab === "overview"}
          onClick={() => setTab("overview")}
          className={`shrink-0 rounded-full px-4 py-1.5 text-sm font-semibold transition-colors ${
            tab === "overview"
              ? "bg-sky-600 text-white"
              : "bg-muted text-muted-foreground hover:text-foreground"
          }`}
        >
          {t.balanceOverviewTab}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "monthly_analysis"}
          onClick={() => setTab("monthly_analysis")}
          className={`shrink-0 rounded-full px-4 py-1.5 text-sm font-semibold transition-colors ${
            tab === "monthly_analysis"
              ? "bg-sky-600 text-white"
              : "bg-muted text-muted-foreground hover:text-foreground"
          }`}
        >
          {t.monthlyAnalysisTab}
        </button>
      </div>

      {tab === "overview" && (
        <section className="space-y-5" role="tabpanel" aria-label={t.balanceOverviewTab}>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div className="flex items-baseline justify-between gap-2 rounded-xl border border-border bg-card px-4 py-2.5 shadow-2xs">
              <span className="text-[11px] font-semibold uppercase tracking-[0.18em] text-muted-foreground">
                {t.lowLabel}
              </span>
              <span className={`font-mono text-base font-bold ${valueToneClass(lowCents)}`}>
                {formatCents(lowCents, intlLocale)}
              </span>
            </div>
            <div className="flex items-baseline justify-between gap-2 rounded-xl border border-border bg-card px-4 py-2.5 shadow-2xs">
              <span className="text-[11px] font-semibold uppercase tracking-[0.18em] text-muted-foreground">
                {t.currentLabel}
              </span>
              <span className={`font-mono text-base font-bold ${valueToneClass(currentCents)}`}>
                {formatCents(currentCents, intlLocale)}
              </span>
            </div>
            <div className="flex items-baseline justify-between gap-2 rounded-xl border border-border bg-card px-4 py-2.5 shadow-2xs">
              <span className="text-[11px] font-semibold uppercase tracking-[0.18em] text-muted-foreground">
                {t.highLabel}
              </span>
              <span className={`font-mono text-base font-bold ${valueToneClass(highCents)}`}>
                {formatCents(highCents, intlLocale)}
              </span>
            </div>
          </div>

          <Card>
            <CardHeader className="pb-3">
              <CardTitle className="text-base">{t.balanceTrendTitle}</CardTitle>
              <p className="text-xs text-muted-foreground">{t.balanceTrendSubtitle}</p>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex flex-wrap items-center gap-2">
                {(
                  [
                    ["from_now", t.presetFromNow],
                    ["around_now", t.presetAroundNow],
                    ["until_now", t.presetUntilNow],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    type="button"
                    aria-pressed={preset === key}
                    onClick={() => setPreset(key)}
                    className={`inline-flex items-center rounded-full border px-3 py-1 text-[10px] font-semibold uppercase tracking-[0.16em] transition ${
                      preset === key
                        ? "border-sky-700 bg-sky-700 text-white"
                        : "border-border bg-background text-muted-foreground"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {(
                  [
                    ["3m", t.range3m],
                    ["6m", t.range6m],
                    ["1y", t.range1y],
                    ["all", t.allMonths],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    type="button"
                    aria-pressed={range === key}
                    onClick={() => setRange(key)}
                    className={`inline-flex items-center rounded-full border px-3 py-1 text-[10px] font-semibold uppercase tracking-[0.16em] transition ${
                      range === key
                        ? "border-stone-900 bg-stone-900 text-white dark:border-slate-100 dark:bg-slate-100 dark:text-slate-950"
                        : "border-border bg-background text-muted-foreground"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              <BalanceTrendSvgChart
                points={displayPoints}
                currentMonthYear={overviewQuery.data?.current_month_year ?? null}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />

              <div className="pt-2">
                <p className="text-[11px] font-semibold uppercase tracking-[0.18em] text-muted-foreground">
                  {t.balanceExtremesTitle}
                </p>
                <p className="mb-2 text-xs text-muted-foreground">
                  {t.balanceExtremesSubtitle}
                </p>
                <BalanceExtremesSvgChart
                  extremes={extremes}
                  intlLocale={intlLocale}
                  highLabel={t.highLabel}
                  lowLabel={t.lowLabel}
                />
              </div>
            </CardContent>
          </Card>
        </section>
      )}

      {tab === "monthly_analysis" && (
        <section
          className="space-y-6"
          role="tabpanel"
          aria-label={t.monthlyAnalysisTab}
        >
          <Card>
            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
              <CardTitle>{t.analysisTitle}</CardTitle>
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  aria-label={t.previousMonthLabel}
                  onClick={() => setMonth((m) => shiftMonthString(m, -1))}
                >
                  <ChevronLeft className="h-4 w-4" />
                </Button>
                <div className="flex items-center gap-2">
                  <Label htmlFor="ma-month" className="sr-only">
                    {t.dateLabel}
                  </Label>
                  <Input
                    id="ma-month"
                    type="month"
                    className="w-44"
                    value={month}
                    onChange={(e) => setMonth(e.target.value)}
                  />
                </div>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  aria-label={t.nextMonthLabel}
                  onClick={() => setMonth((m) => shiftMonthString(m, 1))}
                >
                  <ChevronRight className="h-4 w-4" />
                </Button>
              </div>
            </CardHeader>

            <CardContent className="space-y-6">
              {data && (
                <>
                  <div className="grid gap-4 sm:grid-cols-3">
                    <div className="rounded-xl border border-border p-4">
                      <div className="text-xs text-muted-foreground">
                        {t.incomeLabel}
                      </div>
                      <div className="font-mono text-xl font-semibold text-emerald-700 dark:text-emerald-400">
                        {formatCents(data.income.total, intlLocale)}
                      </div>
                    </div>
                    <div className="rounded-xl border border-border p-4">
                      <div className="text-xs text-muted-foreground">
                        {t.outcomeLabel}
                      </div>
                      <div className="font-mono text-xl font-semibold text-red-700 dark:text-red-400">
                        {formatCents(data.outcome.total, intlLocale)}
                      </div>
                    </div>
                    <div className="rounded-xl border border-border p-4">
                      <div className="text-xs text-muted-foreground">{t.netLabel}</div>
                      <div
                        className={`font-mono text-xl font-semibold ${valueToneClass(data.net)}`}
                      >
                        {formatCents(data.net, intlLocale)}
                      </div>
                    </div>
                  </div>

                  <div className="grid gap-4 md:grid-cols-2">
                    <BreakdownBarsCard
                      title={`${t.incomeLabel} · ${t.categoriesBreakdownLabel}`}
                      buckets={data.income.categories}
                      intlLocale={intlLocale}
                      barColorClass="bg-emerald-600"
                    />
                    <BreakdownBarsCard
                      title={`${t.outcomeLabel} · ${t.categoriesBreakdownLabel}`}
                      buckets={data.outcome.categories}
                      intlLocale={intlLocale}
                      barColorClass="bg-rose-600"
                    />
                    {data.income.entities.length > 0 && (
                      <BreakdownBarsCard
                        title={`${t.incomeLabel} · ${t.entitiesBreakdownLabel}`}
                        buckets={data.income.entities}
                        intlLocale={intlLocale}
                        barColorClass="bg-sky-600"
                      />
                    )}
                    {data.outcome.entities.length > 0 && (
                      <BreakdownBarsCard
                        title={`${t.outcomeLabel} · ${t.entitiesBreakdownLabel}`}
                        buckets={data.outcome.entities}
                        intlLocale={intlLocale}
                        barColorClass="bg-amber-600"
                      />
                    )}
                  </div>
                </>
              )}
            </CardContent>
          </Card>
        </section>
      )}
    </div>
  );
}
