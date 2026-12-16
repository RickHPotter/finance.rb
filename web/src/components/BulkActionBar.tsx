import { CheckSquare, Landmark, RefreshCw, Tags } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { SubscriptionDto } from "@/types/generated/SubscriptionDto";
import type { UserBankAccountDto } from "@/types/generated/UserBankAccountDto";

export function BulkActionBar({
  selectedIds,
  selectedSumCents,
  totalRowCount,
  pending,
  bankAccounts,
  subscriptions,
  onSelectAll,
  onClearSelection,
  onBulkPay,
  onBulkTransferBankAccount,
  onBulkAttachSubscription,
  onOpenAllocations,
}: {
  selectedIds: number[];
  selectedSumCents: number;
  totalRowCount: number;
  pending: boolean;
  bankAccounts?: UserBankAccountDto[];
  subscriptions?: SubscriptionDto[];
  onSelectAll: () => void;
  onClearSelection: () => void;
  onBulkPay?: () => void;
  onBulkTransferBankAccount?: (bankAccountId: number) => void;
  onBulkAttachSubscription: (subscriptionId: number) => void;
  onOpenAllocations?: () => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const [targetBankId, setTargetBankId] = useState("");
  const [targetSubId, setTargetSubId] = useState("");

  const hasSelection = selectedIds.length > 0;
  const activeSubs = Array.isArray(subscriptions) ? subscriptions : [];
  const activeBanks = Array.isArray(bankAccounts) ? bankAccounts : [];

  if (!hasSelection) {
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

          {totalRowCount > 0 && (
            <div className="flex items-center gap-2">
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={
                  selectedIds.length === totalRowCount ? onClearSelection : onSelectAll
                }
              >
                {selectedIds.length === totalRowCount
                  ? t.clearSelectionLabel
                  : t.selectAllLabel}
              </Button>
              {selectedIds.length < totalRowCount && (
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={onClearSelection}
                >
                  {t.clearSelectionLabel}
                </Button>
              )}
            </div>
          )}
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

          {onBulkTransferBankAccount && activeBanks.length > 0 && (
            <div className="flex items-center gap-1.5">
              <Select
                ariaLabel={t.chooseBankAccount}
                className="w-44"
                placement="top"
                value={targetBankId}
                onValueChange={setTargetBankId}
                options={[
                  { value: "", label: t.chooseBankAccount },
                  ...activeBanks.map((acc) => ({
                    value: String(acc.id),
                    label: acc.name ?? `#${acc.id}`,
                  })),
                ]}
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!targetBankId || pending}
                onClick={() => onBulkTransferBankAccount(Number(targetBankId))}
              >
                <Landmark className="h-3.5 w-3.5" />
                {t.bulkTransferLabel}
              </Button>
            </div>
          )}

          {activeSubs.length > 0 && (
            <div className="flex items-center gap-1.5">
              <Select
                ariaLabel={t.chooseSubscription}
                className="w-44"
                placement="top"
                value={targetSubId}
                onValueChange={setTargetSubId}
                options={[
                  { value: "", label: t.chooseSubscription },
                  ...activeSubs.map((sub) => ({
                    value: String(sub.id),
                    label: sub.description,
                  })),
                ]}
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!targetSubId || pending}
                onClick={() => onBulkAttachSubscription(Number(targetSubId))}
              >
                <RefreshCw className="h-3.5 w-3.5" />
                {t.bulkAddToSubLabel}
              </Button>
            </div>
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
