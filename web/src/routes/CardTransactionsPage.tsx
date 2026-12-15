import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  createCardTransactionApi,
  deleteCardTransactionApi,
  fetchCardTransaction,
  listCardTransactions,
  listCategories,
  listEntities,
  listUserCards,
  toggleCardInstallmentPaidApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function CardTransactionsPage() {
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const initialCardParam =
    typeof window !== "undefined"
      ? new URLSearchParams(window.location.search).get("user_card_id") ?? ""
      : "";

  const [filterCardId, setFilterCardId] = useState(initialCardParam);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [userCardId, setUserCardId] = useState(initialCardParam);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const next = new URLSearchParams(window.location.search).get("user_card_id") ?? "";
    setFilterCardId(next);
    if (next) {
      setUserCardId(next);
    }
  }, [typeof window !== "undefined" ? window.location.search : ""]);
  const [description, setDescription] = useState("");
  const [date, setDate] = useState("2027-02-01");
  const [priceCents, setPriceCents] = useState("-5000");
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [entityIds, setEntityIds] = useState<number[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);

  const cardsQuery = useQuery({
    queryKey: ["user_cards"],
    queryFn: listUserCards,
  });

  const listQuery = useQuery({
    queryKey: ["card_transactions", filterCardId],
    queryFn: () =>
      listCardTransactions({
        user_card_id: filterCardId ? Number(filterCardId) : undefined,
      }),
  });

  const detailQuery = useQuery({
    queryKey: ["card_transaction", selectedId],
    queryFn: () => fetchCardTransaction(selectedId!),
    enabled: selectedId !== null,
  });

  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });

  const activeCardId = userCardId ? Number(userCardId) : (cardsQuery.data?.[0]?.id ?? 0);
  const selectedCard = cardsQuery.data?.find((c) => c.id === activeCardId);
  const isNonCredit = selectedCard ? selectedCard.card_kind !== "credit" : false;

  const handleApiError = (err: unknown) => {
    if (err instanceof ApiClientError) {
      setErrorText(translateErrorKey(locale, err.body.error_key));
    } else {
      setErrorText(translateErrorKey(locale));
    }
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createCardTransactionApi({
        user_card_id: activeCardId,
        description: description.trim(),
        date,
        price: Number(priceCents),
        installments_count: isNonCredit ? 1 : Number(installmentsCount) || 1,
        category_ids: categoryIds,
        entity_ids: entityIds,
      }),
    onSuccess: async (res) => {
      setErrorText(null);
      setDescription("");
      setSelectedId(res.transaction.id);
      await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
    },
    onError: handleApiError,
  });

  const togglePaidMutation = useMutation({
    mutationFn: ({ txId, instId }: { txId: number; instId: number }) =>
      toggleCardInstallmentPaidApi(txId, instId),
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
      await queryClient.invalidateQueries({ queryKey: ["card_transaction", selectedId] });
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, confirmHistory }: { id: number; confirmHistory: boolean }) =>
      deleteCardTransactionApi(id, confirmHistory),
    onSuccess: async () => {
      setErrorText(null);
      setSelectedId(null);
      await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
    },
    onError: handleApiError,
  });

  const handleCreate = (event: FormEvent) => {
    event.preventDefault();
    if (!activeCardId || !description.trim()) return;
    createMutation.mutate();
  };

  const toggleNumber = (list: number[], setList: (next: number[]) => void, id: number) => {
    setList(list.includes(id) ? list.filter((item) => item !== id) : [...list, id]);
  };

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-4 py-8">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      <Card>
        <CardHeader>
          <CardTitle>{t.cardTxTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="grid gap-3 sm:grid-cols-4" onSubmit={handleCreate}>
            <div className="space-y-1">
              <Label htmlFor="card-tx-card">{t.cardLabel}</Label>
              <select
                id="card-tx-card"
                className="flex h-9 w-full rounded-md border border-input bg-background px-3 py-1 text-sm"
                value={activeCardId || ""}
                onChange={(e) => setUserCardId(e.target.value)}
              >
                {Array.isArray(cardsQuery.data)
                  ? cardsQuery.data.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name} ({c.card_kind})
                      </option>
                    ))
                  : null}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="card-tx-desc">{t.descriptionLabel}</Label>
              <Input
                id="card-tx-desc"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="card-tx-date">{t.dateLabel}</Label>
              <Input
                id="card-tx-date"
                type="date"
                value={date}
                onChange={(e) => setDate(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="card-tx-price">{t.amountCentsLabel}</Label>
              <Input
                id="card-tx-price"
                type="number"
                value={priceCents}
                onChange={(e) => setPriceCents(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="card-tx-inst">{t.installmentsLabel}</Label>
              <Input
                id="card-tx-inst"
                type="number"
                min={1}
                disabled={isNonCredit}
                value={isNonCredit ? "1" : installmentsCount}
                onChange={(e) => setInstallmentsCount(e.target.value)}
              />
            </div>
            <div className="flex items-end sm:col-span-3">
              <Button type="submit" disabled={!activeCardId || createMutation.isPending}>
                {t.createTransaction}
              </Button>
            </div>
          </form>

          {((Array.isArray(categoriesQuery.data?.categories)
            ? categoriesQuery.data.categories.length
            : 0) ||
            (Array.isArray(entitiesQuery.data?.entities)
              ? entitiesQuery.data.entities.length
              : 0)) ? (
            <div className="flex flex-wrap gap-2 text-xs">
              {(Array.isArray(categoriesQuery.data?.categories)
                ? categoriesQuery.data.categories
                : []
              ).map((cat) => (
                <button
                  key={`c-${cat.id}`}
                  type="button"
                  onClick={() => toggleNumber(categoryIds, setCategoryIds, cat.id)}
                  className={`rounded border px-2 py-1 ${
                    categoryIds.includes(cat.id)
                      ? "border-primary bg-primary text-primary-foreground"
                      : "border-border"
                  }`}
                >
                  {cat.category_name}
                </button>
              ))}
              {(Array.isArray(entitiesQuery.data?.entities)
                ? entitiesQuery.data.entities
                : []
              ).map((ent) => (
                <button
                  key={`e-${ent.id}`}
                  type="button"
                  onClick={() => toggleNumber(entityIds, setEntityIds, ent.id)}
                  className={`rounded border px-2 py-1 ${
                    entityIds.includes(ent.id)
                      ? "border-primary bg-primary text-primary-foreground"
                      : "border-border"
                  }`}
                >
                  @{ent.entity_name}
                </button>
              ))}
            </div>
          ) : null}

          <div className="flex items-center gap-2">
            <select
              aria-label={t.cardLabel}
              className="flex h-9 rounded-md border border-input bg-background px-3 py-1 text-sm"
              value={filterCardId}
              onChange={(e) => setFilterCardId(e.target.value)}
            >
              <option value="">All cards</option>
              {Array.isArray(cardsQuery.data)
                ? cardsQuery.data.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))
                : null}
            </select>
          </div>

          <ul className="divide-y divide-border rounded-md border border-border">
            {(Array.isArray(listQuery.data?.transactions)
              ? listQuery.data.transactions
              : []
            ).length === 0 && (
              <li className="p-4 text-sm text-muted-foreground">{t.noTransactions}</li>
            )}
            {(Array.isArray(listQuery.data?.transactions)
              ? listQuery.data.transactions
              : []
            ).map((tx) => (
              <li
                key={tx.id}
                className="flex flex-wrap items-center justify-between gap-2 p-3 text-sm"
              >
                <div>
                  <div className="flex items-center gap-2 font-medium">
                    <span>{tx.description}</span>
                    <Badge variant="outline">
                      {String(tx.month).padStart(2, "0")}/{tx.year}
                    </Badge>
                    <Badge variant={tx.paid ? "secondary" : "outline"}>
                      {tx.paid ? t.paidBadge : t.unpaidBadge}
                    </Badge>
                  </div>
                  <div className="text-xs text-muted-foreground">
                    {tx.date} · {formatCents(tx.price, intlLocale)} · x{tx.card_installments_count}
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => setSelectedId(selectedId === tx.id ? null : tx.id)}
                  >
                    {t.expandInstallments}
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() =>
                      deleteMutation.mutate({ id: tx.id, confirmHistory: tx.paid })
                    }
                  >
                    {tx.paid ? t.confirmHistoryDelete : t.deleteItem}
                  </Button>
                </div>
              </li>
            ))}
          </ul>

          {detailQuery.data && (
            <div className="space-y-2 rounded-md border border-border bg-muted/30 p-3">
              <div className="text-sm font-medium">{detailQuery.data.transaction.description}</div>
              <ul className="space-y-1 text-xs">
                {detailQuery.data.installments.map((inst) => (
                  <li key={inst.id} className="flex items-center justify-between gap-2">
                    <span>
                      #{inst.number} · {inst.date} · Bill {String(inst.month).padStart(2, "0")}/
                      {inst.year} · {formatCents(inst.price, intlLocale)}
                    </span>
                    <Button
                      size="sm"
                      variant={inst.paid ? "secondary" : "outline"}
                      onClick={() =>
                        togglePaidMutation.mutate({
                          txId: detailQuery.data.transaction.id,
                          instId: inst.id,
                        })
                      }
                    >
                      {inst.paid ? t.paidBadge : t.togglePaid}
                    </Button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </CardContent>
      </Card>
    </main>
  );
}
