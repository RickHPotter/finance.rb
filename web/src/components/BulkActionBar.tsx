import { ArrowRightLeft, Banknote, CheckCheck, CheckSquare, Tags, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function BulkSelectionControls({
  selectedCount,
  totalRowCount,
  onSelectAll,
  onClearSelection,
}: {
  selectedCount: number;
  totalRowCount: number;
  onSelectAll: () => void;
  onClearSelection: () => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);

  if (totalRowCount <= 0) return null;

  return (
    <div className="flex items-center gap-2">
      {selectedCount < totalRowCount && (
        <Button
          type="button"
          size="sm"
          onClick={onSelectAll}
          className="h-7 rounded-full border border-sky-500/80 bg-sky-600 px-3 text-xs font-semibold text-white shadow-xs hover:bg-sky-700"
        >
          <CheckCheck className="h-3.5 w-3.5" />
          {t.selectAllLabel}
        </Button>
      )}
      <Button
        type="button"
        size="sm"
        variant="outline"
        onClick={onClearSelection}
        className="h-7 rounded-full border border-rose-400/80 bg-rose-500/10 px-3 text-xs font-semibold text-rose-700 hover:bg-rose-600 hover:text-white dark:border-rose-700/70 dark:text-rose-300"
      >
        <X className="h-3.5 w-3.5" />
        {t.clearSelectionLabel}
      </Button>
    </div>
  );
}

export function BulkActionBar({
  selectedIds,
  selectedSumCents,
  totalRowCount,
  pending,
  onSelectAll,
  onClearSelection,
  onBulkPay,
  onOpenPayModal,
  onOpenTransferModal,
  onOpenAllocations,
}: {
  selectedIds: number[];
  selectedSumCents: number;
  totalRowCount: number;
  pending: boolean;
  onSelectAll: () => void;
  onClearSelection: () => void;
  onBulkPay?: () => void;
  onOpenPayModal?: () => void;
  onOpenTransferModal?: () => void;
  onOpenAllocations?: () => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const intlLocale = isPt ? "pt-BR" : "en-US";

  if (selectedIds.length === 0) {
    return null;
  }

  return (
    <div
      role="region"
      aria-label={t.selectedCountLabel}
      className="fixed inset-x-3 bottom-20 z-50 mx-auto max-w-4xl md:inset-x-auto md:bottom-6 md:left-1/2 md:-translate-x-1/2"
    >
      <div className="flex flex-col gap-2 rounded-2xl border border-border bg-card/95 px-5 py-3 text-xs shadow-2xl backdrop-blur">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <span className="text-sm font-semibold text-foreground">
              {selectedIds.length} {t.selectedCountLabel}
            </span>
            <span className="font-mono text-xs text-muted-foreground">
              {formatCents(selectedSumCents, intlLocale)}
            </span>
          </div>

          <BulkSelectionControls
            selectedCount={selectedIds.length}
            totalRowCount={totalRowCount}
            onSelectAll={onSelectAll}
            onClearSelection={onClearSelection}
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {onBulkPay && (
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={pending}
              onClick={onBulkPay}
            >
              <CheckSquare className="h-3.5 w-3.5" />
              {t.bulkPayLabel}
            </Button>
          )}

          {onOpenPayModal && (
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={pending}
              onClick={onOpenPayModal}
            >
              <Banknote className="h-3.5 w-3.5" />
              {isPt ? "Pagar" : "Pay"}
            </Button>
          )}

          {onOpenTransferModal && (
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={pending}
              onClick={onOpenTransferModal}
            >
              <ArrowRightLeft className="h-3.5 w-3.5" />
              {isPt ? "Transferir" : "Transfer"}
            </Button>
          )}

          {onOpenAllocations && (
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={pending}
              onClick={onOpenAllocations}
            >
              <Tags className="h-3.5 w-3.5" />
              {t.allocationsLabel}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
