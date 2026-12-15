import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  createCashTransactionApi,
  deleteCashTransactionApi,
  fetchCashTransaction,
  listCategories,
  listCashTransactions,
  listEntities,
  listUserBankAccounts,
  toggleCashInstallmentPaidApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function CashTransactionsPage() {
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [description, setDescription] = useState("");
  const [date, setDate] = useState("2027-02-01");
  const [priceCents, setPriceCents] = useState("-10000");
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [bankAccountId, setBankAccountId] = useState("");
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [entityIds, setEntityIds] = useState<number[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);

  const listQuery = useQuery({
    queryKey: ["cash_transactions", search],
    queryFn: () => listCashTransactions({ search: search.trim() || undefined }),
  });

  const detailQuery = useQuery({
    queryKey: ["cash_transaction", selectedId],
    queryFn: () => fetchCashTransaction(selectedId!),
    enabled: selectedId !== null,
  });

  const accountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
  });

  const categoriesQuery = useQuery({
    queryKey: ["categories"],
    queryFn: listCategories,
  });

  const entitiesQuery = useQuery({
    queryKey: ["entities"],
    queryFn: listEntities,
  });

  const handleApiError = (err: unknown) => {
    if (err instanceof ApiClientError) {
      setErrorText(translateErrorKey(locale, err.body.error_key));
    } else {
      setErrorText(translateErrorKey(locale));
    }
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createCashTransactionApi({
        description: description.trim(),
        date,
        price: Number(priceCents),
        installments_count: Number(installmentsCount) || 1,
        user_bank_account_id: bankAccountId ? Number(bankAccountId) : null,
        category_ids: categoryIds,
        entity_ids: entityIds,
      }),
    onSuccess: async (res) => {
      setErrorText(null);
      setDescription("");
      setSelectedId(res.transaction.id);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
    },
    onError: handleApiError,
  });

  const togglePaidMutation = useMutation({
    mutationFn: ({ txId, instId }: { txId: number; instId: number }) =>
      toggleCashInstallmentPaidApi(txId, instId),
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
      await queryClient.invalidateQueries({ queryKey: ["cash_transaction", selectedId] });
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, confirmHistory }: { id: number; confirmHistory: boolean }) =>
      deleteCashTransactionApi(id, confirmHistory),
    onSuccess: async () => {
      setErrorText(null);
      setSelectedId(null);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
    },
    onError: handleApiError,
  });

  const handleCreate = (event: FormEvent) => {
    event.preventDefault();
    if (!description.trim()) return;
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
          <CardTitle>{t.cashTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="grid gap-3 sm:grid-cols-4" onSubmit={handleCreate}>
            <div className="space-y-1 sm:col-span-2">
              <Label htmlFor="cash-desc">{t.descriptionLabel}</Label>
              <Input
                id="cash-desc"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cash-date">{t.dateLabel}</Label>
              <Input
                id="cash-date"
                type="date"
                value={date}
                onChange={(e) => setDate(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cash-price">{t.amountCentsLabel}</Label>
              <Input
                id="cash-price"
                type="number"
                value={priceCents}
                onChange={(e) => setPriceCents(e.target.value)}
                required
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cash-inst">{t.installmentsLabel}</Label>
              <Input
                id="cash-inst"
                type="number"
                min={1}
                value={installmentsCount}
                onChange={(e) => setInstallmentsCount(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cash-bank">{t.bankAccountLabel}</Label>
              <select
                id="cash-bank"
                className="flex h-9 w-full rounded-md border border-input bg-background px-3 py-1 text-sm"
                value={bankAccountId}
                onChange={(e) => setBankAccountId(e.target.value)}
              >
                <option value="">-</option>
                {Array.isArray(accountsQuery.data)
                  ? accountsQuery.data.map((acc) => (
                      <option key={acc.id} value={acc.id}>
                        {acc.name ?? `#${acc.id}`}
                      </option>
                    ))
                  : null}
              </select>
            </div>
            <div className="flex flex-wrap items-end gap-2 sm:col-span-2">
              <Button type="submit" disabled={createMutation.isPending}>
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

          <Input
            placeholder={t.searchPlaceholder}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />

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
                    <Badge variant={tx.paid ? "secondary" : "outline"}>
                      {tx.paid ? t.paidBadge : t.unpaidBadge}
                    </Badge>
                    {tx.cash_installments_count > 1 && (
                      <Badge variant="outline">x{tx.cash_installments_count}</Badge>
                    )}
                  </div>
                  <div className="text-xs text-muted-foreground">
                    {tx.date} · {formatCents(tx.price, intlLocale)}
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
                      #{inst.number} · {inst.date} · {formatCents(inst.price, intlLocale)}
                      {inst.balance !== null && ` (${formatCents(inst.balance, intlLocale)})`}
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
