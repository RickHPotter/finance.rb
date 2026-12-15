import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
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
import { formatCents } from "@/lib/money";
import type { ReconciliationPlanDto } from "@/types/generated/ReconciliationPlanDto";

export function PiggyBanksPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();

  const [sourceCashId, setSourceCashId] = useState("");
  const [returnDate, setReturnDate] = useState("2027-06-01");
  const [returnPrice, setReturnPrice] = useState("10000");
  const [iofExemptOn, setIofExemptOn] = useState("");
  const [reconcileReturnId, setReconcileReturnId] = useState<number>(0);
  const [observedNet, setObservedNet] = useState("10500");
  const [observedOn, setObservedOn] = useState("2027-05-10");
  const [installmentDate, setInstallmentDate] = useState("");
  const [plan, setPlan] = useState<ReconciliationPlanDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const pbQuery = useQuery({
    queryKey: ["piggy-banks"],
    queryFn: () => listPiggyBanks(),
  });
  const cashQuery = useQuery({
    queryKey: ["cash-transactions"],
    queryFn: () => listCashTransactions(),
  });

  const activeSourceId = Number(sourceCashId) || cashQuery.data?.transactions[0]?.id || 0;
  const activeReturnId =
    reconcileReturnId || pbQuery.data?.piggy_banks[0]?.return_cash_transaction_id || 0;

  const createMutation = useMutation({
    mutationFn: () =>
      createPiggyBankApi({
        source_cash_transaction_id: activeSourceId,
        return_date: returnDate,
        return_price: Number(returnPrice),
        iof_exempt_on: iofExemptOn || undefined,
      }),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
    },
    onError: (err) => {
      setNotice(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deletePiggyBankApi(id),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
    },
    onError: (err) => {
      setNotice(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
    },
  });

  const previewMutation = useMutation({
    mutationFn: () =>
      previewReconciliationApi({
        return_cash_transaction_id: activeReturnId,
        observed_net_cents: Number(observedNet),
        observed_on: observedOn,
        installment_date: installmentDate || undefined,
      }),
    onSuccess: (data) => {
      setPlan(data);
      setNotice(data.reason_code ? `Preview: ${data.reason_code}` : null);
    },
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
      setNotice(`Reconciliation ${res.status}`);
      void queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
    },
  });

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t.piggyBanksTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {notice && (
            <p className="text-sm text-muted-foreground" role="status">
              {notice}
            </p>
          )}
          <div className="grid gap-3 md:grid-cols-4">
            <div className="space-y-1">
              <Label htmlFor="pb-source">Source Cash Tx</Label>
              <select
                id="pb-source"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={activeSourceId || ""}
                onChange={(e) => setSourceCashId(e.target.value)}
              >
                {(cashQuery.data?.transactions ?? []).map((tx) => (
                  <option key={tx.id} value={tx.id}>
                    {tx.description} ({formatCents(tx.price)})
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="pb-return-date">Return Date</Label>
              <Input
                id="pb-return-date"
                type="date"
                value={returnDate}
                onChange={(e) => setReturnDate(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="pb-return-price">Return Price (cents)</Label>
              <Input
                id="pb-return-price"
                type="number"
                value={returnPrice}
                onChange={(e) => setReturnPrice(e.target.value)}
              />
            </div>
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
          <Button disabled={activeSourceId === 0} onClick={() => createMutation.mutate()}>
            Link Piggy Bank
          </Button>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Links ({pbQuery.data?.piggy_banks.length ?? 0})</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          {(pbQuery.data?.piggy_banks ?? []).map((pb) => (
            <div
              key={pb.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
            >
              <div className="space-y-1">
                <div className="flex items-center gap-2 font-medium">
                  <span>{pb.source_description}</span>
                  <Badge
                    variant={pb.iof_status === "available" ? "default" : "secondary"}
                  >
                    IOF: {pb.iof_status}
                    {pb.days_until_iof_exempt !== null && pb.iof_status === "waiting"
                      ? ` (${pb.days_until_iof_exempt}d)`
                      : ""}
                  </Badge>
                </div>
                <p className="text-xs text-muted-foreground">
                  Return {formatCents(pb.return_price)} on {pb.return_date} — Remaining{" "}
                  {formatCents(pb.return_remaining_cents)}
                </p>
              </div>
              <div className="flex items-center gap-2">
                {pb.return_cash_transaction_id && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => setReconcileReturnId(pb.return_cash_transaction_id ?? 0)}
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
            <div className="space-y-1">
              <Label htmlFor="rec-observed-net">Observed Net (cents)</Label>
              <Input
                id="rec-observed-net"
                type="number"
                value={observedNet}
                onChange={(e) => setObservedNet(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="rec-observed-on">Observed On</Label>
              <Input
                id="rec-observed-on"
                type="date"
                value={observedOn}
                onChange={(e) => setObservedOn(e.target.value)}
              />
            </div>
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
              disabled={activeReturnId === 0}
              onClick={() => previewMutation.mutate()}
            >
              {t.previewReconciliation}
            </Button>
            {plan?.status === "ready" && plan.digest && (
              <Button onClick={() => applyMutation.mutate()}>{t.applyReconciliation}</Button>
            )}
          </div>
          {plan && (
            <div className="rounded-md bg-muted/50 p-3 text-xs">
              Status: <strong>{plan.status}</strong> | Delta: {formatCents(plan.delta_cents)} | Safe
              Date: {plan.installment_date ?? "N/A"}
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
