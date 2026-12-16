import { Copy, Eye, Trash2 } from "lucide-react";
import { Fragment } from "react";
import {
  BudgetRowActionsMenu,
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

export function BudgetRuleChips({
  inclusive,
  firstInstallmentOnly,
  isPt,
  isColoured = false,
}: {
  inclusive: boolean;
  firstInstallmentOnly: boolean;
  isPt: boolean;
  isColoured?: boolean;
}) {
  const chipClass = `inline-flex items-center rounded border px-2 py-0.5 font-mono text-[11px] font-semibold uppercase tracking-wide whitespace-nowrap ${
    isColoured
      ? "border-current/35 bg-white/80 text-black"
      : "border-border bg-background text-foreground"
  }`;

  const incTitle = inclusive
    ? isPt
      ? "Inclusivo: corresponde se qualquer categoria ou entidade coincidir"
      : "Inclusive: matches if any category or entity matches"
    : isPt
      ? "Exclusivo: exige todas as categorias e entidades configuradas"
      : "Exclusive: requires all configured categories and entities";

  const instTitle = firstInstallmentOnly
    ? isPt
      ? "Apenas a primeira parcela (1/N)"
      : "First installment only (1/N)"
    : isPt
      ? "Todas as parcelas (N/N)"
      : "All installments (N/N)";

  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <span className={chipClass} title={incTitle}>
        {inclusive ? "INC" : "EXC"}
      </span>
      <span className={chipClass} title={instTitle}>
        {firstInstallmentOnly ? "1/N" : "N/N"}
      </span>
    </div>
  );
}

const ACTION_ICON_BTN =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

export function BudgetPerformanceCard({
  budget,
  intlLocale,
  rowColorMode = "row_coloured",
  showPeriodBadge = false,
  checked = false,
  onToggleCheck,
  onDelete,
}: {
  budget: BudgetDto;
  intlLocale: "en-US" | "pt-BR";
  rowColorMode?: RowColorMode;
  showPeriodBadge?: boolean;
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
      className={`space-y-2.5 rounded-xl border border-border p-3.5 text-sm transition-all ${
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
          {showPeriodBadge && (
            <Badge
              variant="outline"
              className={isColoured ? "border-current/30 bg-white/80 text-black" : ""}
            >
              {String(budget.month).padStart(2, "0")}/{budget.year}
            </Badge>
          )}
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
          <BudgetRuleChips
            inclusive={budget.inclusive}
            firstInstallmentOnly={budget.first_installment_only}
            isPt={isPt}
            isColoured={isColoured}
          />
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

      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-xs">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
          <span className="inline-flex items-baseline gap-1">
            <span className="text-[11px] font-medium uppercase opacity-75">
              {t.budgetDefinitionLabel}:
            </span>
            <span className="font-mono font-semibold">{formatCents(budget.value, intlLocale)}</span>
          </span>
          <span className="inline-flex items-baseline gap-1">
            <span className="text-[11px] font-medium uppercase opacity-75">
              {t.budgetActualLabel}:
            </span>
            <span className="font-mono font-semibold">
              {formatCents(-metrics.actualCents, intlLocale)}
            </span>
          </span>
          <span className="inline-flex items-baseline gap-1">
            <span className="text-[11px] font-medium uppercase opacity-75">
              {t.remainingLabel}:
            </span>
            <span className="font-mono font-semibold">
              {formatCents(metrics.remainingCents, intlLocale)}
            </span>
          </span>
        </div>
        <span className="font-mono text-xs font-bold">{metrics.utilizationPct}%</span>
      </div>

      <div
        role="progressbar"
        aria-label={`${budget.description} ${t.budgetUtilizationLabel}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.min(metrics.utilizationPct, 100)}
        className={`h-2 w-full overflow-hidden rounded-full ${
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

export function BudgetTableRowPair({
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
  const tightBudget = budget.value < 0 && budget.remaining_value >= budget.value / 5;

  const monthFmtShort = new Intl.DateTimeFormat(intlLocale, { month: "short" });
  const shortMonth = monthFmtShort
    .format(new Date(budget.year, budget.month - 1, 1))
    .replace(/\.$/, "");
  const compactPeriod = `${shortMonth.charAt(0).toUpperCase() + shortMonth.slice(1)} ${String(budget.year).slice(-2)}`;
  const budgetTitle = `${isPt ? "ORÇAMENTO" : "BUDGET"}: ${formatCents(budget.value, intlLocale)}`;

  const barClass =
    metrics.status === "exceeded"
      ? "bg-red-600"
      : metrics.utilizationPct >= 80
        ? "bg-amber-500"
        : "bg-sky-600";

  const metricsTooltip = `${t.budgetDefinitionLabel}: ${formatCents(budget.value, intlLocale)} · ${t.budgetActualLabel}: ${formatCents(-metrics.actualCents, intlLocale)} · ${t.remainingLabel}: ${formatCents(metrics.remainingCents, intlLocale)}`;

  return (
    <Fragment>
      <tr
        data-tx-row
        data-row-kind="budget"
        style={inlineStyle}
        className={isColoured ? "transition-all hover:brightness-95" : "hover:bg-muted/30"}
      >
        <td className="px-3 pt-2.5 pb-1 whitespace-nowrap">
          <div className="flex items-center gap-2">
            {onToggleCheck ? (
              <input
                type="checkbox"
                aria-label={`Select ${budget.description}`}
                checked={checked}
                onChange={(e) =>
                  onToggleCheck(e.target.checked, (e.nativeEvent as MouseEvent).shiftKey ?? false)
                }
                className="h-4 w-4 rounded border-border"
              />
            ) : (
              <input
                type="checkbox"
                disabled
                aria-label={`Budget ${budget.description}`}
                className="h-4 w-4 rounded border-border opacity-35"
              />
            )}
            <span className={`text-xs font-medium ${isColoured ? "" : "text-foreground"}`}>
              {compactPeriod}
            </span>
          </div>
        </td>

        <td className="px-3 pt-2.5 pb-1">
          <div className="flex items-center gap-2">
            <div className="flex min-w-0 flex-1 items-center justify-center gap-1.5">
              <SafeLink
                to={`/budgets/${budget.id}/edit`}
                title={budget.description}
                className="truncate font-medium underline underline-offset-3 hover:opacity-80"
              >
                {budgetTitle}
              </SafeLink>
            </div>
            <BudgetRuleChips
              inclusive={budget.inclusive}
              firstInstallmentOnly={budget.first_installment_only}
              isPt={isPt}
              isColoured={isColoured}
            />
          </div>
        </td>

        <td className="px-3 pt-2.5 pb-1 text-center">
          <CategoryPopoverCell categories={budget.categories ?? []} />
        </td>

        <td className="px-3 pt-2.5 pb-1 text-center">
          <EntityPopoverCell entities={budget.entities ?? []} newTxBasePath="/budgets/new" />
        </td>

        <td
          className={`px-3 pt-2.5 pb-1 text-right font-mono font-bold whitespace-nowrap ${
            tightBudget ? "animate-pulse" : ""
          }`}
          title={metricsTooltip}
        >
          {formatCents(budget.remaining_value, intlLocale)}
        </td>

        <td className="px-3 pt-2.5 pb-1 text-right whitespace-nowrap">
          <span
            className={`inline-flex items-center rounded-sm border px-2 py-1 font-mono text-xs font-semibold leading-none ${
              (budget.balance ?? 0) < 0
                ? isColoured
                  ? "border-red-900/50 bg-red-100 text-red-900"
                  : "border-red-400/60 bg-red-500/10 text-red-700 dark:text-red-300"
                : isColoured
                  ? "border-black/30 bg-white/90 text-black"
                  : "border-border bg-background text-foreground"
            }`}
          >
            {formatCents(budget.balance ?? 0, intlLocale)}
          </span>
        </td>

        <td className="px-3 pt-2.5 pb-1 text-right">
          <BudgetRowActionsMenu
            budgetId={budget.id}
            description={budget.description}
            isPt={isPt}
            onDelete={onDelete}
          />
        </td>
      </tr>
      <tr style={inlineStyle} className="border-b border-border/70">
        <td colSpan={7} className="px-3 pt-0 pb-2">
          <div className="flex items-center gap-2.5" title={metricsTooltip}>
            <div
              role="progressbar"
              aria-label={`${budget.description} ${t.budgetUtilizationLabel}`}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.min(metrics.utilizationPct, 100)}
              className={`h-2 flex-1 overflow-hidden rounded-full ${
                isColoured ? "bg-black/20" : "bg-muted"
              }`}
            >
              <div
                className={`h-full rounded-full transition-all ${barClass}`}
                style={{ width: `${Math.min(Math.max(metrics.utilizationPct, 0), 100)}%` }}
              />
            </div>
            <span className="shrink-0 font-mono text-[11px] font-bold">
              {metrics.utilizationPct}%
            </span>
          </div>
        </td>
      </tr>
    </Fragment>
  );
}
