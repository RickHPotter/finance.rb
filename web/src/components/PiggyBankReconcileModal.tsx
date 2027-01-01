import { useMutation } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { ModalDialog } from "@/components/ModalDialog";
import { Button } from "@/components/ui/button";
import { applyReconciliationApi, previewReconciliationApi } from "@/lib/api";
import { formatCents, todayIsoDate } from "@/lib/money";
import type { ReconciliationPlanDto } from "@/types/generated/ReconciliationPlanDto";

export function PiggyBankReconcileModal({
  open,
  onClose,
  returnCashTransactionId,
  targetLabel,
  initialObservedNetCents,
  intlLocale,
  isPt,
  onApplied,
  onError,
}: {
  open: boolean;
  onClose: () => void;
  returnCashTransactionId: number;
  targetLabel: string;
  initialObservedNetCents: number;
  intlLocale: "en-US" | "pt-BR";
  isPt: boolean;
  onApplied: () => Promise<void> | void;
  onError: (err: unknown) => void;
}) {
  const [observedNet, setObservedNet] = useState(() => Math.abs(initialObservedNetCents));
  const [observedOn, setObservedOn] = useState(() => todayIsoDate());
  const [installmentDate, setInstallmentDate] = useState("");
  const [plan, setPlan] = useState<ReconciliationPlanDto | null>(null);

  useEffect(() => {
    if (!open) return;
    setObservedNet(Math.abs(initialObservedNetCents));
    setObservedOn(todayIsoDate());
    setInstallmentDate("");
    setPlan(null);
  }, [open, initialObservedNetCents]);

  const previewMutation = useMutation({
    mutationFn: () =>
      previewReconciliationApi({
        return_cash_transaction_id: returnCashTransactionId,
        observed_net_cents: Math.abs(observedNet),
        observed_on: observedOn,
        installment_date: installmentDate || undefined,
      }),
    onSuccess: (res) => setPlan(res),
    onError,
  });

  const applyMutation = useMutation({
    mutationFn: () => {
      if (!plan?.digest) {
        return Promise.reject(new Error("Missing plan digest"));
      }
      return applyReconciliationApi({
        return_cash_transaction_id: returnCashTransactionId,
        observed_net_cents: Math.abs(observedNet),
        observed_on: observedOn,
        installment_date: installmentDate || undefined,
        digest: plan.digest,
      });
    },
    onSuccess: async () => {
      setPlan(null);
      await onApplied();
      onClose();
    },
    onError,
  });

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={isPt ? "Conciliar Saldo Líquido" : "Reconcile Piggy Bank Net"}
    >
      <div className="space-y-4 text-sm">
        {targetLabel && <p className="text-xs text-muted-foreground">{targetLabel}</p>}
        <div className="grid gap-3 sm:grid-cols-3">
          <CurrencyInput
            id="pb-rec-observed-net"
            label={isPt ? "Saldo Líquido Observado" : "Observed Net"}
            valueCents={observedNet}
            onChangeCents={setObservedNet}
            forceIncome
          />
          <DatetimePickerInput
            id="pb-rec-observed-on"
            label={isPt ? "Data da Observação" : "Observed On"}
            value={observedOn}
            onChange={setObservedOn}
          />
          <DatetimePickerInput
            id="pb-rec-inst-date"
            label={isPt ? "Data da Parcela" : "Installment Date"}
            value={installmentDate}
            onChange={setInstallmentDate}
          />
        </div>

        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!returnCashTransactionId || previewMutation.isPending}
            onClick={() => previewMutation.mutate()}
          >
            {isPt ? "Pré-visualizar Conciliação" : "Preview Reconciliation"}
          </Button>
          {plan && (
            <Button
              type="button"
              size="sm"
              disabled={!plan.digest || applyMutation.isPending}
              onClick={() => applyMutation.mutate()}
            >
              {isPt ? "Aplicar Conciliação" : "Apply Reconciliation"}
            </Button>
          )}
        </div>

        {plan && (
          <div className="rounded-xl border border-border bg-muted/30 p-3 text-xs">
            <p className="font-semibold">Status: {plan.status}</p>
            <p className="mt-1 font-mono">
              Delta: {formatCents(plan.delta_cents, intlLocale)}
            </p>
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
