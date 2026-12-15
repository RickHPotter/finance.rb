import { Badge } from "@/components/ui/badge";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { BudgetDto } from "@/types/generated/BudgetDto";

export function computeBudgetMetrics(budget: BudgetDto) {
  const definitionCents = Math.abs(budget.value);
  const actualCents = Math.abs(budget.value - budget.remaining_value);
  const remainingCents = budget.remaining_value;
  const utilizationPct =
    definitionCents > 0 ? Math.round((actualCents / definitionCents) * 100) : 0;

  let status: "available" | "exact" | "exceeded" = "available";
  if (budget.remaining_value > 0) {
    status = "exceeded";
  } else if (budget.remaining_value === 0) {
    status = "exact";
  }

  return {
    definitionCents,
    actualCents,
    remainingCents,
    utilizationPct,
    status,
  };
}

export function BudgetPerformanceCard({
  budget,
  intlLocale,
  onDelete,
}: {
  budget: BudgetDto;
  intlLocale: "en-US" | "pt-BR";
  onDelete: () => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const metrics = computeBudgetMetrics(budget);

  const barClass =
    metrics.status === "exceeded"
      ? "bg-red-600"
      : metrics.utilizationPct >= 80
        ? "bg-amber-500"
        : "bg-sky-600";

  const statusLabel =
    metrics.status === "exceeded"
      ? t.budgetStatusExceeded
      : metrics.status === "exact"
        ? t.budgetStatusExact
        : t.budgetStatusAvailable;

  return (
    <li className="space-y-3 rounded-xl border border-border bg-card p-4 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-semibold">{budget.description}</span>
          <Badge variant="outline">
            {String(budget.month).padStart(2, "0")}/{budget.year}
          </Badge>
          <Badge
            variant={
              metrics.status === "exceeded"
                ? "destructive"
                : metrics.status === "exact"
                  ? "default"
                  : "secondary"
            }
          >
            {statusLabel}
          </Badge>
        </div>
        <button
          type="button"
          onClick={onDelete}
          className="rounded-md border border-border px-2.5 py-1 text-xs font-medium hover:bg-muted"
        >
          {t.deleteItem}
        </button>
      </div>

      <div className="grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
        <div className="rounded-lg border border-border/70 bg-muted/20 px-2.5 py-1.5">
          <div className="text-[10px] font-semibold uppercase text-muted-foreground">
            {t.budgetDefinitionLabel}
          </div>
          <div className="font-mono font-semibold">
            {formatCents(budget.value, intlLocale)}
          </div>
        </div>
        <div className="rounded-lg border border-border/70 bg-muted/20 px-2.5 py-1.5">
          <div className="text-[10px] font-semibold uppercase text-muted-foreground">
            {t.budgetActualLabel}
          </div>
          <div className="font-mono font-semibold">
            {formatCents(-metrics.actualCents, intlLocale)}
          </div>
        </div>
        <div className="rounded-lg border border-border/70 bg-muted/20 px-2.5 py-1.5">
          <div className="text-[10px] font-semibold uppercase text-muted-foreground">
            {t.remainingLabel}
          </div>
          <div className="font-mono font-semibold">
            {formatCents(metrics.remainingCents, intlLocale)}
          </div>
        </div>
        <div className="rounded-lg border border-border/70 bg-muted/20 px-2.5 py-1.5">
          <div className="text-[10px] font-semibold uppercase text-muted-foreground">
            {t.budgetUtilizationLabel}
          </div>
          <div className="font-mono font-semibold">{metrics.utilizationPct}%</div>
        </div>
      </div>

      <div
        role="progressbar"
        aria-label={`${budget.description} ${t.budgetUtilizationLabel}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.min(metrics.utilizationPct, 100)}
        className="h-2.5 w-full overflow-hidden rounded-full bg-muted"
      >
        <div
          className={`h-full rounded-full transition-all ${barClass}`}
          style={{ width: `${Math.min(Math.max(metrics.utilizationPct, 0), 100)}%` }}
        />
      </div>
    </li>
  );
}
