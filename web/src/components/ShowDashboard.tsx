import {
  ArcElement,
  BarController,
  BarElement,
  CategoryScale,
  Chart,
  DoughnutController,
  Legend,
  LinearScale,
  LineController,
  LineElement,
  PointElement,
  Tooltip,
} from "chart.js";
import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  FileText,
  Minus,
  Paperclip,
  Plus,
  User,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { EntityAvatar } from "@/components/EntityAvatar";
import { SafeLink } from "@/components/ScreenChrome";
import { Button } from "@/components/ui/button";
import { fetchAttachmentBlob } from "@/lib/api";
import { translateCategoryName, type Locale } from "@/lib/i18n";
import { formatCents, formatShorterDate } from "@/lib/money";
import type { AttachmentDto } from "@/types/generated/AttachmentDto";
import type { CardInstallmentIndexItemDto } from "@/types/generated/CardInstallmentIndexItemDto";
import type { CashInstallmentIndexItemDto } from "@/types/generated/CashInstallmentIndexItemDto";
import type { LineItemDto } from "@/types/generated/LineItemDto";
import type { ReferenceDto } from "@/types/generated/ReferenceDto";

Chart.register(
  BarController,
  BarElement,
  DoughnutController,
  ArcElement,
  LineController,
  LineElement,
  PointElement,
  CategoryScale,
  LinearScale,
  Tooltip,
  Legend,
);

const PIE_PALETTE = [
  "#0ea5e9",
  "#10b981",
  "#f59e0b",
  "#ef4444",
  "#8b5cf6",
  "#ec4899",
  "#14b8a6",
  "#f97316",
  "#6366f1",
  "#84cc16",
];

export interface BreakdownEntry {
  id: number | string;
  label: string;
  href?: string;
  totalCents: number;
  count: number;
  colour?: string | null;
  textColour?: string | null;
  avatarName?: string | null;
  avatarAttachmentId?: number | null;
}

export function ShowDashboardShell({
  title,
  leading,
  badges,
  actions,
  children,
}: {
  title: string;
  leading?: ReactNode;
  badges?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="min-h-[calc(100svh-12rem)] rounded-2xl border border-border bg-card p-3 shadow-xs sm:rounded-3xl sm:p-6">
      <div className="flex flex-col gap-5 border-b border-border pb-5 lg:flex-row lg:items-start lg:justify-between">
        <div className="min-w-0 text-left">
          <div className="flex items-center gap-3">
            {leading}
            <h1 className="truncate text-2xl font-black tracking-tight text-foreground sm:text-4xl">
              {title}
            </h1>
          </div>
          {badges && <div className="mt-3 flex flex-wrap items-center gap-2">{badges}</div>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2 lg:justify-end">{actions}</div>}
      </div>
      <div className="mt-6 space-y-4">{children}</div>
    </div>
  );
}

export function ShowSectionCard({
  id,
  title,
  defaultOpen = true,
  children,
}: {
  id?: string;
  title: string;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);

  return (
    <section
      id={id}
      className="rounded-2xl border border-border bg-muted/25 p-3 sm:rounded-3xl sm:p-4"
    >
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((prev) => !prev)}
        className="flex w-full items-center justify-between gap-3 text-left"
      >
        <h2 className="text-xs font-black uppercase tracking-[0.2em] text-muted-foreground">
          {title}
        </h2>
        <span className="inline-flex size-6 items-center justify-center rounded-md text-muted-foreground hover:bg-muted">
          {open ? <Minus className="h-4 w-4" /> : <Plus className="h-4 w-4" />}
        </span>
      </button>
      {open && <div className="mt-4">{children}</div>}
    </section>
  );
}

export function ShowStatCard({
  label,
  value,
  emphasis = false,
  tone = "default",
}: {
  label: string;
  value: ReactNode;
  emphasis?: boolean;
  tone?: "default" | "positive" | "negative";
}) {
  const toneClass =
    tone === "positive"
      ? "text-emerald-600 dark:text-emerald-400"
      : tone === "negative"
        ? "text-rose-600 dark:text-rose-400"
        : "text-foreground";

  return (
    <div className="rounded-2xl border border-border bg-card px-4 py-3">
      <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
        {label}
      </p>
      <p
        className={`${emphasis ? "text-xl sm:text-2xl" : "text-base sm:text-lg"} mt-2 font-bold ${toneClass}`}
      >
        {value}
      </p>
    </div>
  );
}

interface MovementPoint {
  year: number;
  month: number;
  price: number;
  paid: boolean;
  source: "cash" | "card";
}

export function MonthlyTrendSection({
  cashRows,
  cardRows,
  intlLocale,
  isPt,
  emptyLabel,
}: {
  cashRows?: CashInstallmentIndexItemDto[];
  cardRows?: CardInstallmentIndexItemDto[];
  intlLocale: "en-US" | "pt-BR";
  isPt: boolean;
  emptyLabel: string;
}) {
  const hasCash = Boolean(cashRows);
  const hasCard = Boolean(cardRows);
  const [sourceFilter, setSourceFilter] = useState<"all" | "cash" | "card">("all");
  const [selectedYear, setSelectedYear] = useState<number | "all">("all");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const allPoints = useMemo<MovementPoint[]>(() => {
    const out: MovementPoint[] = [];
    for (const item of cashRows ?? []) {
      out.push({
        year: item.year,
        month: item.month,
        price: item.price,
        paid: item.paid,
        source: "cash",
      });
    }
    for (const item of cardRows ?? []) {
      out.push({
        year: item.year,
        month: item.month,
        price: item.price,
        paid: item.paid,
        source: "card",
      });
    }
    return out;
  }, [cashRows, cardRows]);

  const years = useMemo(() => {
    const set = new Set<number>();
    for (const pt of allPoints) set.add(pt.year);
    return Array.from(set).sort((a, b) => a - b);
  }, [allPoints]);

  const filteredPoints = useMemo(
    () =>
      allPoints.filter((pt) => {
        if (sourceFilter !== "all" && pt.source !== sourceFilter) return false;
        if (selectedYear !== "all" && pt.year !== selectedYear) return false;
        return true;
      }),
    [allPoints, sourceFilter, selectedYear],
  );

  const { monthlyBuckets, incomeCents, outcomeCents, netCents, paidCount } = useMemo(() => {
    const map = new Map<number, { label: string; income: number; outcome: number; net: number }>();
    let inc = 0;
    let out = 0;
    let paid = 0;
    for (const pt of filteredPoints) {
      if (pt.price >= 0) inc += pt.price;
      else out += pt.price;
      if (pt.paid) paid += 1;

      const key = pt.year * 100 + pt.month;
      const existing = map.get(key) ?? {
        label: `${String(pt.month).padStart(2, "0")}/${pt.year}`,
        income: 0,
        outcome: 0,
        net: 0,
      };
      if (pt.price >= 0) existing.income += pt.price;
      else existing.outcome += Math.abs(pt.price);
      existing.net += pt.price;
      map.set(key, existing);
    }
    const sorted = Array.from(map.entries())
      .sort(([a], [b]) => a - b)
      .map(([, v]) => v);
    return {
      monthlyBuckets: sorted,
      incomeCents: inc,
      outcomeCents: out,
      netCents: inc + out,
      paidCount: paid,
    };
  }, [filteredPoints]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || monthlyBuckets.length === 0) return;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = canvas.getContext("2d");
    } catch {
      ctx = null;
    }
    if (!ctx) return;

    let chart: Chart | null = null;
    try {
      chart = new Chart(ctx, {
        type: "bar",
        data: {
          labels: monthlyBuckets.map((b) => b.label),
          datasets: [
            {
              type: "bar",
              label: isPt ? "Entradas" : "Income",
              data: monthlyBuckets.map((b) => b.income / 100),
              backgroundColor: "rgba(16, 185, 129, 0.72)",
              borderRadius: 4,
            },
            {
              type: "bar",
              label: isPt ? "Saídas" : "Outcome",
              data: monthlyBuckets.map((b) => b.outcome / 100),
              backgroundColor: "rgba(239, 68, 68, 0.72)",
              borderRadius: 4,
            },
            {
              type: "line",
              label: isPt ? "Líquido" : "Net",
              data: monthlyBuckets.map((b) => b.net / 100),
              borderColor: "#0ea5e9",
              backgroundColor: "#0ea5e9",
              tension: 0.25,
              pointRadius: 3,
            },
          ],
        },
        options: {
          responsive: true,
          maintainAspectRatio: false,
          plugins: {
            legend: { position: "bottom" },
          },
          scales: {
            y: {
              ticks: {
                callback: (v) =>
                  formatCents(Math.round(Number(v) * 100), intlLocale),
              },
            },
          },
        },
      });
    } catch {
      chart = null;
    }
    return () => {
      chart?.destroy();
    };
  }, [monthlyBuckets, intlLocale, isPt]);

  if (allPoints.length === 0) {
    return <p className="py-4 text-center text-sm text-muted-foreground">{emptyLabel}</p>;
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        {hasCash && hasCard ? (
          <div className="inline-flex rounded-lg border border-border bg-background p-0.5 text-xs">
            {(["all", "cash", "card"] as const).map((src) => (
              <button
                key={src}
                type="button"
                onClick={() => setSourceFilter(src)}
                className={`rounded-md px-2.5 py-1 font-medium transition-colors ${
                  sourceFilter === src
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                {src === "all"
                  ? isPt
                    ? "Todos"
                    : "All"
                  : src === "cash"
                    ? isPt
                      ? "Caixa"
                      : "Cash"
                    : isPt
                      ? "Cartão"
                      : "Card"}
              </button>
            ))}
          </div>
        ) : (
          <div />
        )}

        {years.length > 1 && (
          <div className="flex flex-wrap items-center gap-1 text-xs">
            <button
              type="button"
              onClick={() => setSelectedYear("all")}
              className={`rounded-md border px-2 py-1 font-medium ${
                selectedYear === "all"
                  ? "border-primary bg-primary text-primary-foreground"
                  : "border-border bg-background text-muted-foreground hover:text-foreground"
              }`}
            >
              {isPt ? "Todos" : "All"}
            </button>
            {years.map((y) => (
              <button
                key={y}
                type="button"
                onClick={() => setSelectedYear(y)}
                className={`rounded-md border px-2 py-1 font-mono font-medium ${
                  selectedYear === y
                    ? "border-primary bg-primary text-primary-foreground"
                    : "border-border bg-background text-muted-foreground hover:text-foreground"
                }`}
              >
                {y}
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <ShowStatCard
          label={isPt ? "Líquido" : "Net"}
          value={formatCents(netCents, intlLocale)}
          emphasis
        />
        <ShowStatCard
          label={isPt ? "Entradas" : "Income"}
          value={formatCents(incomeCents, intlLocale)}
          tone="positive"
        />
        <ShowStatCard
          label={isPt ? "Saídas" : "Outcome"}
          value={formatCents(outcomeCents, intlLocale)}
          tone="negative"
        />
        <ShowStatCard
          label={isPt ? "Pagas / Total" : "Paid / Total"}
          value={`${paidCount} / ${filteredPoints.length}`}
        />
      </div>

      <div className="h-64 rounded-2xl border border-border bg-card p-3">
        <canvas ref={canvasRef} className="h-full w-full" />
      </div>
    </div>
  );
}

export function AllocationBreakdownGrid({
  entries,
  intlLocale,
  isPt,
  emptyLabel,
}: {
  entries: BreakdownEntry[];
  intlLocale: "en-US" | "pt-BR";
  isPt: boolean;
  emptyLabel: string;
}) {
  if (entries.length === 0) {
    return <p className="py-4 text-center text-sm text-muted-foreground">{emptyLabel}</p>;
  }

  return (
    <div className="grid gap-3 lg:grid-cols-3">
      {entries.map((entry) => {
        const isIncome = entry.totalCents >= 0;
        const chip = (
          <div
            className="inline-flex min-h-10 max-w-full items-center gap-2 rounded-lg border border-border px-2.5 py-1 text-sm font-semibold"
            style={
              entry.colour
                ? {
                    backgroundColor: entry.colour,
                    color: entry.textColour || "#ffffff",
                  }
                : undefined
            }
          >
            {(entry.avatarAttachmentId || entry.avatarName) && (
              <EntityAvatar
                name={entry.label}
                avatarName={entry.avatarName}
                avatarAttachmentId={entry.avatarAttachmentId}
                sizeClass="h-6 w-6"
                iconClass="h-3.5 w-3.5"
                alt=""
              />
            )}
            <span className="truncate">{entry.label}</span>
          </div>
        );

        return (
          <div key={entry.id} className="rounded-2xl border border-border bg-card px-4 py-3">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0 flex-1">
                {entry.href ? (
                  <SafeLink to={entry.href} className="inline-block max-w-full hover:opacity-85">
                    {chip}
                  </SafeLink>
                ) : (
                  chip
                )}
              </div>
              <span
                className={`shrink-0 rounded-full px-2.5 py-1 text-[10px] font-black uppercase tracking-[0.16em] ${
                  isIncome
                    ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                    : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                }`}
              >
                {isIncome ? (isPt ? "Receita" : "Income") : isPt ? "Despesa" : "Expense"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-3 text-xs">
              <div>
                <div className="text-[11px] uppercase tracking-wider text-muted-foreground">
                  {isPt ? "Total" : "Total"}
                </div>
                <div className="mt-0.5 font-mono text-sm font-bold">
                  {formatCents(entry.totalCents, intlLocale)}
                </div>
              </div>
              <div>
                <div className="text-[11px] uppercase tracking-wider text-muted-foreground">
                  {isPt ? "Qtd." : "Count"}
                </div>
                <div className="mt-0.5 font-mono text-sm font-bold">{entry.count}</div>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}

export function PieBreakdownSection({
  entries,
  intlLocale,
  emptyLabel,
}: {
  entries: BreakdownEntry[];
  intlLocale: "en-US" | "pt-BR";
  emptyLabel: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const absTotal = useMemo(
    () => entries.reduce((acc, e) => acc + Math.abs(e.totalCents), 0),
    [entries],
  );

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || entries.length === 0) return;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = canvas.getContext("2d");
    } catch {
      ctx = null;
    }
    if (!ctx) return;

    let chart: Chart | null = null;
    try {
      chart = new Chart(ctx, {
        type: "doughnut",
        data: {
          labels: entries.map((e) => e.label),
          datasets: [
            {
              data: entries.map((e) => Math.abs(e.totalCents) / 100),
              backgroundColor: entries.map(
                (e, idx) => e.colour || PIE_PALETTE[idx % PIE_PALETTE.length],
              ),
              borderWidth: 1,
            },
          ],
        },
        options: {
          responsive: true,
          maintainAspectRatio: false,
          plugins: {
            legend: { display: false },
          },
        },
      });
    } catch {
      chart = null;
    }
    return () => {
      chart?.destroy();
    };
  }, [entries]);

  if (entries.length === 0) {
    return <p className="py-4 text-center text-sm text-muted-foreground">{emptyLabel}</p>;
  }

  return (
    <div className="grid gap-4 xl:grid-cols-[minmax(0,18rem)_1fr] xl:items-start">
      <div className="rounded-2xl border border-border bg-card p-3">
        <div className="h-64">
          <canvas ref={canvasRef} className="h-full w-full" />
        </div>
      </div>

      <div className="grid gap-2 sm:grid-cols-2">
        {entries.map((entry, idx) => {
          const sharePct =
            absTotal > 0 ? Math.round((Math.abs(entry.totalCents) / absTotal) * 100) : 0;
          const swatch = entry.colour || PIE_PALETTE[idx % PIE_PALETTE.length];
          const inner = (
            <div className="flex items-center justify-between gap-3 rounded-xl border border-border bg-card px-3 py-2 text-xs transition-colors hover:bg-muted/40">
              <div className="flex min-w-0 items-center gap-2">
                {entry.avatarAttachmentId || entry.avatarName ? (
                  <EntityAvatar
                    name={entry.label}
                    avatarName={entry.avatarName}
                    avatarAttachmentId={entry.avatarAttachmentId}
                    sizeClass="h-5 w-5"
                    iconClass="h-3 w-3"
                    alt=""
                  />
                ) : (
                  <span
                    className="h-3 w-3 shrink-0 rounded-full border border-black/15"
                    style={{ backgroundColor: swatch }}
                    aria-hidden="true"
                  />
                )}
                <span className="truncate font-semibold text-foreground">{entry.label}</span>
              </div>
              <div className="shrink-0 text-right font-mono">
                <div className="font-bold text-foreground">
                  {formatCents(entry.totalCents, intlLocale)}
                </div>
                <div className="text-[11px] text-muted-foreground">
                  {sharePct}% · {entry.count}
                </div>
              </div>
            </div>
          );

          return entry.href ? (
            <SafeLink key={entry.id} to={entry.href} className="block">
              {inner}
            </SafeLink>
          ) : (
            <div key={entry.id}>{inner}</div>
          );
        })}
      </div>
    </div>
  );
}

export function ReferencesYearCarousel({
  references,
  locale,
  isPt,
  emptyLabel,
}: {
  references: ReferenceDto[];
  locale: string;
  isPt: boolean;
  emptyLabel: string;
}) {
  const years = useMemo(() => {
    const set = new Set<number>();
    for (const r of references) set.add(r.year);
    return Array.from(set).sort((a, b) => a - b);
  }, [references]);

  const currentYear = new Date().getFullYear();
  const defaultYear = years.includes(currentYear) ? currentYear : (years.at(-1) ?? currentYear);
  const [selectedYear, setSelectedYear] = useState<number>(defaultYear);

  useEffect(() => {
    if (years.length > 0 && !years.includes(selectedYear)) {
      setSelectedYear(years.includes(currentYear) ? currentYear : years[years.length - 1]);
    }
  }, [years, selectedYear, currentYear]);

  if (references.length === 0) {
    return <p className="py-4 text-center text-sm text-muted-foreground">{emptyLabel}</p>;
  }

  const yearIdx = years.indexOf(selectedYear);
  const yearRefs = references
    .filter((r) => r.year === selectedYear)
    .sort((a, b) => a.month - b.month);

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-3">
        <button
          type="button"
          disabled={yearIdx <= 0}
          onClick={() => yearIdx > 0 && setSelectedYear(years[yearIdx - 1])}
          className="inline-flex h-8 items-center gap-1 rounded-md border border-border bg-background px-3 text-xs font-semibold hover:bg-muted disabled:pointer-events-none disabled:opacity-40"
        >
          <ChevronLeft className="h-3.5 w-3.5" />
          {isPt ? "Anterior" : "Prev"}
        </button>

        <span className="rounded-full bg-sky-100 px-4 py-1 text-sm font-black tracking-[0.16em] text-sky-900 dark:bg-sky-950/60 dark:text-sky-200">
          {selectedYear}
        </span>

        <button
          type="button"
          disabled={yearIdx === -1 || yearIdx >= years.length - 1}
          onClick={() =>
            yearIdx !== -1 && yearIdx < years.length - 1 && setSelectedYear(years[yearIdx + 1])
          }
          className="inline-flex h-8 items-center gap-1 rounded-md border border-border bg-background px-3 text-xs font-semibold hover:bg-muted disabled:pointer-events-none disabled:opacity-40"
        >
          {isPt ? "Próximo" : "Next"}
          <ChevronRight className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="grid gap-3 lg:grid-cols-2 xl:grid-cols-3">
        {yearRefs.map((ref) => (
          <div key={ref.id} className="rounded-2xl border border-border bg-card px-4 py-3">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-black uppercase tracking-[0.16em] text-muted-foreground">
                {String(ref.month).padStart(2, "0")}/{ref.year}
              </span>
              <span className="rounded-full bg-sky-100 px-2.5 py-0.5 text-[11px] font-bold text-sky-900 dark:bg-sky-950/60 dark:text-sky-200">
                {formatShorterDate(ref.reference_date, locale)}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-3 text-xs">
              <div>
                <div className="text-[11px] uppercase tracking-wider text-muted-foreground">
                  {isPt ? "Fechamento" : "Closing date"}
                </div>
                <div className="mt-0.5 font-mono font-semibold">
                  {formatShorterDate(ref.reference_closing_date, locale)}
                </div>
              </div>
              <div>
                <div className="text-[11px] uppercase tracking-wider text-muted-foreground">
                  {isPt ? "Vencimento" : "Due date"}
                </div>
                <div className="mt-0.5 font-mono font-bold">
                  {formatShorterDate(ref.reference_date, locale)}
                </div>
              </div>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

type AnyInstallmentItem = CashInstallmentIndexItemDto | CardInstallmentIndexItemDto;

export function aggregateCategoryBreakdowns(
  items: AnyInstallmentItem[],
  buildHref: (categoryId: number) => string,
  translateName: (name: string, builtIn: boolean) => string,
): BreakdownEntry[] {
  const map = new Map<number, BreakdownEntry>();
  for (const item of items) {
    for (const cat of item.categories) {
      const existing = map.get(cat.id) ?? {
        id: cat.id,
        label: translateName(cat.category_name, cat.built_in),
        href: buildHref(cat.id),
        totalCents: 0,
        count: 0,
        colour: cat.colour,
        textColour: cat.resolved_text_colour,
      };
      existing.totalCents += item.price;
      existing.count += 1;
      map.set(cat.id, existing);
    }
  }
  return Array.from(map.values()).sort((a, b) => Math.abs(b.totalCents) - Math.abs(a.totalCents));
}

export function aggregateEntityBreakdowns(
  items: AnyInstallmentItem[],
  buildHref: (entityId: number) => string,
): BreakdownEntry[] {
  const map = new Map<number, BreakdownEntry>();
  for (const item of items) {
    for (const ent of item.entities) {
      const existing = map.get(ent.id) ?? {
        id: ent.id,
        label: ent.entity_name,
        href: buildHref(ent.id),
        totalCents: 0,
        count: 0,
        avatarName: ent.avatar_name,
        avatarAttachmentId: ent.avatar_attachment_id ?? null,
      };
      existing.totalCents += item.price;
      existing.count += 1;
      map.set(ent.id, existing);
    }
  }
  return Array.from(map.values()).sort((a, b) => Math.abs(b.totalCents) - Math.abs(a.totalCents));
}

export function aggregateAccountBreakdowns(
  items: CashInstallmentIndexItemDto[],
  buildHref: (accountId: number) => string,
): BreakdownEntry[] {
  const map = new Map<number, BreakdownEntry>();
  for (const item of items) {
    const id = item.user_bank_account_id;
    if (!id) continue;
    const existing = map.get(id) ?? {
      id,
      label: item.user_bank_account_name ?? `#${id}`,
      href: buildHref(id),
      totalCents: 0,
      count: 0,
    };
    existing.totalCents += item.price;
    existing.count += 1;
    map.set(id, existing);
  }
  return Array.from(map.values()).sort((a, b) => Math.abs(b.totalCents) - Math.abs(a.totalCents));
}

export function aggregateCardBreakdowns(
  items: CardInstallmentIndexItemDto[],
  buildHref: (cardId: number) => string,
): BreakdownEntry[] {
  const map = new Map<number, BreakdownEntry>();
  for (const item of items) {
    const id = item.user_card_id;
    const existing = map.get(id) ?? {
      id,
      label: item.user_card_name || `#${id}`,
      href: buildHref(id),
      totalCents: 0,
      count: 0,
    };
    existing.totalCents += item.price;
    existing.count += 1;
    map.set(id, existing);
  }
  return Array.from(map.values()).sort((a, b) => Math.abs(b.totalCents) - Math.abs(a.totalCents));
}

export function TransactionLineItemsSection({
  lineItems,
  intlLocale,
  isPt,
  locale,
}: {
  lineItems: LineItemDto[];
  intlLocale: "en-US" | "pt-BR";
  isPt: boolean;
  locale?: Locale;
}) {
  if (lineItems.length === 0) return null;

  const effectiveLocale: Locale = locale ?? (isPt ? "pt-BR" : "en");
  const totalCents = lineItems.reduce((acc, item) => acc + item.price, 0);

  return (
    <ShowSectionCard
      title={`${isPt ? "Detalhamento dos itens" : "Line Items Breakdown"} (${lineItems.length})`}
    >
      <div className="overflow-x-auto rounded-2xl border border-border bg-card">
        <table className="w-full border-collapse text-sm">
          <thead>
            <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
              <th className="w-12 px-3 py-2.5 text-center">#</th>
              <th className="px-3 py-2.5 text-left">{isPt ? "Descrição" : "Description"}</th>
              <th className="px-3 py-2.5 text-center">{isPt ? "Tipo" : "Kind"}</th>
              <th className="px-3 py-2.5 text-center">{isPt ? "Categoria" : "Category"}</th>
              <th className="px-3 py-2.5 text-center">{isPt ? "Entidade" : "Entity"}</th>
              <th className="px-3 py-2.5 text-right">{isPt ? "Valor" : "Price"}</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-border/70">
            {lineItems.map((item, idx) => {
              const isDiscount = item.item_kind === "discount";
              return (
                <tr key={item.id} className="hover:bg-muted/30">
                  <td className="px-3 py-2 text-center font-mono text-xs text-muted-foreground">
                    {idx + 1}
                  </td>
                  <td className="px-3 py-2">
                    <div className="font-semibold text-foreground">{item.description}</div>
                    {item.comment && (
                      <div className="text-xs text-muted-foreground">{item.comment}</div>
                    )}
                  </td>
                  <td className="px-3 py-2 text-center">
                    <span
                      className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider ${
                        isDiscount
                          ? "bg-amber-100 text-amber-900 dark:bg-amber-950/60 dark:text-amber-200"
                          : "bg-sky-100 text-sky-900 dark:bg-sky-950/60 dark:text-sky-200"
                      }`}
                    >
                      {isDiscount
                        ? isPt
                          ? "Desconto"
                          : "Discount"
                        : isPt
                          ? "Item"
                          : "Product"}
                    </span>
                  </td>
                  <td className="px-3 py-2 text-center text-xs">
                    {item.category_name ? (
                      <span
                        className={`inline-flex h-6 items-center rounded-full border px-2.5 text-[11px] font-semibold leading-none tracking-wide whitespace-nowrap ${
                          item.category_colour
                            ? "border-current/20"
                            : "border-border/70 bg-muted/60 text-foreground"
                        }`}
                        style={
                          item.category_colour
                            ? {
                                backgroundColor: item.category_colour,
                                color: item.category_resolved_text_colour ?? undefined,
                              }
                            : undefined
                        }
                      >
                        {translateCategoryName(
                          item.category_name,
                          item.category_built_in,
                          effectiveLocale,
                        )}
                      </span>
                    ) : (
                      <span className="text-muted-foreground">-</span>
                    )}
                  </td>
                  <td className="px-3 py-2 text-center text-xs">
                    {item.entity_name ? (
                      <span className="inline-flex h-6 items-center gap-1.5 rounded-full border border-border/60 bg-muted/50 px-2.5 text-[11px] font-medium leading-none text-foreground whitespace-nowrap">
                        {item.entity_avatar_attachment_id || item.entity_avatar_name ? (
                          <EntityAvatar
                            name={item.entity_name}
                            avatarName={item.entity_avatar_name}
                            avatarAttachmentId={item.entity_avatar_attachment_id}
                            sizeClass="h-4 w-4"
                            iconClass="h-2.5 w-2.5"
                            alt=""
                          />
                        ) : (
                          <span className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full border border-border bg-background text-muted-foreground">
                            <User className="h-2.5 w-2.5" aria-hidden="true" />
                          </span>
                        )}
                        <span>{item.entity_name}</span>
                      </span>
                    ) : (
                      <span className="text-muted-foreground">-</span>
                    )}
                  </td>
                  <td className="px-3 py-2 text-right font-mono font-bold">
                    {formatCents(item.price, intlLocale)}
                  </td>
                </tr>
              );
            })}
          </tbody>
          <tfoot>
            <tr className="border-t border-border bg-muted/40 font-semibold">
              <td colSpan={5} className="px-3 py-2 text-right text-xs uppercase tracking-wider">
                {isPt ? "Total dos itens" : "Items total"}
              </td>
              <td className="px-3 py-2 text-right font-mono font-bold">
                {formatCents(totalCents, intlLocale)}
              </td>
            </tr>
          </tfoot>
        </table>
      </div>
    </ShowSectionCard>
  );
}

function AttachmentItemCard({
  attachment,
  isPt,
  onError,
}: {
  attachment: AttachmentDto;
  isPt: boolean;
  onError?: (err: unknown) => void;
}) {
  const [opening, setOpening] = useState(false);
  const [thumbUrl, setThumbUrl] = useState<string | null>(null);
  const isImage = Boolean(attachment.content_type?.startsWith("image/"));

  useEffect(() => {
    if (!isImage) {
      setThumbUrl(null);
      return;
    }
    let active = true;
    let created: string | null = null;
    void fetchAttachmentBlob(attachment.id)
      .then((blob) => {
        if (!active) return;
        created = URL.createObjectURL(blob);
        setThumbUrl(created);
      })
      .catch(() => {
        if (active) setThumbUrl(null);
      });
    return () => {
      active = false;
      if (created) URL.revokeObjectURL(created);
    };
  }, [attachment.id, isImage]);

  const handleOpen = async () => {
    setOpening(true);
    try {
      const blob = await fetchAttachmentBlob(attachment.id);
      const url = URL.createObjectURL(blob);
      window.open(url, "_blank", "noopener,noreferrer");
      window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
    } catch (err) {
      onError?.(err);
    } finally {
      setOpening(false);
    }
  };

  return (
    <div className="flex items-center justify-between gap-3 rounded-2xl border border-border bg-card p-3">
      <div className="flex min-w-0 items-center gap-3">
        {thumbUrl ? (
          <img
            src={thumbUrl}
            alt={attachment.filename}
            className="h-10 w-10 shrink-0 rounded-lg border border-border object-cover"
          />
        ) : (
          <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-lg border border-border bg-muted text-muted-foreground">
            <FileText className="h-4 w-4" />
          </span>
        )}
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold text-foreground">
            {attachment.filename}
          </div>
          <div className="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground">
            <span>{attachment.content_type ?? "application/octet-stream"}</span>
            <span>·</span>
            <span className="font-mono">{Math.max(1, Math.round(attachment.byte_size / 1024))} KB</span>
          </div>
        </div>
      </div>

      <Button
        type="button"
        size="sm"
        variant="outline"
        disabled={opening}
        onClick={handleOpen}
      >
        <ExternalLink className="h-3.5 w-3.5" />
        <span>{isPt ? "Abrir" : "Open"}</span>
      </Button>
    </div>
  );
}

export function TransactionAttachmentsSection({
  attachments,
  isPt,
  emptyLabel,
  onError,
}: {
  attachments: AttachmentDto[];
  isPt: boolean;
  emptyLabel: string;
  onError?: (err: unknown) => void;
}) {
  return (
    <ShowSectionCard
      id="attachments"
      title={`${isPt ? "Anexos" : "Attachments"} (${attachments.length})`}
    >
      {attachments.length === 0 ? (
        <div className="flex items-center justify-center gap-2 py-4 text-sm text-muted-foreground">
          <Paperclip className="h-4 w-4" aria-hidden="true" />
          <span>{emptyLabel}</span>
        </div>
      ) : (
        <div className="grid gap-3 md:grid-cols-2">
          {attachments.map((att) => (
            <AttachmentItemCard key={att.id} attachment={att} isPt={isPt} onError={onError} />
          ))}
        </div>
      )}
    </ShowSectionCard>
  );
}
