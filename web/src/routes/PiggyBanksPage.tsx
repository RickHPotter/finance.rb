import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { ModalDialog } from "@/components/ModalDialog";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  applyReconciliationApi,
  createPiggyBankApi,
  deletePiggyBankApi,
  listCashTransactions,
  listPiggyBanks,
  previewReconciliationApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents, todayIsoDate } from "@/lib/money";
import type { ReconciliationPlanDto } from "@/types/generated/ReconciliationPlanDto";

export function PiggyBanksPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [sourceCashId, setSourceCashId] = useState("");
  const [returnDate, setReturnDate] = useState(() => todayIsoDate());
  const [returnPrice, setReturnPrice] = useState(10000);
  const [iofExemptOn, setIofExemptOn] = useState("");
  const [reconcileReturnId, setReconcileReturnId] = useState<number>(0);
  const [observedNet, setObservedNet] = useState(10500);
  const [observedOn, setObservedOn] = useState(() => todayIsoDate());
  const [installmentDate, setInstallmentDate] = useState("");
  const [plan, setPlan] = useState<ReconciliationPlanDto | null>(null);
  const [reconcileModalOpen, setReconcileModalOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const pbQuery = useQuery({
    queryKey: ["piggy-banks"],
    queryFn: () => listPiggyBanks(),
  });
  const cashQuery = useQuery({
    queryKey: ["cash-transactions"],
    queryFn: () => listCashTransactions(),
  });

  const piggyBanks = Array.isArray(pbQuery.data?.piggy_banks)
    ? pbQuery.data.piggy_banks
    : [];
  const cashTransactions = Array.isArray(cashQuery.data?.transactions)
    ? cashQuery.data.transactions
    : [];

  const activeSourceId = Number(sourceCashId) || cashTransactions[0]?.id || 0;
  const activeReturnId =
    reconcileReturnId || piggyBanks[0]?.return_cash_transaction_id || 0;

  const onErr = (err: unknown) => {
    setNotice(
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic,
    );
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createPiggyBankApi({
        source_cash_transaction_id: activeSourceId,
        return_date: returnDate,
        return_price: Math.abs(returnPrice),
        iof_exempt_on: iofExemptOn || undefined,
      }),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
      if (view === "new") navigate("/piggy-banks");
    },
    onError: onErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deletePiggyBankApi(id),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
      if (view === "new") navigate("/piggy-banks");
    },
    onError: onErr,
  });

  const previewMutation = useMutation({
    mutationFn: (overrideReturnId?: number) =>
      previewReconciliationApi({
        return_cash_transaction_id: overrideReturnId || activeReturnId,
        observed_net_cents: Math.abs(observedNet),
        observed_on: observedOn,
        installment_date: installmentDate || undefined,
      }),
    onSuccess: (data) => {
      setPlan(data);
      setReconcileModalOpen(true);
      setNotice(data.reason_code ? `Preview: ${data.reason_code}` : null);
    },
    onError: onErr,
  });

  const applyMutation = useMutation({
    mutationFn: () => {
      if (!plan?.digest) throw new Error("missing digest");
      return applyReconciliationApi({
        return_cash_transaction_id: plan.return_cash_transaction_id,
        observed_net_cents: plan.observed_net_cents,
        observed_on: plan.observed_on,
        installment_date: installmentDate || plan.installment_date || undefined,
        digest: plan.digest,
      });
    },
    onSuccess: (res) => {
      setPlan(res.plan);
      setReconcileModalOpen(false);
      setNotice(`Reconciliation ${res.status}`);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
    },
    onError: onErr,
  });

  if (view === "new") {
    return (
      <FormScreenShell title={t.newPiggyBank} backTo="/piggy-banks" errorText={notice}>
        <div className="space-y-4">
          <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-4">
            <div className="space-y-1">
              <Label htmlFor="pb-source">Source Cash Tx</Label>
              <select
                id="pb-source"
                className="w-full rounded-md border border-border bg-background px-3 py-2 text-sm"
                value={activeSourceId || ""}
                onChange={(e) => setSourceCashId(e.target.value)}
              >
                {cashTransactions.map((tx) => (
                  <option key={tx.id} value={tx.id}>
                    {tx.description} ({formatCents(tx.price, intlLocale)})
                  </option>
                ))}
              </select>
            </div>
            <DatetimePickerInput
              id="pb-return-date"
              label="Return Date"
              value={returnDate}
              onChange={setReturnDate}
            />
            <CurrencyInput
              id="pb-return-price"
              label="Return Price"
              valueCents={returnPrice}
              onChangeCents={setReturnPrice}
            />
            <div className="space-y-1">
              <Label htmlFor="pb-iof-date">IOF Exempt On (optional)</Label>
              <Input
                id="pb-iof-date"
                type="date"
                value={iofExemptOn}
                onChange={(e) => setIofExemptOn(e.target.value)}
              />
            </div>
          </div>
          <Button
            disabled={activeSourceId === 0 || createMutation.isPending}
            onClick={() => createMutation.mutate()}
          >
            Link Piggy Bank
          </Button>
        </div>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>
            {t.piggyBanksTitle}{" "}
            <span className="text-xs font-normal text-muted-foreground">({piggyBanks.length})</span>
          </CardTitle>
          <IndexActionLink to="/piggy-banks/new" label={t.newPiggyBank} />
        </CardHeader>
        <CardContent className="space-y-3">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          {piggyBanks.map((pb) => (
            <div
              key={pb.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
            >
              <div className="space-y-1">
                <div className="flex items-center gap-2 font-medium">
                  <span>{pb.source_description}</span>
                  <Badge variant={pb.iof_status === "available" ? "default" : "secondary"}>
                    IOF: {pb.iof_status}
                    {pb.days_until_iof_exempt !== null && pb.iof_status === "waiting"
                      ? ` (${pb.days_until_iof_exempt}d)`
                      : ""}
                  </Badge>
                </div>
                <p className="text-xs text-muted-foreground">
                  Return {formatCents(pb.return_price, intlLocale)} on {pb.return_date} — Remaining{" "}
                  {formatCents(pb.return_remaining_cents, intlLocale)}
                </p>
              </div>
              <div className="flex items-center gap-2">
                {pb.return_cash_transaction_id && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => {
                      const retId = pb.return_cash_transaction_id ?? 0;
                      setReconcileReturnId(retId);
                      setObservedNet(pb.return_price);
                      previewMutation.mutate(retId);
                    }}
                  >
                    Reconcile
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={() => deleteMutation.mutate(pb.id)}>
                  {t.deleteItem}
                </Button>
              </div>
            </div>
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t.reconcileTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-3 md:grid-cols-3">
            <CurrencyInput
              id="rec-observed-net"
              label="Observed Net"
              valueCents={observedNet}
              onChangeCents={setObservedNet}
            />
            <DatetimePickerInput
              id="rec-observed-on"
              label="Observed On"
              value={observedOn}
              onChange={setObservedOn}
            />
            <div className="space-y-1">
              <Label htmlFor="rec-inst-date">Installment Date (optional)</Label>
              <Input
                id="rec-inst-date"
                type="date"
                value={installmentDate}
                onChange={(e) => setInstallmentDate(e.target.value)}
              />
            </div>
          </div>
          <div className="flex gap-2">
            <Button
              variant="secondary"
              disabled={activeReturnId === 0 || previewMutation.isPending}
              onClick={() => previewMutation.mutate(undefined)}
            >
              {t.previewReconciliation}
            </Button>
          </div>
        </CardContent>
      </Card>

      <ModalDialog
        open={reconcileModalOpen && plan !== null}
        title={t.reconcileTitle}
        onClose={() => setReconcileModalOpen(false)}
      >
        {plan && (
          <div className="space-y-4 text-sm">
            <div className="grid grid-cols-2 gap-3 rounded-lg border border-border bg-muted/30 p-3 text-xs sm:grid-cols-3">
              <div>
                <div className="text-muted-foreground">Status</div>
                <div className="font-semibold">{plan.status}</div>
              </div>
              <div>
                <div className="text-muted-foreground">Delta</div>
                <div className="font-mono font-semibold">
                  {formatCents(plan.delta_cents, intlLocale)}
                </div>
              </div>
              <div>
                <div className="text-muted-foreground">Safe Date</div>
                <div className="font-semibold">{plan.installment_date ?? "N/A"}</div>
              </div>
            </div>
            {plan.reason_code && <Badge variant="destructive">{plan.reason_code}</Badge>}
            <div className="flex justify-end gap-2">
              <Button variant="outline" onClick={() => setReconcileModalOpen(false)}>
                {t.closeLabel}
              </Button>
              {plan.status === "ready" && plan.digest && (
                <Button
                  disabled={applyMutation.isPending}
                  onClick={() => applyMutation.mutate()}
                >
                  {t.applyReconciliation}
                </Button>
              )}
            </div>
          </div>
        )}
      </ModalDialog>
    </div>
  );
}
