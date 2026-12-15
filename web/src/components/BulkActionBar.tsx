import { CheckSquare, Landmark, RefreshCw } from "lucide-react";
import { useState } from "react";
import { SelectionSumBar } from "@/components/CalculatorWidget";
import { Button } from "@/components/ui/button";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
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
}: {
  selectedIds: number[];
  selectedSumCents: number;
  totalRowCount: number;
  pending: boolean;
  bankAccounts?: UserBankAccountDto[];
  subscriptions?: SubscriptionDto[];
  onSelectAll: () => void;
  onClearSelection: () => void;
  onBulkPay: () => void;
  onBulkTransferBankAccount?: (bankAccountId: number) => void;
  onBulkAttachSubscription: (subscriptionId: number) => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const [targetBankId, setTargetBankId] = useState("");
  const [targetSubId, setTargetSubId] = useState("");

  const hasSelection = selectedIds.length > 0;
  const activeSubs = Array.isArray(subscriptions) ? subscriptions : [];
  const activeBanks = Array.isArray(bankAccounts) ? bankAccounts : [];

  return (
    <>
      <SelectionSumBar
        selectedCount={selectedIds.length}
        selectedSumCents={selectedSumCents}
      />

      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/40 px-3 py-2 text-xs">
        <div className="flex items-center gap-2">
          <span className="font-semibold">
            {t.selectedCountLabel}: {selectedIds.length}
          </span>
          {totalRowCount > 0 && (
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
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="sm"
            variant="secondary"
            disabled={!hasSelection || pending}
            onClick={onBulkPay}
          >
            <CheckSquare className="h-3.5 w-3.5" />
            {t.bulkPayLabel}
          </Button>

          {onBulkTransferBankAccount && activeBanks.length > 0 && (
            <div className="flex items-center gap-1">
              <select
                aria-label={t.chooseBankAccount}
                className="h-8 rounded-md border border-border bg-background px-2 text-xs"
                value={targetBankId}
                onChange={(e) => setTargetBankId(e.target.value)}
              >
                <option value="">{t.chooseBankAccount}</option>
                {activeBanks.map((acc) => (
                  <option key={acc.id} value={acc.id}>
                    {acc.name ?? `#${acc.id}`}
                  </option>
                ))}
              </select>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!hasSelection || !targetBankId || pending}
                onClick={() => onBulkTransferBankAccount(Number(targetBankId))}
              >
                <Landmark className="h-3.5 w-3.5" />
                {t.bulkTransferLabel}
              </Button>
            </div>
          )}

          {activeSubs.length > 0 && (
            <div className="flex items-center gap-1">
              <select
                aria-label={t.chooseSubscription}
                className="h-8 rounded-md border border-border bg-background px-2 text-xs"
                value={targetSubId}
                onChange={(e) => setTargetSubId(e.target.value)}
              >
                <option value="">{t.chooseSubscription}</option>
                {activeSubs.map((sub) => (
                  <option key={sub.id} value={sub.id}>
                    {sub.description}
                  </option>
                ))}
              </select>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!hasSelection || !targetSubId || pending}
                onClick={() => onBulkAttachSubscription(Number(targetSubId))}
              >
                <RefreshCw className="h-3.5 w-3.5" />
                {t.bulkAddToSubLabel}
              </Button>
            </div>
          )}
        </div>
      </div>
    </>
  );
}
