import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarDays, Pencil, Plus, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { BulkActionBar } from "@/components/BulkActionBar";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { ModalDialog } from "@/components/ModalDialog";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  attachSubscriptionTransactionsApi,
  createCardTransactionApi,
  deleteCardTransactionApi,
  fetchCardTransaction,
  listCardTransactions,
  listCategories,
  listEntities,
  listSubscriptions,
  listUserCards,
  toggleCardInstallmentPaidApi,
  updateCardTransactionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { CardTransactionDto } from "@/types/generated/CardTransactionDto";

type PaidFilter = "all" | "paid" | "unpaid";

export function CardTransactionsPage({
  externalModalOpen,
  onExternalModalOpenChange,
}: {
  externalModalOpen?: boolean;
  onExternalModalOpenChange?: (open: boolean) => void;
} = {}) {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { locale } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const readCardUrlParams = () => {
    if (typeof window === "undefined") {
      return { cardId: "", categoryId: "", entityId: "" };
    }
    const qs = new URLSearchParams(window.location.search);
    return {
      cardId: qs.get("user_card_id") ?? "",
      categoryId: qs.get("category_id") ?? "",
      entityId: qs.get("entity_id") ?? "",
    };
  };

  const initialCardParams = readCardUrlParams();
  const [filterCardId, setFilterCardId] = useState(initialCardParams.cardId);
  const [filterCategoryId, setFilterCategoryId] = useState(initialCardParams.categoryId);
  const [filterEntityId, setFilterEntityId] = useState(initialCardParams.entityId);
  const [search, setSearch] = useState("");
  const [paidFilter, setPaidFilter] = useState<PaidFilter>("all");
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [filterMonth, setFilterMonth] = useState<number | null>(null);
  const [showMonthGrid, setShowMonthGrid] = useState(false);

  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [checkedIds, setCheckedIds] = useState<number[]>([]);

  const [internalModalOpen, setInternalModalOpen] = useState(false);
  const modalOpen = externalModalOpen ?? internalModalOpen;
  const setModalOpen = (next: boolean) => {
    setInternalModalOpen(next);
    onExternalModalOpenChange?.(next);
  };

  const [editingTx, setEditingTx] = useState<CardTransactionDto | null>(null);
  const [userCardId, setUserCardId] = useState(initialCardParams.cardId);
  const [description, setDescription] = useState("");
  const [date, setDate] = useState(() => todayIsoDate());
  const [priceCents, setPriceCents] = useState(-5000);
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [entityIds, setEntityIds] = useState<number[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);

  useEffect(() => {
    const next = readCardUrlParams();
    setFilterCardId(next.cardId);
    setFilterCategoryId(next.categoryId);
    setFilterEntityId(next.entityId);
    if (next.cardId) {
      setUserCardId(next.cardId);
    }
  }, [typeof window !== "undefined" ? window.location.search : ""]);

  const cardsQuery = useQuery({ queryKey: ["user_cards"], queryFn: listUserCards });
  const listQuery = useQuery({
    queryKey: [
      "card_transactions",
      filterCardId,
      filterCategoryId,
      filterEntityId,
      search,
      paidFilter,
      filterMonth !== null ? filterYear : null,
      filterMonth,
    ],
    queryFn: () =>
      listCardTransactions({
        user_card_id: filterCardId ? Number(filterCardId) : undefined,
        category_id: filterCategoryId ? Number(filterCategoryId) : undefined,
        entity_id: filterEntityId ? Number(filterEntityId) : undefined,
        search: search.trim() || undefined,
        paid: paidFilter === "all" ? undefined : paidFilter === "paid",
        year: filterMonth !== null ? filterYear : undefined,
        month: filterMonth ?? undefined,
      }),
  });
  const detailQuery = useQuery({
    queryKey: ["card_transaction", selectedId],
    queryFn: () => fetchCardTransaction(selectedId!),
    enabled: selectedId !== null,
  });
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });
  const subscriptionsQuery = useQuery({
    queryKey: ["subscriptions"],
    queryFn: () => listSubscriptions(),
  });

  const cards = Array.isArray(cardsQuery.data) ? cardsQuery.data : [];
  const transactions = Array.isArray(listQuery.data?.transactions)
    ? listQuery.data.transactions
    : [];
  const categories = Array.isArray(categoriesQuery.data?.categories)
    ? categoriesQuery.data.categories
    : [];
  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];
  const subscriptions = Array.isArray(subscriptionsQuery.data?.subscriptions)
    ? subscriptionsQuery.data.subscriptions
    : [];

  const activeCardId = userCardId ? Number(userCardId) : (cards[0]?.id ?? 0);
  const selectedCard = cards.find((c) => c.id === activeCardId);
  const isNonCredit = selectedCard ? selectedCard.card_kind !== "credit" : false;

  const countsByMonth = useMemo(() => {
    const counts: Record<number, number> = {};
    for (const tx of transactions) {
      if (tx.year === filterYear) {
        counts[tx.month] = (counts[tx.month] ?? 0) + 1;
      }
    }
    return counts;
  }, [transactions, filterYear]);

  const totalFilteredCents = useMemo(
    () => transactions.reduce((acc, tx) => acc + tx.price, 0),
    [transactions],
  );

  const selectedSumCents = useMemo(
    () =>
      transactions
        .filter((tx) => checkedIds.includes(tx.id))
        .reduce((acc, tx) => acc + tx.price, 0),
    [transactions, checkedIds],
  );

  const periodLabel =
    filterMonth !== null
      ? `${filterYear}-${String(filterMonth).padStart(2, "0")}`
      : t.allMonths;

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const openCreateModal = () => {
    setEditingTx(null);
    setDescription("");
    setDate(todayIsoDate());
    setPriceCents(-5000);
    setInstallmentsCount("1");
    if (filterCardId) setUserCardId(filterCardId);
    setCategoryIds([]);
    setEntityIds([]);
    setModalOpen(true);
  };

  const openEditModal = (tx: CardTransactionDto) => {
    setEditingTx(tx);
    setUserCardId(String(tx.user_card_id));
    setDescription(tx.description);
    setDate(tx.date);
    setPriceCents(tx.price);
    setInstallmentsCount(String(tx.card_installments_count));
    setModalOpen(true);
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (editingTx) {
        return updateCardTransactionApi(editingTx.id, {
          description: description.trim(),
          date,
          price: priceCents,
          user_card_id: activeCardId,
          historical_correction_confirmation: editingTx.paid,
        });
      }
      return createCardTransactionApi({
        user_card_id: activeCardId,
        description: description.trim(),
        date,
        price: priceCents,
        installments_count: isNonCredit ? 1 : Number(installmentsCount) || 1,
        category_ids: categoryIds,
        entity_ids: entityIds,
      });
    },
    onSuccess: async (res) => {
      setErrorText(null);
      setSelectedId(res.transaction.id);
      setModalOpen(false);
      notifySuccess(t.savedNotice);
      await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
      await queryClient.invalidateQueries({ queryKey: ["card_transaction", res.transaction.id] });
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

  const bulkPayMutation = useMutation({
    mutationFn: async () => {
      for (const txId of checkedIds) {
        const detail = await fetchCardTransaction(txId);
        const target =
          detail.installments.find((i) => !i.paid) ?? detail.installments[0];
        if (target) {
          await toggleCardInstallmentPaidApi(txId, target.id);
        }
      }
    },
    onSuccess: async () => {
      setCheckedIds([]);
      await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
      notifySuccess(t.savedNotice);
    },
    onError: handleApiError,
  });

  const bulkSubscribeMutation = useMutation({
    mutationFn: (subscriptionId: number) =>
      attachSubscriptionTransactionsApi(subscriptionId, {
        transactions: checkedIds.map((id) => ({
          transactable_type: "CardTransaction",
          transactable_id: id,
        })),
      }),
    onSuccess: async () => {
      setCheckedIds([]);
      await queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
      notifySuccess(t.savedNotice);
    },
    onError: handleApiError,
  });

  const handleSubmitModal = (event: FormEvent) => {
    event.preventDefault();
    if (!description.trim() || !activeCardId) return;
    saveMutation.mutate();
  };

  const toggleNumber = (list: number[], setList: (next: number[]) => void, id: number) => {
    setList(list.includes(id) ? list.filter((item) => item !== id) : [...list, id]);
  };

  return (
    <div className="w-full space-y-4">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2 pb-3">
          <div>
            <CardTitle>{t.cardTxTitle}</CardTitle>
            <MonthYearHeader periodLabel={periodLabel} totalCents={totalFilteredCents} />
          </div>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => setShowMonthGrid((v) => !v)}
            >
              <CalendarDays className="h-4 w-4" />
              {t.toggleFiltersLabel}
            </Button>
            <Button type="button" onClick={openCreateModal} disabled={!activeCardId}>
              <Plus className="h-4 w-4" />
              {t.newTransaction}
            </Button>
          </div>
        </CardHeader>

        <CardContent className="space-y-4">
          {showMonthGrid && (
            <MonthYearSelector
              year={filterYear}
              month={filterMonth}
              years={[filterYear - 1, filterYear, filterYear + 1]}
              countsByMonth={countsByMonth}
              onChangeYear={(y) => {
                setFilterYear(y);
                setFilterMonth(null);
              }}
              onSelectMonth={setFilterMonth}
              onSelectAll={() => setFilterMonth(null)}
            />
          )}

          {(filterCategoryId || filterEntityId) && (
            <div className="flex flex-wrap items-center gap-2 text-xs">
              {filterCategoryId && <Badge variant="secondary">Category #{filterCategoryId}</Badge>}
              {filterEntityId && <Badge variant="secondary">Entity #{filterEntityId}</Badge>}
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => {
                  setFilterCategoryId("");
                  setFilterEntityId("");
                  navigate("/card-transactions");
                }}
              >
                <X className="h-3 w-3" />
                Clear
              </Button>
            </div>
          )}

          {/* Card + Search + Paid State Filter Toolbar */}
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/20 p-2.5">
            <div className="flex flex-wrap items-center gap-2">
              <select
                aria-label={t.cardLabel}
                className="flex h-9 rounded-md border border-border bg-background px-3 py-1 text-sm"
                value={filterCardId}
                onChange={(e) => setFilterCardId(e.target.value)}
              >
                <option value="">{t.allCardsLabel}</option>
                {cards.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
              <Input
                className="max-w-xs"
                placeholder={t.searchPlaceholder}
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>

            <div className="flex items-center gap-1" role="group" aria-label="Paid status filter">
              {(["all", "paid", "unpaid"] as const).map((state) => {
                const label =
                  state === "all"
                    ? t.filterAll
                    : state === "paid"
                      ? t.filterPaid
                      : t.filterUnpaid;
                return (
                  <Button
                    key={state}
                    type="button"
                    size="sm"
                    variant={paidFilter === state ? "default" : "outline"}
                    onClick={() => setPaidFilter(state)}
                  >
                    {label}
                  </Button>
                );
              })}
            </div>
          </div>

          <BulkActionBar
            selectedIds={checkedIds}
            selectedSumCents={selectedSumCents}
            totalRowCount={transactions.length}
            pending={bulkPayMutation.isPending || bulkSubscribeMutation.isPending}
            subscriptions={subscriptions}
            onSelectAll={() => setCheckedIds(transactions.map((tx) => tx.id))}
            onClearSelection={() => setCheckedIds([])}
            onBulkPay={() => bulkPayMutation.mutate()}
            onBulkAttachSubscription={(id) => bulkSubscribeMutation.mutate(id)}
          />

          <ul className="divide-y divide-border rounded-md border border-border">
            {transactions.length === 0 && (
              <li className="p-4 text-sm text-muted-foreground">{t.noTransactions}</li>
            )}
            {transactions.map((tx) => {
              const checked = checkedIds.includes(tx.id);
              return (
                <li
                  key={tx.id}
                  className="flex flex-wrap items-center justify-between gap-2 p-3 text-sm"
                >
                  <div className="flex items-start gap-2.5">
                    <input
                      type="checkbox"
                      aria-label={`Select ${tx.description}`}
                      checked={checked}
                      onChange={() => toggleNumber(checkedIds, setCheckedIds, tx.id)}
                      className="mt-1 h-4 w-4 rounded border-border"
                    />
                    <div>
                      <div className="flex flex-wrap items-center gap-2 font-medium">
                        <span>{tx.description}</span>
                        <Badge variant="outline">
                          {String(tx.month).padStart(2, "0")}/{tx.year}
                        </Badge>
                        <Badge variant={tx.paid ? "secondary" : "outline"}>
                          {tx.paid ? t.paidBadge : t.unpaidBadge}
                        </Badge>
                      </div>
                      <div className="text-xs text-muted-foreground">
                        {tx.date} · {formatCents(tx.price, intlLocale)} · x
                        {tx.card_installments_count}
                      </div>
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Button size="sm" variant="outline" onClick={() => openEditModal(tx)}>
                      <Pencil className="h-3.5 w-3.5" />
                      {t.editLabel}
                    </Button>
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
                      <Trash2 className="h-3.5 w-3.5" />
                      {tx.paid ? t.confirmHistoryDelete : t.deleteItem}
                    </Button>
                  </div>
                </li>
              );
            })}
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
                      {t.togglePaid}
                    </Button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </CardContent>
      </Card>

      <MobileFloatingNav onCreate={openCreateModal} />

      <ModalDialog
        open={modalOpen}
        title={editingTx ? t.editLabel : t.newTransaction}
        onClose={() => setModalOpen(false)}
      >
        <form className="space-y-4" onSubmit={handleSubmitModal}>
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="card-tx-card">{t.cardLabel}</Label>
              <select
                id="card-tx-card"
                className="flex h-9 w-full rounded-md border border-border bg-background px-3 py-1 text-sm"
                value={activeCardId || ""}
                onChange={(e) => setUserCardId(e.target.value)}
              >
                {cards.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name} ({c.card_kind})
                  </option>
                ))}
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

            <DatetimePickerInput
              id="card-tx-date"
              label={t.dateLabel}
              value={date}
              onChange={setDate}
              required
            />

            <CurrencyInput
              id="card-tx-price"
              label={t.amountLabel}
              valueCents={priceCents}
              onChangeCents={setPriceCents}
            />

            {!editingTx && (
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
            )}
          </div>

          {!editingTx && (categories.length > 0 || entities.length > 0) && (
            <div className="flex flex-wrap gap-1.5 text-xs">
              {categories.map((cat) => (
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
              {entities.map((ent) => (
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
          )}

          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setModalOpen(false)}>
              {t.closeLabel}
            </Button>
            <Button type="submit" disabled={!activeCardId || saveMutation.isPending}>
              {editingTx ? t.saveChanges : t.createTransaction}
            </Button>
          </div>
        </form>
      </ModalDialog>
    </div>
  );
}
