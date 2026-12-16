import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUpDown, CalendarDays, Copy, Filter, Paperclip, Pencil, Plus, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AllocationMutationModal } from "@/components/AllocationMutationModal";
import { BulkActionBar } from "@/components/BulkActionBar";
import {
  CardAdvancedFilterModal,
  CardInstallmentRowActions,
  CategoryPopoverCell,
  CompositeBadgeCell,
  EntityPopoverCell,
  FiscalImportPeriodMenu,
  FloatingTotalBookmark,
  PayInAdvanceModal,
  resolveRowColorMode,
  rowColourStyle,
  type CardAdvancedFilterState,
} from "@/components/CardTransactionWidgets";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  attachSubscriptionTransactionsApi,
  createCardTransactionApi,
  deleteCardTransactionApi,
  fetchCardTransaction,
  listAttachments,
  listCardInstallmentIndex,
  listCategories,
  listEntities,
  listLineItems,
  listSubscriptions,
  listUserCards,
  payCardInAdvanceApi,
  toggleCardInstallmentPaidApi,
  updateCardTransactionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey, type Locale } from "@/lib/i18n";
import {
  formatCents,
  formatShorterDate,
  parseCurrencyToCents,
  todayIsoDate,
} from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { CardInstallmentIndexItemDto } from "@/types/generated/CardInstallmentIndexItemDto";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { PayInAdvanceWindowDto } from "@/types/generated/PayInAdvanceWindowDto";

type CardSortField = "installment_date" | "transaction_date" | "description" | "price";
type SortDirection = "asc" | "desc";

const DEFAULT_ADV_FILTERS: CardAdvancedFilterState = {
  paidFilter: "all",
  fromCtPrice: "",
  toCtPrice: "",
  fromPrice: "",
  toPrice: "",
  fromInstallmentsCount: "",
  toInstallmentsCount: "",
  exchangeBoundType: "all",
};

function readCardUrlParams(urlSearch?: string) {
  if (typeof window === "undefined" && urlSearch === undefined) {
    return {
      cardId: "",
      categoryIds: [] as string[],
      entityIds: [] as string[],
      duplicateFrom: undefined as number | undefined,
    };
  }
  const qs = new URLSearchParams(urlSearch ?? window.location.search);
  const catRaw = qs.get("category_id");
  const entRaw = qs.get("entity_id");
  const dupRaw = qs.get("duplicate_from");
  return {
    cardId: qs.get("user_card_id") ?? "",
    categoryIds: catRaw ? [catRaw] : [],
    entityIds: entRaw ? [entRaw] : [],
    duplicateFrom: dupRaw && Number.isFinite(Number(dupRaw)) ? Number(dupRaw) : undefined,
  };
}

function buildCategoryOptions(categories: CategoryDto[], locale: Locale): SelectOption[] {
  const activeIds = new Set(categories.map((c) => c.id));
  const childrenByParent = new Map<number, CategoryDto[]>();
  const roots: CategoryDto[] = [];

  for (const cat of categories) {
    if (cat.parent_category_id !== null && activeIds.has(cat.parent_category_id)) {
      const list = childrenByParent.get(cat.parent_category_id) ?? [];
      list.push(cat);
      childrenByParent.set(cat.parent_category_id, list);
    } else {
      roots.push(cat);
    }
  }

  const options: SelectOption[] = [];
  for (const root of roots) {
    options.push({
      value: String(root.id),
      label: translateCategoryName(root.category_name, root.built_in, locale),
      swatchColour: root.colour,
      swatchTextColour: root.resolved_text_colour,
    });
    for (const child of childrenByParent.get(root.id) ?? []) {
      options.push({
        value: String(child.id),
        label: translateCategoryName(child.category_name, child.built_in, locale),
        swatchColour: child.colour,
        swatchTextColour: child.resolved_text_colour,
        indent: true,
      });
    }
  }
  return options;
}

export function CardTransactionsPage({
  view = "index",
  transactionId,
  urlSearch,
}: {
  view?: "index" | "new" | "show" | "edit";
  transactionId?: number;
  urlSearch?: string;
} = {}) {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { locale, me } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPt = locale === "pt-BR";
  const rowColorMode = resolveRowColorMode(me?.preference?.row_color_mode);

  const initialParams = readCardUrlParams(urlSearch);
  const [filterCardId, setFilterCardId] = useState(initialParams.cardId);
  const [filterCategoryIds, setFilterCategoryIds] = useState<string[]>(initialParams.categoryIds);
  const [filterEntityIds, setFilterEntityIds] = useState<string[]>(initialParams.entityIds);
  const [search, setSearch] = useState("");
  const [advFilters, setAdvFilters] = useState<CardAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advDraft, setAdvDraft] = useState<CardAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advModalOpen, setAdvModalOpen] = useState(false);

  const [sortField, setSortField] = useState<CardSortField>("installment_date");
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [periodMode, setPeriodMode] = useState<"default" | "custom" | "all">("default");
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[]>([]);
  const [showMonthGrid, setShowMonthGrid] = useState(true);

  const [checkedTxIds, setCheckedTxIds] = useState<number[]>([]);
  const lastAnchorInstallmentIdRef = useRef<number | null>(null);
  const shiftPressedRef = useRef(false);
  const [deleteTarget, setDeleteTarget] = useState<CardInstallmentIndexItemDto | null>(null);
  const [advanceWindow, setAdvanceWindow] = useState<PayInAdvanceWindowDto | null>(null);
  const [allocationsOpen, setAllocationsOpen] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Shift") shiftPressedRef.current = true;
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Shift") shiftPressedRef.current = false;
    };
    const onBlur = () => {
      shiftPressedRef.current = false;
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  // Form state (#new / #edit / #duplicate)
  const [formCardId, setFormCardId] = useState(initialParams.cardId);
  const [description, setDescription] = useState("");
  const [comment, setComment] = useState("");
  const [date, setDate] = useState(() => todayIsoDate());
  const [priceCents, setPriceCents] = useState(-5000);
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [formCategoryIds, setFormCategoryIds] = useState<string[]>(
    view === "new" ? initialParams.categoryIds : [],
  );
  const [formEntityIds, setFormEntityIds] = useState<string[]>(
    view === "new" ? initialParams.entityIds : [],
  );
  const [confirmPaidHistory, setConfirmPaidHistory] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const searchUrlKey = urlSearch ?? (typeof window !== "undefined" ? window.location.search : "");
  useEffect(() => {
    const next = readCardUrlParams(searchUrlKey);
    setFilterCardId((prev) => {
      if (prev !== next.cardId) {
        setPeriodMode("default");
        setSelectedMonthYears([]);
        setCheckedTxIds([]);
      }
      return next.cardId;
    });
    if (view === "index") {
      setFilterCategoryIds(next.categoryIds);
      setFilterEntityIds(next.entityIds);
    } else if (view === "new") {
      if (next.categoryIds.length > 0) setFormCategoryIds(next.categoryIds);
      if (next.entityIds.length > 0) setFormEntityIds(next.entityIds);
    }
    if (next.cardId) {
      setFormCardId(next.cardId);
    }
  }, [searchUrlKey, view]);

  const cardsQuery = useQuery({ queryKey: ["user_cards"], queryFn: listUserCards });
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });
  const subscriptionsQuery = useQuery({
    queryKey: ["subscriptions"],
    queryFn: () => listSubscriptions(),
    enabled: view === "index",
  });

  const detailTargetId =
    view === "show" || view === "edit" ? transactionId : initialParams.duplicateFrom;
  const detailQuery = useQuery({
    queryKey: ["card_transaction", detailTargetId],
    queryFn: () => fetchCardTransaction(detailTargetId!),
    enabled: detailTargetId !== undefined,
  });
  const showLineItemsQuery = useQuery({
    queryKey: ["line_items", "CardTransaction", transactionId],
    queryFn: () => listLineItems("CardTransaction", transactionId!),
    enabled: view === "show" && transactionId !== undefined,
  });
  const showAttachmentsQuery = useQuery({
    queryKey: ["attachments", "CardTransaction", transactionId],
    queryFn: () => listAttachments("CardTransaction", transactionId!),
    enabled: view === "show" && transactionId !== undefined,
  });

  useEffect(() => {
    if (!detailQuery.data) return;
    if (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) {
      const tx = detailQuery.data.transaction;
      setFormCardId(String(tx.user_card_id));
      setDescription(tx.description);
      setComment(tx.comment ?? "");
      setDate(view === "edit" ? tx.date : todayIsoDate());
      setPriceCents(tx.price);
      setInstallmentsCount(String(tx.card_installments_count));
      setFormCategoryIds(detailQuery.data.categories.map((c) => String(c.id)));
      setFormEntityIds(detailQuery.data.entities.map((e) => String(e.id)));
      setConfirmPaidHistory(tx.paid);
    }
  }, [detailQuery.data, view, initialParams.duplicateFrom]);

  const indexQuery = useQuery({
    queryKey: [
      "card_installments",
      filterCardId,
      filterCategoryIds,
      filterEntityIds,
      search,
      advFilters,
      sortField,
      sortDirection,
      periodMode,
      selectedMonthYears,
    ],
    enabled: view === "index",
    queryFn: () => {
      const fromCt = parseCurrencyToCents(advFilters.fromCtPrice);
      const toCt = parseCurrencyToCents(advFilters.toCtPrice);
      const fromInst = parseCurrencyToCents(advFilters.fromPrice);
      const toInst = parseCurrencyToCents(advFilters.toPrice);
      return listCardInstallmentIndex({
        user_card_id: filterCardId ? Number(filterCardId) : undefined,
        month_years: periodMode === "custom" ? selectedMonthYears : undefined,
        all_month_years: periodMode === "all" ? true : undefined,
        paid: advFilters.paidFilter === "all" ? undefined : advFilters.paidFilter === "paid",
        search: search.trim() || undefined,
        category_ids: filterCategoryIds.map(Number).filter((n) => Number.isFinite(n)),
        entity_ids: filterEntityIds.map(Number).filter((n) => Number.isFinite(n)),
        from_ct_price: fromCt ?? undefined,
        to_ct_price: toCt ?? undefined,
        from_price: fromInst ?? undefined,
        to_price: toInst ?? undefined,
        from_installments_count: advFilters.fromInstallmentsCount
          ? Number(advFilters.fromInstallmentsCount)
          : undefined,
        to_installments_count: advFilters.toInstallmentsCount
          ? Number(advFilters.toInstallmentsCount)
          : undefined,
        exchange_bound_type:
          advFilters.exchangeBoundType === "all" ? undefined : advFilters.exchangeBoundType,
        sort: sortField,
        direction: sortDirection,
      });
    },
  });

  const cards = Array.isArray(cardsQuery.data) ? cardsQuery.data : [];
  const categories = Array.isArray(categoriesQuery.data?.categories)
    ? categoriesQuery.data.categories
    : [];
  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];
  const subscriptions = Array.isArray(subscriptionsQuery.data?.subscriptions)
    ? subscriptionsQuery.data.subscriptions
    : [];

  const categoryOptions = useMemo(
    () => buildCategoryOptions(categories, locale),
    [categories, locale],
  );
  const entityOptions = useMemo<SelectOption[]>(
    () =>
      entities.map((e) => ({
        value: String(e.id),
        label: e.entity_name,
        avatarName: e.avatar_name,
      })),
    [entities],
  );

  const isBx = Boolean(filterCardId);
  const bxCard = isBx ? cards.find((c) => c.id === Number(filterCardId)) : undefined;
  const activeFormCardId = formCardId ? Number(formCardId) : (cards[0]?.id ?? 0);
  const selectedFormCard = cards.find((c) => c.id === activeFormCardId);
  const isFormNonCredit = selectedFormCard ? selectedFormCard.card_kind !== "credit" : false;

  const indexData = indexQuery.data;
  const installmentRows = Array.isArray(indexData?.rows) ? indexData.rows : [];
  const payWindows = Array.isArray(indexData?.pay_in_advance_windows)
    ? indexData.pay_in_advance_windows
    : [];
  const totalFilteredCents = indexData?.total_filtered_cents ?? 0;

  const effectiveActiveMonthYears = useMemo(() => {
    if (periodMode === "custom") return selectedMonthYears;
    if (periodMode === "all") return [];
    return indexData?.active_month_years ?? [];
  }, [periodMode, selectedMonthYears, indexData?.active_month_years]);

  useEffect(() => {
    if (periodMode !== "default") return;
    const anchor = indexData?.active_month_years?.[0] ?? indexData?.default_month_year;
    if (anchor && anchor > 190000) {
      setFilterYear(Math.floor(anchor / 100));
    }
  }, [periodMode, indexData?.active_month_years, indexData?.default_month_year]);

  const countsByMonthForYear = useMemo(() => {
    const counts: Record<number, number> = {};
    for (const item of indexData?.month_year_counts ?? []) {
      if (item.year === filterYear) {
        counts[item.month] = item.count;
      }
    }
    return counts;
  }, [indexData?.month_year_counts, filterYear]);

  const availableYears = useMemo(() => {
    const yrs = indexData?.available_years ?? [];
    if (yrs.length === 0) return [filterYear - 1, filterYear, filterYear + 1];
    const min = Math.min(...yrs, filterYear - 1);
    const max = Math.max(...yrs, filterYear + 1);
    return Array.from({ length: max - min + 1 }, (_, i) => min + i);
  }, [indexData?.available_years, filterYear]);

  // Group installment rows by ref_month_year container (preserving API sort order or grouped cleanly)
  const groupedByPeriod = useMemo(() => {
    const groups: Array<{
      monthYear: number;
      year: number;
      month: number;
      rows: CardInstallmentIndexItemDto[];
      totalCents: number;
    }> = [];
    const idxByPeriod = new Map<number, number>();

    for (const row of installmentRows) {
      const my = row.year * 100 + row.month;
      let groupIdx = idxByPeriod.get(my);
      if (groupIdx === undefined) {
        groupIdx = groups.length;
        idxByPeriod.set(my, groupIdx);
        groups.push({
          monthYear: my,
          year: row.year,
          month: row.month,
          rows: [],
          totalCents: 0,
        });
      }
      groups[groupIdx].rows.push(row);
      groups[groupIdx].totalCents += row.price;
    }

    if (sortDirection === "desc" && sortField === "installment_date") {
      groups.sort((a, b) => b.monthYear - a.monthYear);
    } else if (sortField === "installment_date") {
      groups.sort((a, b) => a.monthYear - b.monthYear);
    }
    return groups;
  }, [installmentRows, sortDirection, sortField]);

  const returnToIndexUrl = isBx
    ? `/card-transactions?user_card_id=${filterCardId}`
    : "/card-transactions";

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const invalidateCardQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["card_installments"] });
    await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
    await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const parsedCategories = formCategoryIds.map(Number).filter((n) => Number.isFinite(n));
      const parsedEntities = formEntityIds.map(Number).filter((n) => Number.isFinite(n));
      if (view === "edit" && transactionId !== undefined) {
        return updateCardTransactionApi(transactionId, {
          user_card_id: activeFormCardId,
          description: description.trim(),
          comment: comment.trim() || null,
          date,
          price: priceCents,
          category_ids: parsedCategories,
          entity_ids: parsedEntities,
          historical_correction_confirmation: confirmPaidHistory,
        });
      }
      return createCardTransactionApi({
        user_card_id: activeFormCardId,
        description: description.trim(),
        comment: comment.trim() || undefined,
        date,
        price: priceCents,
        installments_count: isFormNonCredit ? 1 : Number(installmentsCount) || 1,
        category_ids: parsedCategories,
        entity_ids: parsedEntities,
      });
    },
    onSuccess: async (res) => {
      setErrorText(null);
      notifySuccess(t.savedNotice);
      await invalidateCardQueries();
      await queryClient.invalidateQueries({
        queryKey: ["card_transaction", res.transaction.id],
      });
      navigate(
        formCardId
          ? `/card-transactions?user_card_id=${formCardId}`
          : "/card-transactions",
      );
    },
    onError: handleApiError,
  });

  const payInAdvanceMutation = useMutation({
    mutationFn: ({ payDate, payPrice }: { payDate: string; payPrice: number }) =>
      payCardInAdvanceApi({
        user_card_id: Number(filterCardId),
        month: advanceWindow!.month,
        year: advanceWindow!.year,
        date: payDate,
        price: payPrice,
      }),
    onSuccess: async () => {
      setErrorText(null);
      setAdvanceWindow(null);
      notifySuccess(t.savedNotice);
      await invalidateCardQueries();
    },
    onError: handleApiError,
  });

  const togglePaidMutation = useMutation({
    mutationFn: ({ txId, instId }: { txId: number; instId: number }) =>
      toggleCardInstallmentPaidApi(txId, instId),
    onSuccess: async () => {
      setErrorText(null);
      await invalidateCardQueries();
      if (transactionId !== undefined) {
        await queryClient.invalidateQueries({ queryKey: ["card_transaction", transactionId] });
      }
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, confirmHistory }: { id: number; confirmHistory: boolean }) =>
      deleteCardTransactionApi(id, confirmHistory),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      await invalidateCardQueries();
      if (view === "show" || view === "edit") {
        navigate(returnToIndexUrl);
      }
    },
    onError: handleApiError,
  });

  const bulkSubscribeMutation = useMutation({
    mutationFn: (subscriptionId: number) =>
      attachSubscriptionTransactionsApi(subscriptionId, {
        transactions: checkedTxIds.map((id) => ({
          transactable_type: "CardTransaction",
          transactable_id: id,
        })),
      }),
    onSuccess: async () => {
      setCheckedTxIds([]);
      await queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
      notifySuccess(t.savedNotice);
    },
    onError: handleApiError,
  });

  const selectedSumCents = useMemo(() => {
    const seen = new Set<number>();
    let total = 0;
    for (const row of installmentRows) {
      if (checkedTxIds.includes(row.card_transaction_id) && !seen.has(row.installment_id)) {
        seen.add(row.installment_id);
        total += row.price;
      }
    }
    return total;
  }, [installmentRows, checkedTxIds]);

  const toggleCheckedRow = (
    row: CardInstallmentIndexItemDto,
    checked: boolean,
    shiftHeld: boolean,
  ) => {
    const visibleIds = groupedByPeriod.flatMap((g) => g.rows);
    const currentIdx = visibleIds.findIndex((r) => r.installment_id === row.installment_id);
    const anchorIdx =
      lastAnchorInstallmentIdRef.current !== null
        ? visibleIds.findIndex((r) => r.installment_id === lastAnchorInstallmentIdRef.current)
        : -1;

    if ((shiftHeld || shiftPressedRef.current) && currentIdx !== -1 && anchorIdx !== -1) {
      const start = Math.min(anchorIdx, currentIdx);
      const end = Math.max(anchorIdx, currentIdx);
      const rangeTxIds = visibleIds
        .slice(start, end + 1)
        .map((r) => r.card_transaction_id);
      setCheckedTxIds((prev) => {
        const next = new Set(prev);
        for (const id of rangeTxIds) {
          if (checked) next.add(id);
          else next.delete(id);
        }
        return Array.from(next);
      });
    } else {
      setCheckedTxIds((prev) =>
        checked
          ? prev.includes(row.card_transaction_id)
            ? prev
            : [...prev, row.card_transaction_id]
          : prev.filter((id) => id !== row.card_transaction_id),
      );
    }
    lastAnchorInstallmentIdRef.current = row.installment_id;
  };

  // --- Dedicated #new & #edit screen ---
  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const backHref = formCardId
      ? `/card-transactions?user_card_id=${formCardId}`
      : "/card-transactions";

    return (
      <FormScreenShell
        title={
          isEdit
            ? `${t.editLabel}: ${detailQuery.data?.transaction.description ?? `#${transactionId}`}`
            : initialParams.duplicateFrom
              ? `${isPt ? "Duplicar" : "Duplicate"}`
              : t.newTransaction
        }
        backTo={backHref}
        errorText={errorText}
      >
        <form
          className="space-y-4"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (!description.trim() || !activeFormCardId) return;
            saveMutation.mutate();
          }}
        >
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="card-tx-card">{t.cardLabel}</Label>
              <Select
                id="card-tx-card"
                ariaLabel={t.cardLabel}
                value={String(activeFormCardId || "")}
                onValueChange={setFormCardId}
                options={cards.map((c) => ({
                  value: String(c.id),
                  label: `${c.name} (${c.card_kind})`,
                }))}
              />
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
              <Label htmlFor="card-tx-comment">{isPt ? "Comentário" : "Comment"}</Label>
              <Input
                id="card-tx-comment"
                value={comment}
                onChange={(e) => setComment(e.target.value)}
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

            {!isEdit && (
              <div className="space-y-1">
                <Label htmlFor="card-tx-inst">{t.installmentsLabel}</Label>
                <Input
                  id="card-tx-inst"
                  type="number"
                  min={1}
                  disabled={isFormNonCredit}
                  value={isFormNonCredit ? "1" : installmentsCount}
                  onChange={(e) => setInstallmentsCount(e.target.value)}
                />
              </div>
            )}

            <div className="space-y-1">
              <Label htmlFor="card-tx-categories">{t.subCategories}</Label>
              <MultiSelect
                id="card-tx-categories"
                ariaLabel={t.subCategories}
                placeholder={isPt ? "Categorias..." : "Categories..."}
                values={formCategoryIds}
                onValuesChange={setFormCategoryIds}
                options={categoryOptions}
                selectAllLabel={t.allMonths}
                searchPlaceholder={t.searchPlaceholder}
                emptyText={isPt ? "Sem opções" : "No options"}
                selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="card-tx-entities">{t.subEntities}</Label>
              <MultiSelect
                id="card-tx-entities"
                ariaLabel={t.subEntities}
                placeholder={isPt ? "Entidades..." : "Entities..."}
                values={formEntityIds}
                onValuesChange={setFormEntityIds}
                options={entityOptions}
                selectAllLabel={t.allMonths}
                searchPlaceholder={t.searchPlaceholder}
                emptyText={isPt ? "Sem opções" : "No options"}
                selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <Button type="submit" disabled={!activeFormCardId || saveMutation.isPending}>
              {isEdit ? t.saveChanges : t.createTransaction}
            </Button>
          </div>
        </form>
      </FormScreenShell>
    );
  }

  // --- Dedicated #show screen ---
  if (view === "show" && transactionId !== undefined) {
    const detail = detailQuery.data;
    const backHref = detail
      ? `/card-transactions?user_card_id=${detail.transaction.user_card_id}`
      : "/card-transactions";

    return (
      <FormScreenShell
        title={detail ? detail.transaction.description : `#${transactionId}`}
        backTo={backHref}
        errorText={errorText}
      >
        {detail ? (
          <div className="space-y-5 text-sm">
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <div>
                <div className="text-xs text-muted-foreground">{t.amountLabel}</div>
                <div className="font-mono text-base font-bold">
                  {formatCents(detail.transaction.price, intlLocale)}
                </div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">{t.dateLabel}</div>
                <div>{formatShorterDate(detail.transaction.date, locale)}</div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">{t.installmentsLabel}</div>
                <div>{detail.transaction.card_installments_count}x</div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">Status</div>
                <Badge variant={detail.transaction.paid ? "secondary" : "outline"}>
                  {detail.transaction.paid ? t.paidBadge : t.unpaidBadge}
                </Badge>
              </div>
            </div>

            {detail.transaction.comment && (
              <div className="rounded-md border border-border bg-muted/30 p-3 text-xs">
                {detail.transaction.comment}
              </div>
            )}

            <div className="flex flex-wrap gap-4">
              <div>
                <div className="mb-1 text-xs text-muted-foreground">{t.subCategories}</div>
                <CategoryPopoverCell categories={detail.categories} />
              </div>
              <div>
                <div className="mb-1 text-xs text-muted-foreground">{t.subEntities}</div>
                <EntityPopoverCell
                  entities={detail.entities}
                  userCardId={detail.transaction.user_card_id}
                />
              </div>
            </div>

            <div className="space-y-2 rounded-md border border-border p-3">
              <div className="font-semibold">{t.installmentsLabel}</div>
              <ul className="divide-y divide-border text-xs">
                {detail.installments.map((inst) => (
                  <li key={inst.id} className="flex items-center justify-between gap-2 py-2">
                    <span>
                      #{inst.number}/{detail.transaction.card_installments_count} ·{" "}
                      {formatShorterDate(inst.date, locale)} ·{" "}
                      {String(inst.month).padStart(2, "0")}/{inst.year} ·{" "}
                      <span className="font-mono font-semibold">
                        {formatCents(inst.price, intlLocale)}
                      </span>
                    </span>
                    <Button
                      size="sm"
                      variant={inst.paid ? "secondary" : "outline"}
                      onClick={() =>
                        togglePaidMutation.mutate({
                          txId: detail.transaction.id,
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

            {showLineItemsQuery.data && showLineItemsQuery.data.line_items.length > 0 && (
              <div className="space-y-2 rounded-md border border-border p-3">
                <div className="font-semibold">
                  {isPt ? "Detalhamento dos itens" : "Line Items Breakdown"} (
                  {showLineItemsQuery.data.line_items.length})
                </div>
                <ul className="divide-y divide-border text-xs">
                  {showLineItemsQuery.data.line_items.map((item) => (
                    <li key={item.id} className="flex items-center justify-between gap-2 py-2">
                      <div>
                        <div className="font-medium">{item.description}</div>
                        {item.comment && (
                          <div className="text-[11px] text-muted-foreground">{item.comment}</div>
                        )}
                      </div>
                      <span className="font-mono font-semibold">
                        {formatCents(item.price, intlLocale)}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            )}

            {showAttachmentsQuery.data && showAttachmentsQuery.data.attachments.length > 0 && (
              <div id="attachments" className="space-y-2 rounded-md border border-border p-3">
                <div className="flex items-center gap-1.5 font-semibold">
                  <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>
                    {isPt ? "Anexos" : "Attachments"} ({showAttachmentsQuery.data.attachments.length})
                  </span>
                </div>
                <ul className="divide-y divide-border text-xs">
                  {showAttachmentsQuery.data.attachments.map((att) => (
                    <li key={att.id} className="flex items-center justify-between gap-2 py-2">
                      <a
                        href={`/api/v1/attachments/${att.id}`}
                        target="_blank"
                        rel="noreferrer"
                        className="font-medium text-indigo-600 underline hover:opacity-80 dark:text-sky-400"
                      >
                        {att.filename}
                      </a>
                      <span className="font-mono text-[11px] text-muted-foreground">
                        {Math.max(1, Math.round(att.byte_size / 1024))} KB
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            )}

            <div className="flex flex-wrap gap-2 border-t border-border pt-4">
              <SafeLink
                to={`/card-transactions/${detail.transaction.id}/edit`}
                className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
              >
                <Pencil className="h-3.5 w-3.5" />
                {t.editLabel}
              </SafeLink>
              <SafeLink
                to={`/card-transactions/new?duplicate_from=${detail.transaction.id}&user_card_id=${detail.transaction.user_card_id}`}
                className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
              >
                <Copy className="h-3.5 w-3.5" />
                {isPt ? "Duplicar" : "Duplicate"}
              </SafeLink>
              <Button
                type="button"
                variant="destructive"
                size="sm"
                onClick={() =>
                  deleteMutation.mutate({
                    id: detail.transaction.id,
                    confirmHistory: detail.transaction.paid,
                  })
                }
              >
                <Trash2 className="h-3.5 w-3.5" />
                {detail.transaction.paid ? t.confirmHistoryDelete : t.deleteItem}
              </Button>
            </div>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">Loading...</p>
        )}
      </FormScreenShell>
    );
  }

  // --- Shared #index view (BX = User-Card, BY = Search) ---
  const hasActiveFilters =
    Boolean(search.trim()) ||
    filterCategoryIds.length > 0 ||
    filterEntityIds.length > 0 ||
    periodMode !== "default" ||
    advFilters.paidFilter !== "all" ||
    Boolean(advFilters.fromCtPrice) ||
    Boolean(advFilters.toCtPrice) ||
    Boolean(advFilters.fromPrice) ||
    Boolean(advFilters.toPrice) ||
    Boolean(advFilters.fromInstallmentsCount) ||
    Boolean(advFilters.toInstallmentsCount) ||
    advFilters.exchangeBoundType !== "all";

  const clearAllFilters = () => {
    setSearch("");
    setFilterCategoryIds([]);
    setFilterEntityIds([]);
    setPeriodMode("default");
    setSelectedMonthYears([]);
    setAdvFilters(DEFAULT_ADV_FILTERS);
    setAdvDraft(DEFAULT_ADV_FILTERS);
    if (isBx) {
      navigate(`/card-transactions?user_card_id=${filterCardId}`);
    } else {
      navigate("/card-transactions");
    }
  };

  const periodGridRightButtons = (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-8"
        onClick={() => setShowMonthGrid((v) => !v)}
      >
        <CalendarDays className="h-3.5 w-3.5" />
        {showMonthGrid
          ? isPt
            ? "Ocultar grade de períodos"
            : "Hide period grid"
          : isPt
            ? "Exibir grade de períodos"
            : "Show period grid"}
      </Button>
      <FiscalImportPeriodMenu isPt={isPt} />
      <SafeLink
        to={
          isBx
            ? `/card-transactions/new?user_card_id=${filterCardId}`
            : "/card-transactions/new"
        }
        className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
      >
        <Plus className="h-3.5 w-3.5" />
        <span>
          {t.newTransaction}
          {isBx && bxCard ? ` · ${bxCard.name}` : ""}
        </span>
      </SafeLink>
    </>
  );

  const monthFmtHeader = new Intl.DateTimeFormat(intlLocale, {
    month: "long",
    year: "numeric",
  });

  const queryErrorText =
    indexQuery.error instanceof ApiClientError
      ? translateErrorKey(locale, indexQuery.error.body.error_key)
      : indexQuery.isError
        ? t.errors.generic
        : null;
  const activeErrorText = errorText ?? queryErrorText;

  return (
    <div className="w-full space-y-6">
      {/* 1. Floating bookmark rendered into outer PageCard slot */}
      <FloatingTotalBookmark
        totalCents={totalFilteredCents}
        intlLocale={intlLocale}
        label={isPt ? "Total filtrado" : "Filtered total"}
      />

      {activeErrorText && (
        <div
          role="alert"
          className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-sm text-destructive"
        >
          {activeErrorText}
        </div>
      )}

      {/* 0. No outer Page title or enclosing outer Card; compact standalone filter/period container */}
      <div className="space-y-3 rounded-lg border border-border bg-card p-3 shadow-xs">
        {/* 2 & 3. All three action buttons live inside Period Grid header; when hidden, render ONLY the button strip */}
        {showMonthGrid ? (
          <MonthYearSelector
            year={filterYear}
            month={null}
            selectedMonthYears={effectiveActiveMonthYears}
            years={availableYears}
            countsByMonth={countsByMonthForYear}
            rightSlot={periodGridRightButtons}
            onChangeYear={(y) => {
              setFilterYear(y);
            }}
            onSelectMonth={() => {}}
            onToggleMonthYear={(my) => {
              const base = effectiveActiveMonthYears;
              const next = base.includes(my) ? base.filter((item) => item !== my) : [...base, my];
              if (next.length === 0) {
                setPeriodMode("all");
                setSelectedMonthYears([]);
              } else {
                setPeriodMode("custom");
                setSelectedMonthYears(next);
              }
            }}
            onSelectOnlyMonthYear={(my) => {
              setPeriodMode("custom");
              setSelectedMonthYears([my]);
            }}
            onToggleMonthYearRange={(fromMy, toMy) => {
              const startM = Math.max(1, fromMy % 100);
              const endM = Math.min(12, toMy % 100);
              const yr = Math.floor(fromMy / 100);
              const range = Array.from(
                { length: endM - startM + 1 },
                (_, idx) => yr * 100 + startM + idx,
              );
              const next = new Set(effectiveActiveMonthYears);
              for (const item of range) {
                if (next.has(item)) next.delete(item);
                else next.add(item);
              }
              const arr = Array.from(next);
              if (arr.length === 0) {
                setPeriodMode("all");
                setSelectedMonthYears([]);
              } else {
                setPeriodMode("custom");
                setSelectedMonthYears(arr);
              }
            }}
            onSelectAll={() => {
              setPeriodMode("all");
              setSelectedMonthYears([]);
            }}
          />
        ) : (
          <div className="flex flex-wrap items-center justify-end gap-2">
            {periodGridRightButtons}
          </div>
        )}

        {/* 4. Filter bar: search_term (desc/comment), categories MultiSelect, entities MultiSelect, permanent Clear + Advanced Filter */}
        <div className="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-muted/30 p-2.5">
          <Input
            id="search_term"
            aria-label={t.searchPlaceholder}
            className="min-w-48 flex-1 bg-background sm:max-w-xs"
            placeholder={
              isPt
                ? "Buscar por descrição ou comentário..."
                : "Search description or comment..."
            }
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />

          <MultiSelect
            ariaLabel={t.subCategories}
            className="w-full sm:w-52"
            placeholder={isPt ? "Categorias" : "Categories"}
            values={filterCategoryIds}
            onValuesChange={setFilterCategoryIds}
            options={categoryOptions}
            selectAllLabel={t.allMonths}
            searchPlaceholder={t.searchPlaceholder}
            emptyText={isPt ? "Sem opções" : "No options"}
            selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
          />

          <MultiSelect
            ariaLabel={t.subEntities}
            className="w-full sm:w-52"
            placeholder={isPt ? "Entidades" : "Entities"}
            values={filterEntityIds}
            onValuesChange={setFilterEntityIds}
            options={entityOptions}
            selectAllLabel={t.allMonths}
            searchPlaceholder={t.searchPlaceholder}
            emptyText={isPt ? "Sem opções" : "No options"}
            selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
          />

          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-9"
            disabled={!hasActiveFilters}
            onClick={clearAllFilters}
          >
            <X className="h-3.5 w-3.5" />
            {isPt ? "Limpar" : "Clear"}
          </Button>

          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-9 w-9 p-0"
            aria-label={isPt ? "Filtros avançados" : "Advanced filters"}
            title={isPt ? "Filtros avançados" : "Advanced filters"}
            onClick={() => {
              setAdvDraft(advFilters);
              setAdvModalOpen(true);
            }}
          >
            <Filter className="h-4 w-4" />
          </Button>
        </div>

        {/* 5. Order strip with disabled-looking sort icon button + stylized Selects */}
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled
              aria-label={isPt ? "Ordenar por" : "Order by"}
              title={isPt ? "Ordenar por" : "Order by"}
              className="h-9 w-9 p-0 disabled:opacity-70"
            >
              <ArrowUpDown className="h-4 w-4" />
            </Button>
            <Select
              ariaLabel={isPt ? "Ordenar por" : "Order by"}
              className="w-52"
              searchable={false}
              value={sortField}
              onValueChange={(v) => setSortField(v as CardSortField)}
              options={[
                {
                  value: "installment_date",
                  label: isPt ? "Data da Parcela" : "Card Installment Date",
                },
                {
                  value: "transaction_date",
                  label: isPt ? "Data da Compra" : "Card Transaction Date",
                },
                { value: "description", label: t.descriptionLabel },
                { value: "price", label: t.amountLabel },
              ]}
            />
            <Select
              ariaLabel={isPt ? "Direção" : "Direction"}
              className="w-36"
              searchable={false}
              value={sortDirection}
              onValueChange={(v) => setSortDirection(v as SortDirection)}
              options={[
                { value: "asc", label: isPt ? "Crescente" : "Ascending" },
                { value: "desc", label: isPt ? "Decrescente" : "Descending" },
              ]}
            />
          </div>

          {effectiveActiveMonthYears.length > 0 && (
            <div className="flex flex-wrap items-center gap-1">
              {effectiveActiveMonthYears.map((my) => (
                <Badge key={my} variant="secondary">
                  {String(my % 100).padStart(2, "0")}/{Math.floor(my / 100)}
                </Badge>
              ))}
            </div>
          )}
        </div>
      </div>

      <BulkActionBar
        selectedIds={checkedTxIds}
        selectedSumCents={selectedSumCents}
        totalRowCount={installmentRows.length}
        pending={bulkSubscribeMutation.isPending}
        subscriptions={subscriptions}
        onSelectAll={() =>
          setCheckedTxIds(
            Array.from(new Set(installmentRows.map((r) => r.card_transaction_id))),
          )
        }
        onClearSelection={() => setCheckedTxIds([])}
        onBulkAttachSubscription={(id) => bulkSubscribeMutation.mutate(id)}
        onOpenAllocations={() => setAllocationsOpen(true)}
      />

      {/* 6. Grouped per-ref_month_year DataTables directly inside outer PageCard */}
      {groupedByPeriod.length === 0 ? (
        <div className="rounded-lg border border-border bg-card p-8 text-center text-sm text-muted-foreground">
          {t.noTransactions}
        </div>
      ) : (
        <div className="space-y-6">
          {groupedByPeriod.map((group) => {
            const rawLabel = monthFmtHeader.format(new Date(group.year, group.month - 1, 1));
            const periodLabel = rawLabel.charAt(0).toUpperCase() + rawLabel.slice(1);
            const advanceWin = isBx
              ? payWindows.find(
                  (w) => w.year === group.year && w.month === group.month && w.available,
                )
              : undefined;

            return (
              <fieldset
                key={group.monthYear}
                className="rounded-lg border border-border bg-card/40 p-3"
              >
                {/* 6i. Far-left period & total badges; far-right Pay Card In Advance (BX only) */}
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                  <MonthYearHeader periodLabel={periodLabel} totalCents={group.totalCents} />
                  {isBx && advanceWin && (
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={() => setAdvanceWindow(advanceWin)}
                    >
                      {isPt ? "Adiantar Fatura" : "Pay Card In Advance"}
                    </Button>
                  )}
                </div>

                <div className="overflow-x-auto rounded-lg border border-border bg-card shadow-xs">
                  <table className="w-full border-collapse text-sm">
                    <thead>
                      <tr className="border-b border-border bg-muted/40 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                        <th className="w-24 px-3 py-2 text-left">{t.dateLabel}</th>
                        <th className="px-3 py-2 text-center">{t.descriptionLabel}</th>
                        <th className="px-3 py-2 text-center">{t.subCategories}</th>
                        <th className="px-3 py-2 text-center">{t.subEntities}</th>
                        <th className="px-3 py-2 text-right">{t.amountLabel}</th>
                        <th className="w-28 px-3 py-2 text-right" aria-label="Actions" />
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border/70">
                      {group.rows.map((row) => {
                        const checked = checkedTxIds.includes(row.card_transaction_id);
                        const inlineRowStyle = rowColourStyle(row.categories, rowColorMode);
                        const isColoured = Boolean(inlineRowStyle);
                        const prettyInstallments = `${String(row.number).padStart(2, "0")}/${String(row.card_installments_count).padStart(2, "0")}`;

                        return (
                          <tr
                            key={row.installment_id}
                            data-tx-row
                            data-paid={String(row.paid)}
                            style={inlineRowStyle}
                            onMouseDown={(e) => {
                              if (e.shiftKey || shiftPressedRef.current) e.preventDefault();
                            }}
                            className={
                              isColoured
                                ? "transition-all hover:brightness-95"
                                : "hover:bg-muted/30"
                            }
                          >
                            {/* <checkbox and date/time> */}
                            <td className="px-3 py-2.5 whitespace-nowrap">
                              <div className="flex items-center gap-2">
                                <input
                                  type="checkbox"
                                  aria-label={`Select ${row.description} ${row.number}/${row.card_installments_count}`}
                                  checked={checked}
                                  onChange={(e) =>
                                    toggleCheckedRow(
                                      row,
                                      e.target.checked,
                                      (e.nativeEvent as MouseEvent).shiftKey ?? false,
                                    )
                                  }
                                  className="h-4 w-4 rounded border-border"
                                />
                                <div className="leading-tight">
                                  <div
                                    className={`text-xs font-medium ${isColoured ? "" : "text-foreground"}`}
                                  >
                                    {formatShorterDate(row.installment_date, locale)}
                                  </div>
                                  <div
                                    className={`text-[11px] ${isColoured ? "opacity-80" : "text-muted-foreground"}`}
                                  >
                                    {row.installment_time}
                                  </div>
                                </div>
                              </div>
                            </td>

                            {/* 6ii1. Description centered, hover comment, link to #edit, aligned zero-padded installment badge, and BY card badge */}
                            <td className="px-3 py-2.5">
                              <div className="flex items-center gap-2">
                                {!isBx && (
                                  <SafeLink
                                    to={`/card-transactions?user_card_id=${row.user_card_id}`}
                                    className="shrink-0 rounded border border-sky-700/40 bg-sky-700 px-2 py-0.5 text-xs font-semibold text-white hover:bg-sky-800"
                                  >
                                    {row.user_card_name}
                                  </SafeLink>
                                )}
                                <div className="flex min-w-0 flex-1 items-center justify-center gap-1.5">
                                  {row.line_items.length > 0 && (
                                    <CompositeBadgeCell
                                      lineItems={row.line_items}
                                      installmentsCount={row.card_installments_count}
                                    />
                                  )}
                                  <SafeLink
                                    to={`/card-transactions/${row.card_transaction_id}/edit`}
                                    title={row.comment ?? undefined}
                                    className="truncate font-medium underline underline-offset-3 hover:opacity-80"
                                  >
                                    {row.description}
                                  </SafeLink>
                                  {row.attachments_count > 0 && (
                                    <SafeLink
                                      to={`/card-transactions/${row.card_transaction_id}#attachments`}
                                      title={
                                        isPt
                                          ? `Anexos (${row.attachments_count})`
                                          : `Attachments (${row.attachments_count})`
                                      }
                                      aria-label={
                                        isPt
                                          ? `Anexos (${row.attachments_count})`
                                          : `Attachments (${row.attachments_count})`
                                      }
                                      className="inline-flex shrink-0 items-center opacity-75 transition-opacity hover:opacity-100"
                                    >
                                      <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
                                    </SafeLink>
                                  )}
                                </div>
                                <span
                                  className={`ml-auto inline-flex shrink-0 items-center rounded-sm border px-2 py-1 font-mono text-xs font-semibold leading-none ${
                                    isColoured
                                      ? "border-black/30 bg-white text-black"
                                      : "border-border bg-background text-foreground"
                                  } ${row.card_installments_count === 1 ? "opacity-40" : ""}`}
                                >
                                  {prettyInstallments}
                                </span>
                              </div>
                            </td>

                            {/* 6ii2. Categories */}
                            <td className="px-3 py-2.5 text-center">
                              <CategoryPopoverCell categories={row.categories} />
                            </td>

                            {/* 6ii3. Entities with real avatars */}
                            <td className="px-3 py-2.5 text-center">
                              <EntityPopoverCell
                                entities={row.entities}
                                userCardId={isBx ? Number(filterCardId) : undefined}
                              />
                            </td>

                            {/* 6ii4. Price with hover total card_transaction price */}
                            <td
                              className="px-3 py-2.5 text-right font-mono font-bold whitespace-nowrap"
                              title={
                                row.card_installments_count > 1
                                  ? formatCents(row.transaction_price, intlLocale)
                                  : undefined
                              }
                            >
                              {formatCents(row.price, intlLocale)}
                            </td>

                            {/* 6ii5. Show, Duplicate, Destroy (no Edit icon) */}
                            <td className="px-3 py-2.5 text-right">
                              <CardInstallmentRowActions
                                txId={row.card_transaction_id}
                                description={row.description}
                                userCardId={isBx ? filterCardId : undefined}
                                onDelete={() => setDeleteTarget(row)}
                              />
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </fieldset>
            );
          })}
        </div>
      )}

      <MobileFloatingNav
        onCreate={() =>
          navigate(
            isBx
              ? `/card-transactions/new?user_card_id=${filterCardId}`
              : "/card-transactions/new",
          )
        }
      />

      <CardAdvancedFilterModal
        open={advModalOpen}
        isPt={isPt}
        draft={advDraft}
        onDraftChange={setAdvDraft}
        onApply={() => {
          setAdvFilters(advDraft);
          setAdvModalOpen(false);
        }}
        onClear={() => {
          setAdvDraft(DEFAULT_ADV_FILTERS);
          setAdvFilters(DEFAULT_ADV_FILTERS);
          setAdvModalOpen(false);
        }}
        onClose={() => setAdvModalOpen(false)}
      />

      <PayInAdvanceModal
        windowInfo={advanceWindow}
        isPt={isPt}
        pending={payInAdvanceMutation.isPending}
        onClose={() => setAdvanceWindow(null)}
        onSubmit={(payDate, payPrice) => payInAdvanceMutation.mutate({ payDate, payPrice })}
      />

      <AllocationMutationModal
        open={allocationsOpen}
        ownerType="CardTransaction"
        ownerIds={checkedTxIds}
        selectedRowCount={checkedTxIds.length}
        categories={categories}
        entities={entities}
        onClose={() => setAllocationsOpen(false)}
        onApplied={async () => {
          setCheckedTxIds([]);
          await invalidateCardQueries();
        }}
      />

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.description ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() =>
          deleteTarget &&
          deleteMutation.mutate({
            id: deleteTarget.card_transaction_id,
            confirmHistory: deleteTarget.transaction_paid,
          })
        }
      />
    </div>
  );
}
