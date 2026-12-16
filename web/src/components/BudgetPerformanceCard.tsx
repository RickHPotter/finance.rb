import { Copy, Eye, Trash2 } from "lucide-react";
import {
  CategoryPopoverCell,
  EntityPopoverCell,
  rowColourStyle,
  type RowColorMode,
} from "@/components/CardTransactionWidgets";
import { SafeLink } from "@/components/ScreenChrome";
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

const ACTION_ICON_BTN =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

export function BudgetPerformanceCard({
  budget,
  intlLocale,
  rowColorMode = "row_coloured",
  checked = false,
  onToggleCheck,
  onDelete,
}: {
  budget: BudgetDto;
  intlLocale: "en-US" | "pt-BR";
  rowColorMode?: RowColorMode;
  checked?: boolean;
  onToggleCheck?: (checked: boolean, shiftHeld: boolean) => void;
  onDelete: () => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const metrics = computeBudgetMetrics(budget);
  const inlineStyle = rowColourStyle(budget.categories ?? [], rowColorMode);
  const isColoured = Boolean(inlineStyle);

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
    <li
      data-tx-row
      style={inlineStyle}
      className={`space-y-3 rounded-xl border border-border p-4 text-sm transition-all ${
        isColoured ? "hover:brightness-95" : "bg-card hover:bg-muted/20"
      }`}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          {onToggleCheck && (
            <input
              type="checkbox"
              aria-label={`Select ${budget.description}`}
              checked={checked}
              onChange={(e) =>
                onToggleCheck(e.target.checked, (e.nativeEvent as MouseEvent).shiftKey ?? false)
              }
              className="h-4 w-4 shrink-0 rounded border-border"
            />
          )}
          <SafeLink
            to={`/budgets/${budget.id}/edit`}
            className="font-semibold underline underline-offset-3 hover:opacity-80"
          >
            {budget.description}
          </SafeLink>
          <Badge variant="outline" className={isColoured ? "border-current/30 bg-white/80 text-black" : ""}>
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
          <Badge variant="outline" className={isColoured ? "border-current/30 bg-white/80 text-black" : ""}>
            {budget.inclusive ? t.inclusiveLabel : isPt ? "Exclusivo" : "Exclusive"}
          </Badge>
          {budget.first_installment_only && (
            <Badge variant="outline" className={isColoured ? "border-current/30 bg-white/80 text-black" : ""}>
              {t.firstInstallmentOnlyLabel}
            </Badge>
          )}
        </div>

        <div className="flex items-center gap-1">
          <SafeLink
            to={`/budgets/${budget.id}`}
            className={ACTION_ICON_BTN}
            aria-label={`Show ${budget.description}`}
            title={`Show ${budget.description}`}
          >
            <Eye className="h-3.5 w-3.5" />
          </SafeLink>
          <SafeLink
            to={`/budgets/new?duplicate_from=${budget.id}`}
            className={ACTION_ICON_BTN}
            aria-label={`Duplicate ${budget.description}`}
            title={`Duplicate ${budget.description}`}
          >
            <Copy className="h-3.5 w-3.5" />
          </SafeLink>
          <button
            type="button"
            onClick={onDelete}
            aria-label={`Delete ${budget.description}`}
            title={`Delete ${budget.description}`}
            className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background/90 text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {((budget.categories?.length ?? 0) > 0 || (budget.entities?.length ?? 0) > 0) && (
        <div className="flex flex-wrap items-center gap-3">
          {(budget.categories?.length ?? 0) > 0 && (
            <CategoryPopoverCell categories={budget.categories} />
          )}
          {(budget.entities?.length ?? 0) > 0 && (
            <EntityPopoverCell entities={budget.entities} newTxBasePath="/budgets/new" />
          )}
        </div>
      )}

      <div className="grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
        <div
          className={`rounded-lg border px-2.5 py-1.5 ${
            isColoured ? "border-black/15 bg-white/80 text-black" : "border-border/70 bg-muted/20"
          }`}
        >
          <div className="text-[10px] font-semibold uppercase opacity-75">
            {t.budgetDefinitionLabel}
          </div>
          <div className="font-mono font-semibold">{formatCents(budget.value, intlLocale)}</div>
        </div>
        <div
          className={`rounded-lg border px-2.5 py-1.5 ${
            isColoured ? "border-black/15 bg-white/80 text-black" : "border-border/70 bg-muted/20"
          }`}
        >
          <div className="text-[10px] font-semibold uppercase opacity-75">
            {t.budgetActualLabel}
          </div>
          <div className="font-mono font-semibold">
            {formatCents(-metrics.actualCents, intlLocale)}
          </div>
        </div>
        <div
          className={`rounded-lg border px-2.5 py-1.5 ${
            isColoured ? "border-black/15 bg-white/80 text-black" : "border-border/70 bg-muted/20"
          }`}
        >
          <div className="text-[10px] font-semibold uppercase opacity-75">
            {t.remainingLabel}
          </div>
          <div className="font-mono font-semibold">
            {formatCents(metrics.remainingCents, intlLocale)}
          </div>
        </div>
        <div
          className={`rounded-lg border px-2.5 py-1.5 ${
            isColoured ? "border-black/15 bg-white/80 text-black" : "border-border/70 bg-muted/20"
          }`}
        >
          <div className="text-[10px] font-semibold uppercase opacity-75">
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
        className={`h-2.5 w-full overflow-hidden rounded-full ${
          isColoured ? "bg-black/20" : "bg-muted"
        }`}
      >
        <div
          className={`h-full rounded-full transition-all ${barClass}`}
          style={{ width: `${Math.min(Math.max(metrics.utilizationPct, 0), 100)}%` }}
        />
      </div>
    </li>
  );
}
