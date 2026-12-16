import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarDays, Pencil, Plus, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { AllocationMutationModal } from "@/components/AllocationMutationModal";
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
  createCashTransactionApi,
  deleteCashTransactionApi,
  fetchCashTransaction,
  listCashTransactions,
  listCategories,
  listEntities,
  listSubscriptions,
  listUserBankAccounts,
  toggleCashInstallmentPaidApi,
  updateCashTransactionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { CashTransactionDto } from "@/types/generated/CashTransactionDto";

type PaidFilter = "all" | "paid" | "unpaid";

export function CashTransactionsPage({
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

  const readCashUrlParams = () => {
    if (typeof window === "undefined") {
      return { accountId: "", categoryId: "", entityId: "" };
    }
    const qs = new URLSearchParams(window.location.search);
    return {
      accountId: qs.get("user_bank_account_id") ?? "",
      categoryId: qs.get("category_id") ?? "",
      entityId: qs.get("entity_id") ?? "",
    };
  };

  const initialParams = readCashUrlParams();
  const [filterAccountId, setFilterAccountId] = useState(initialParams.accountId);
  const [filterCategoryId, setFilterCategoryId] = useState(initialParams.categoryId);
  const [filterEntityId, setFilterEntityId] = useState(initialParams.entityId);

  const [search, setSearch] = useState("");
  const [paidFilter, setPaidFilter] = useState<PaidFilter>("all");
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [filterMonth, setFilterMonth] = useState<number | null>(null);
  const [showMonthGrid, setShowMonthGrid] = useState(false);

  useEffect(() => {
    const next = readCashUrlParams();
    setFilterAccountId(next.accountId);
    setFilterCategoryId(next.categoryId);
    setFilterEntityId(next.entityId);
  }, [typeof window !== "undefined" ? window.location.search : ""]);

  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [checkedIds, setCheckedIds] = useState<number[]>([]);
  const [allocationsOpen, setAllocationsOpen] = useState(false);

  const [internalModalOpen, setInternalModalOpen] = useState(false);
  const modalOpen = externalModalOpen ?? internalModalOpen;
  const setModalOpen = (next: boolean) => {
    setInternalModalOpen(next);
    onExternalModalOpenChange?.(next);
  };

  const [editingTx, setEditingTx] = useState<CashTransactionDto | null>(null);
  const [description, setDescription] = useState("");
  const [date, setDate] = useState(() => todayIsoDate());
  const [priceCents, setPriceCents] = useState(-10000);
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [bankAccountId, setBankAccountId] = useState("");
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [entityIds, setEntityIds] = useState<number[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);

  const listQuery = useQuery({
    queryKey: [
      "cash_transactions",
      filterAccountId,
      filterCategoryId,
      filterEntityId,
      search,
      paidFilter,
      filterMonth !== null ? filterYear : null,
      filterMonth,
    ],
    queryFn: () =>
      listCashTransactions({
        user_bank_account_id: filterAccountId ? Number(filterAccountId) : undefined,
        category_id: filterCategoryId ? Number(filterCategoryId) : undefined,
        entity_id: filterEntityId ? Number(filterEntityId) : undefined,
        search: search.trim() || undefined,
        paid: paidFilter === "all" ? undefined : paidFilter === "paid",
        year: filterMonth !== null ? filterYear : undefined,
        month: filterMonth ?? undefined,
      }),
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
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });
  const subscriptionsQuery = useQuery({
    queryKey: ["subscriptions"],
    queryFn: () => listSubscriptions(),
  });

  const transactions = Array.isArray(listQuery.data?.transactions)
    ? listQuery.data.transactions
    : [];
  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const categories = Array.isArray(categoriesQuery.data?.categories)
    ? categoriesQuery.data.categories
    : [];
  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];
  const subscriptions = Array.isArray(subscriptionsQuery.data?.subscriptions)
    ? subscriptionsQuery.data.subscriptions
    : [];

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
    setPriceCents(-10000);
    setInstallmentsCount("1");
    setBankAccountId("");
    setCategoryIds([]);
    setEntityIds([]);
    setModalOpen(true);
  };

  const openEditModal = (tx: CashTransactionDto) => {
    setEditingTx(tx);
    setDescription(tx.description);
    setDate(tx.date);
    setPriceCents(tx.price);
    setInstallmentsCount(String(tx.cash_installments_count));
    setBankAccountId(tx.user_bank_account_id ? String(tx.user_bank_account_id) : "");
    setCategoryIds([]);
    setEntityIds([]);
    setModalOpen(true);
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (editingTx) {
        return updateCashTransactionApi(editingTx.id, {
          description: description.trim(),
          date,
          price: priceCents,
          user_bank_account_id: bankAccountId ? Number(bankAccountId) : null,
          historical_correction_confirmation: editingTx.paid,
        });
      }
      return createCashTransactionApi({
        description: description.trim(),
        date,
        price: priceCents,
        installments_count: Number(installmentsCount) || 1,
        user_bank_account_id: bankAccountId ? Number(bankAccountId) : null,
        category_ids: categoryIds,
        entity_ids: entityIds,
      });
    },
    onSuccess: async (res) => {
      setErrorText(null);
      setSelectedId(res.transaction.id);
      setModalOpen(false);
      notifySuccess(t.savedNotice);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
      await queryClient.invalidateQueries({ queryKey: ["cash_transaction", res.transaction.id] });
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

  const bulkPayMutation = useMutation({
    mutationFn: async () => {
      for (const txId of checkedIds) {
        const detail = await fetchCashTransaction(txId);
        const target =
          detail.installments.find((i) => !i.paid) ?? detail.installments[0];
        if (target) {
          await toggleCashInstallmentPaidApi(txId, target.id);
        }
      }
    },
    onSuccess: async () => {
      setCheckedIds([]);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
      notifySuccess(t.savedNotice);
    },
    onError: handleApiError,
  });

  const bulkTransferMutation = useMutation({
    mutationFn: async (targetBankId: number) => {
      for (const txId of checkedIds) {
        await updateCashTransactionApi(txId, {
          user_bank_account_id: targetBankId,
        });
      }
    },
    onSuccess: async () => {
      setCheckedIds([]);
      await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
      notifySuccess(t.savedNotice);
    },
    onError: handleApiError,
  });

  const bulkSubscribeMutation = useMutation({
    mutationFn: (subscriptionId: number) =>
      attachSubscriptionTransactionsApi(subscriptionId, {
        transactions: checkedIds.map((id) => ({
          transactable_type: "CashTransaction",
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
    if (!description.trim()) return;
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
            <CardTitle>{t.cashTitle}</CardTitle>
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
            <Button type="button" onClick={openCreateModal}>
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

          {(filterAccountId || filterCategoryId || filterEntityId) && (
            <div className="flex flex-wrap items-center gap-2 text-xs">
              {filterAccountId && <Badge variant="secondary">Account #{filterAccountId}</Badge>}
              {filterCategoryId && <Badge variant="secondary">Category #{filterCategoryId}</Badge>}
              {filterEntityId && <Badge variant="secondary">Entity #{filterEntityId}</Badge>}
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => {
                  setFilterAccountId("");
                  setFilterCategoryId("");
                  setFilterEntityId("");
                  navigate("/cash");
                }}
              >
                <X className="h-3 w-3" />
                Clear
              </Button>
            </div>
          )}

          {/* Filter & Paid State Toolbar */}
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-muted/20 p-2.5">
            <Input
              className="max-w-xs"
              placeholder={t.searchPlaceholder}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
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
            pending={
              bulkPayMutation.isPending ||
              bulkTransferMutation.isPending ||
              bulkSubscribeMutation.isPending
            }
            bankAccounts={accounts}
            subscriptions={subscriptions}
            onSelectAll={() => setCheckedIds(transactions.map((tx) => tx.id))}
            onClearSelection={() => setCheckedIds([])}
            onBulkPay={() => bulkPayMutation.mutate()}
            onBulkTransferBankAccount={(id) => bulkTransferMutation.mutate(id)}
            onBulkAttachSubscription={(id) => bulkSubscribeMutation.mutate(id)}
            onOpenAllocations={() => setAllocationsOpen(true)}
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
                  data-tx-row
                  data-paid={String(tx.paid)}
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
                        <span className="cash_transaction_description">{tx.description}</span>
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
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => openEditModal(tx)}
                    >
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
            <div className="space-y-1 sm:col-span-2">
              <Label htmlFor="cash-desc">{t.descriptionLabel}</Label>
              <Input
                id="cash-desc"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                required
              />
            </div>

            <DatetimePickerInput
              id="cash-date"
              label={t.dateLabel}
              value={date}
              onChange={setDate}
              required
            />

            <CurrencyInput
              id="cash-price"
              label={t.amountLabel}
              valueCents={priceCents}
              onChangeCents={setPriceCents}
            />

            {!editingTx && (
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
            )}

            <div className="space-y-1">
              <Label htmlFor="cash-bank">{t.bankAccountLabel}</Label>
              <select
                id="cash-bank"
                className="flex h-9 w-full rounded-md border border-border bg-background px-3 py-1 text-sm"
                value={bankAccountId}
                onChange={(e) => setBankAccountId(e.target.value)}
              >
                <option value="">-</option>
                {accounts.map((acc) => (
                  <option key={acc.id} value={acc.id}>
                    {acc.name ?? `#${acc.id}`}
                  </option>
                ))}
              </select>
            </div>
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
            <Button type="submit" disabled={saveMutation.isPending}>
              {editingTx ? t.saveChanges : t.createTransaction}
            </Button>
          </div>
        </form>
      </ModalDialog>

      <AllocationMutationModal
        open={allocationsOpen}
        ownerType="CashTransaction"
        ownerIds={checkedIds}
        selectedRowCount={checkedIds.length}
        categories={categories}
        entities={entities}
        onClose={() => setAllocationsOpen(false)}
        onApplied={async () => {
          setCheckedIds([]);
          await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
        }}
      />
    </div>
  );
}
