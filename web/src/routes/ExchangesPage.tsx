import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  deleteEntityTransactionApi,
  listCashTransactions,
  listEntities,
  listEntityTransactions,
  upsertEntityTransactionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function ExchangesPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [selectedCashId, setSelectedCashId] = useState<string>("");
  const [entityId, setEntityId] = useState<string>("");
  const [price, setPrice] = useState("-1000");
  const [returnPrice, setReturnPrice] = useState("1000");
  const [exchangeType, setExchangeType] = useState<"monetary" | "non_monetary">("monetary");
  const [boundType, setBoundType] = useState<"standalone" | "card_bound">("standalone");
  const [exchangeDate, setExchangeDate] = useState("2027-02-20");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const cashQuery = useQuery({
    queryKey: ["cash-transactions"],
    queryFn: () => listCashTransactions(),
  });
  const entitiesQuery = useQuery({
    queryKey: ["entities"],
    queryFn: () => listEntities(),
  });

  const activeCashId = Number(selectedCashId) || cashQuery.data?.transactions[0]?.id || 0;
  const activeEntityId = Number(entityId) || entitiesQuery.data?.entities[0]?.id || 0;

  const etQuery = useQuery({
    queryKey: ["entity-transactions", "CashTransaction", activeCashId],
    queryFn: () => listEntityTransactions("CashTransaction", activeCashId),
    enabled: activeCashId > 0,
  });

  const upsertMutation = useMutation({
    mutationFn: () =>
      upsertEntityTransactionApi({
        transactable_type: "CashTransaction",
        transactable_id: activeCashId,
        entity_id: activeEntityId,
        price: Number(price),
        price_to_be_returned: Number(returnPrice),
        exchanges:
          exchangeType === "monetary"
            ? [
                {
                  bound_type: boundType,
                  exchange_type: "monetary",
                  price: Number(returnPrice),
                  date: exchangeDate,
                },
              ]
            : [
                {
                  bound_type: "standalone",
                  exchange_type: "non_monetary",
                  price: 0,
                  date: exchangeDate,
                },
              ],
      }),
    onSuccess: () => {
      setErrorMessage(null);
      void queryClient.invalidateQueries({
        queryKey: ["entity-transactions", "CashTransaction", activeCashId],
      });
      if (view === "new") navigate("/exchanges");
    },
    onError: (err) => {
      setErrorMessage(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteEntityTransactionApi(id),
    onSuccess: () => {
      setErrorMessage(null);
      void queryClient.invalidateQueries({
        queryKey: ["entity-transactions", "CashTransaction", activeCashId],
      });
      if (view === "new") navigate("/exchanges");
    },
    onError: (err) => {
      setErrorMessage(
        err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
      );
    },
  });

  if (view === "new") {
    return (
      <FormScreenShell title={t.newExchange} backTo="/exchanges" errorText={errorMessage}>
        <div className="space-y-4">
          <div className="grid gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="exchange-cash-tx">Source Cash Transaction</Label>
              <select
                id="exchange-cash-tx"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={activeCashId || ""}
                onChange={(e) => setSelectedCashId(e.target.value)}
              >
                {(cashQuery.data?.transactions ?? []).map((tx) => (
                  <option key={tx.id} value={tx.id}>
                    {tx.description} ({formatCents(tx.price)})
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="exchange-entity">Entity</Label>
              <select
                id="exchange-entity"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={activeEntityId || ""}
                onChange={(e) => setEntityId(e.target.value)}
              >
                {(entitiesQuery.data?.entities ?? []).map((ent) => (
                  <option key={ent.id} value={ent.id}>
                    {ent.entity_name}
                  </option>
                ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="exchange-type">Type</Label>
              <select
                id="exchange-type"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={exchangeType}
                onChange={(e) =>
                  setExchangeType(e.target.value === "non_monetary" ? "non_monetary" : "monetary")
                }
              >
                <option value="monetary">monetary</option>
                <option value="non_monetary">non_monetary</option>
              </select>
            </div>
          </div>

          <div className="grid gap-3 md:grid-cols-4">
            <div className="space-y-1">
              <Label htmlFor="exchange-price">Share Price (cents)</Label>
              <Input
                id="exchange-price"
                type="number"
                value={price}
                onChange={(e) => setPrice(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="exchange-return">Return Price (cents)</Label>
              <Input
                id="exchange-return"
                type="number"
                value={returnPrice}
                onChange={(e) => setReturnPrice(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="exchange-bound">Bound Type</Label>
              <select
                id="exchange-bound"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
                value={boundType}
                onChange={(e) =>
                  setBoundType(e.target.value === "card_bound" ? "card_bound" : "standalone")
                }
              >
                <option value="standalone">standalone</option>
                <option value="card_bound">card_bound</option>
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="exchange-date">{t.dateLabel}</Label>
              <Input
                id="exchange-date"
                type="date"
                value={exchangeDate}
                onChange={(e) => setExchangeDate(e.target.value)}
              />
            </div>
          </div>

          <Button
            disabled={activeCashId === 0 || activeEntityId === 0 || upsertMutation.isPending}
            onClick={() => upsertMutation.mutate()}
          >
            Save Split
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
            {t.exchangesTitle}{" "}
            <span className="text-xs font-normal text-muted-foreground">
              ({etQuery.data?.entity_transactions.length ?? 0})
            </span>
          </CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Source Cash Transaction"
              className="rounded-md border border-input bg-background px-3 py-1.5 text-sm"
              value={activeCashId || ""}
              onChange={(e) => setSelectedCashId(e.target.value)}
            >
              {(cashQuery.data?.transactions ?? []).map((tx) => (
                <option key={tx.id} value={tx.id}>
                  {tx.description} ({formatCents(tx.price)})
                </option>
              ))}
            </select>
            <IndexActionLink to="/exchanges/new" label={t.newExchange} />
          </div>
        </CardHeader>
        <CardContent className="space-y-3">
          {errorMessage && (
            <p className="text-sm text-destructive" role="alert">
              {errorMessage}
            </p>
          )}
          {(etQuery.data?.entity_transactions ?? []).map((et) => (
            <div
              key={et.id}
              className="flex items-center justify-between rounded-md border border-border p-3"
            >
              <div className="space-y-1">
                <div className="flex items-center gap-2 font-medium">
                  <span>
                    {(entitiesQuery.data?.entities ?? []).find((e) => e.id === et.entity_id)
                      ?.entity_name ?? `Entity #${et.entity_id}`}
                  </span>
                  <Badge variant={et.status === "finished" ? "default" : "secondary"}>
                    {et.status}
                  </Badge>
                  <span className="text-xs text-muted-foreground">
                    Loan {et.loan_return_percentage}%
                  </span>
                </div>
                <p className="text-xs text-muted-foreground">
                  Share {formatCents(et.price)} / Return {formatCents(et.price_to_be_returned)} ({et.exchanges_count} exchanges)
                </p>
              </div>
              <Button
                variant="outline"
                size="sm"
                onClick={() => deleteMutation.mutate(et.id)}
              >
                {t.deleteItem}
              </Button>
            </div>
          ))}
        </CardContent>
      </Card>
    </div>
  );
}
