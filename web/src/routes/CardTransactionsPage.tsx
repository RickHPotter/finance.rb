import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowLeft,
  ArrowUpDown,
  CalendarDays,
  Copy,
  Filter,
  HelpCircle,
  History,
  ListFilter,
  Paperclip,
  Pencil,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AllocationMutationModal } from "@/components/AllocationMutationModal";
import { BulkActionBar } from "@/components/BulkActionBar";
import {
  buildAvailableYears,
  buildCategoryOptions,
  buildCountsByMonthForYear,
  CardAdvancedFilterModal,
  CardInstallmentRowActions,
  CategoryPopoverCell,
  CompositeBadgeCell,
  EntityPopoverCell,
  FiscalImportPeriodMenu,
  FloatingTotalBookmark,
  MobileCardPriceBookmark,
  PayInAdvanceModal,
  resolveRowColorMode,
  rowColourStyle,
  useShiftKeyHeld,
  type CardAdvancedFilterState,
} from "@/components/CardTransactionWidgets";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { EntityAvatar } from "@/components/EntityAvatar";
import {
  AutoGrowTextarea,
  FormActionRow,
  OutdoorInput,
} from "@/components/FormPrimitives";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import {
  ShowDashboardShell,
  ShowSectionCard,
  ShowStatCard,
  TransactionAttachmentsSection,
  TransactionLineItemsSection,
} from "@/components/ShowDashboard";
import { syncDraftExchangesForDuplicate } from "@/components/transaction-form/EntityExchangeModal";
import {
  TransactionAllocationsAndSplit,
  type DraftEntityExchange,
  type DraftLineItem,
} from "@/components/transaction-form/TransactionAllocationsAndSplit";
import { TransactionAttachmentsModal } from "@/components/transaction-form/TransactionAttachmentsModal";
import {
  TransactionInstallmentsSection,
  buildInstallmentDrafts,
  calculateCardBillingDueDate,
} from "@/components/transaction-form/TransactionInstallmentsSection";
import {
  TransactionQuickJump,
  type QuickJumpField,
} from "@/components/transaction-form/TransactionQuickJump";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  attachSubscriptionTransactionsApi,
  createCardTransactionApi,
  deleteAttachmentApi,
  deleteCardTransactionApi,
  deleteFiscalDraftApi,
  fetchCardTransaction,
  getFiscalDraft,
  linkFiscalDocumentApi,
  listAttachments,
  listCardInstallmentIndex,
  listCategories,
  listEntities,
  listEntityTransactions,
  listLineItems,
  listSubscriptions,
  listUserCards,
  payCardInAdvanceApi,
  replaceLineItemsApi,
  updateCardTransactionApi,
  uploadAttachmentApi,
  upsertEntityTransactionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import {
  buildFiscalDraftPrefill,
  readFiscalDraftIdFromSearch,
  type FiscalDraftPrefill,
} from "@/lib/fiscal-draft-prefill";
import { getErrorToastDetails, getTranslations, translateCategoryName } from "@/lib/i18n";
import {
  formatCents,
  formatShorterDate,
  parseCurrencyToCents,
  todayIsoDate,
} from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import { useIsMobile } from "@/lib/use-is-mobile";
import type { CardInstallmentIndexItemDto } from "@/types/generated/CardInstallmentIndexItemDto";
import type { PayInAdvanceWindowDto } from "@/types/generated/PayInAdvanceWindowDto";

type CardSortField = "installment_date" | "transaction_date" | "description" | "price";

function currentDateTimeLocal(): string {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${todayIsoDate()}T${hh}:${mm}`;
}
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
      cardTransactionIds: [] as number[],
      categoryIds: [] as string[],
      entityIds: [] as string[],
      duplicateFrom: undefined as number | undefined,
      allMonths: false,
    };
  }
  const qs = new URLSearchParams(urlSearch ?? window.location.search);
  const catRaw = qs.get("category_id");
  const entRaw = qs.get("entity_id");
  const dupRaw = qs.get("duplicate_from");
  const txIdsRaw = qs.get("card_transaction_ids");
  const cardTransactionIds = txIdsRaw
    ? txIdsRaw
        .split(",")
        .map((s) => Number(s.trim()))
        .filter((n) => Number.isFinite(n) && n > 0)
    : [];
  return {
    cardId: qs.get("user_card_id") ?? "",
    cardTransactionIds,
    categoryIds: catRaw ? [catRaw] : [],
    entityIds: entRaw ? [entRaw] : [],
    duplicateFrom: dupRaw && Number.isFinite(Number(dupRaw)) ? Number(dupRaw) : undefined,
    allMonths:
      qs.get("all_months") === "1" ||
      Boolean(catRaw) ||
      Boolean(entRaw) ||
      cardTransactionIds.length > 0,
  };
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
  const isMobile = useIsMobile();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPt = locale === "pt-BR";
  const rowColorMode = resolveRowColorMode(me?.preference?.row_color_mode);

  const initialParams = readCardUrlParams(urlSearch);
  const [filterCardId, setFilterCardId] = useState(initialParams.cardId);
  const [filterCardTxIds, setFilterCardTxIds] = useState<number[]>(
    initialParams.cardTransactionIds,
  );
  const [filterCategoryIds, setFilterCategoryIds] = useState<string[]>(initialParams.categoryIds);
  const [filterEntityIds, setFilterEntityIds] = useState<string[]>(initialParams.entityIds);
  const [search, setSearch] = useState("");
  const [advFilters, setAdvFilters] = useState<CardAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advDraft, setAdvDraft] = useState<CardAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advModalOpen, setAdvModalOpen] = useState(false);

  const [sortField, setSortField] = useState<CardSortField>("installment_date");
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [periodMode, setPeriodMode] = useState<"default" | "custom" | "all">(
    initialParams.allMonths ? "all" : "default",
  );
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[]>([]);
  const [showMonthGrid, setShowMonthGrid] = useState(true);

  const [checkedTxIds, setCheckedTxIds] = useState<number[]>([]);
  const lastAnchorInstallmentIdRef = useRef<number | null>(null);
  const shiftPressedRef = useShiftKeyHeld();
  const [deleteTarget, setDeleteTarget] = useState<CardInstallmentIndexItemDto | null>(null);
  const [showDeleteOpen, setShowDeleteOpen] = useState(false);
  const [advanceWindow, setAdvanceWindow] = useState<PayInAdvanceWindowDto | null>(null);
  const [allocationsOpen, setAllocationsOpen] = useState(false);

  // Form state (#new / #edit / #duplicate)
  const [formCardId, setFormCardId] = useState(initialParams.cardId);
  const [description, setDescription] = useState("");
  const [comment, setComment] = useState("");
  const [date, setDate] = useState(() => currentDateTimeLocal());
  const [priceCents, setPriceCents] = useState(0);
  const [installmentsCount, setInstallmentsCount] = useState("1");
  const [formCategoryIds, setFormCategoryIds] = useState<string[]>(
    view === "new" ? initialParams.categoryIds : [],
  );
  const [formEntityIds, setFormEntityIds] = useState<string[]>(
    view === "new" ? initialParams.entityIds : [],
  );
  const [confirmPaidHistory, setConfirmPaidHistory] = useState(false);
  const [splitMode, setSplitMode] = useState(false);
  const [draftLineItems, setDraftLineItems] = useState<DraftLineItem[]>([]);
  const [draftExchanges, setDraftExchanges] = useState<Record<number, DraftEntityExchange>>({});
  const [hydratedExchangeVersion, setHydratedExchangeVersion] = useState(0);
  const [installmentPriceOverrides, setInstallmentPriceOverrides] = useState<Record<string, number>>({});
  const [installmentDateOverrides, setInstallmentDateOverrides] = useState<Record<string, string>>({});
  const [installmentPeriodOverrides, setInstallmentPeriodOverrides] = useState<
    Record<string, { month: number; year: number }>
  >({});
  const [pendingFiles, setPendingFiles] = useState<File[]>([]);
  const [continueChain, setContinueChain] = useState(false);
  const [chainRecordIds, setChainRecordIds] = useState<number[]>([]);
  const [deletingAttachmentId, setDeletingAttachmentId] = useState<number | null>(null);
  const [editDeleteOpen, setEditDeleteOpen] = useState(false);
  const [appliedFiscalDraftId, setAppliedFiscalDraftId] = useState<number | null>(null);
  const [activeFiscalDraft, setActiveFiscalDraft] = useState<FiscalDraftPrefill | null>(null);
  const formRef = useRef<HTMLFormElement | null>(null);
  const hydratedDetailKeyRef = useRef<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const searchUrlKey = urlSearch ?? (typeof window !== "undefined" ? window.location.search : "");
  const fiscalDraftIdParam = view === "new" ? readFiscalDraftIdFromSearch(searchUrlKey) : null;
  const fiscalDraftQuery = useQuery({
    queryKey: ["fiscal-draft", fiscalDraftIdParam],
    queryFn: () => getFiscalDraft(fiscalDraftIdParam!),
    enabled: view === "new" && fiscalDraftIdParam !== null,
  });
  useEffect(() => {
    if (view !== "new") return;
    if (fiscalDraftIdParam === null) {
      setAppliedFiscalDraftId(null);
      setActiveFiscalDraft(null);
      return;
    }
    const draft = fiscalDraftQuery.data;
    if (!draft || draft.id !== fiscalDraftIdParam || appliedFiscalDraftId === draft.id) return;
    const prefill = buildFiscalDraftPrefill(draft, isPt);
    setDescription(prefill.description);
    setPriceCents(-prefill.totalCents);
    if (prefill.datetimeValue) setDate(prefill.datetimeValue);
    if (prefill.lineItems.length > 0) {
      setSplitMode(true);
      setDraftLineItems(prefill.lineItems);
    }
    setActiveFiscalDraft(prefill);
    setAppliedFiscalDraftId(draft.id);
  }, [view, fiscalDraftIdParam, fiscalDraftQuery.data, appliedFiscalDraftId, isPt]);
  useEffect(() => {
    const next = readCardUrlParams(searchUrlKey);
    setFilterCardId((prev) => {
      if (prev !== next.cardId) {
        setCheckedTxIds([]);
      }
      return next.cardId;
    });
    if (view === "index") {
      setFilterCardTxIds(next.cardTransactionIds);
      setFilterCategoryIds(next.categoryIds);
      setFilterEntityIds(next.entityIds);
      setPeriodMode(next.allMonths ? "all" : "default");
      setSelectedMonthYears([]);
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
    queryKey: ["line_items", "CardTransaction", detailTargetId],
    queryFn: () => listLineItems("CardTransaction", detailTargetId!),
    enabled:
      (view === "show" || view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      detailTargetId !== undefined,
  });
  const showAttachmentsQuery = useQuery({
    queryKey: ["attachments", "CardTransaction", transactionId],
    queryFn: () => listAttachments("CardTransaction", transactionId!),
    enabled: (view === "show" || view === "edit") && transactionId !== undefined,
  });
  const showExchangesQuery = useQuery({
    queryKey: ["entity_transactions", "CardTransaction", detailTargetId],
    queryFn: () => listEntityTransactions("CardTransaction", detailTargetId!),
    enabled:
      (view === "show" || view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      detailTargetId !== undefined,
  });
  const lineItemIdsForExchanges = (showLineItemsQuery.data?.line_items ?? [])
    .filter((item) => item.entity_id !== null)
    .map((item) => item.id);
  const showLineItemExchangesQuery = useQuery({
    queryKey: [
      "line_item_entity_transactions",
      detailTargetId,
      lineItemIdsForExchanges.join(","),
    ],
    queryFn: async () => {
      const pairs = await Promise.all(
        lineItemIdsForExchanges.map(async (liId) => {
          const res = await listEntityTransactions("LineItem", liId);
          return [liId, res.entity_transactions] as const;
        }),
      );
      return Object.fromEntries(pairs);
    },
    enabled:
      (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      lineItemIdsForExchanges.length > 0,
  });

  useEffect(() => {
    if (view === "new" && initialParams.duplicateFrom === undefined) {
      hydratedDetailKeyRef.current = null;
      setSplitMode(false);
      setDraftLineItems([]);
      setDraftExchanges({});
      setPendingFiles([]);
    }
  }, [view, initialParams.duplicateFrom]);

  useEffect(() => {
    if (!detailQuery.data) return;
    if (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) {
      const hydrationKey = `${view}:${transactionId ?? initialParams.duplicateFrom ?? ""}`;
      if (hydratedDetailKeyRef.current === hydrationKey) return;
      hydratedDetailKeyRef.current = hydrationKey;
      const tx = detailQuery.data.transaction;
      setFormCardId(String(tx.user_card_id));
      setDescription(tx.description);
      setComment(view === "new" && initialParams.duplicateFrom !== undefined ? "" : (tx.comment ?? ""));
      setDate(tx.date);
      setPriceCents(tx.price);
      setInstallmentsCount(String(tx.card_installments_count));
      setFormCategoryIds(detailQuery.data.categories.map((c) => String(c.id)));
      setFormEntityIds(detailQuery.data.entities.map((e) => String(e.id)));
      setConfirmPaidHistory(tx.paid);
    }
  }, [detailQuery.data, view, transactionId, initialParams.duplicateFrom]);

  useEffect(() => {
    const items = showLineItemsQuery.data?.line_items ?? [];
    if (
      (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      items.length > 0
    ) {
      const etByLineItem = showLineItemExchangesQuery.data ?? {};
      const isDuplicateHydration = view === "new" && initialParams.duplicateFrom !== undefined;
      setSplitMode(true);
      setDraftLineItems(
        items.map((item, idx) => {
          const et = etByLineItem[item.id]?.[0];
          return {
            key: `li-${item.id}-${idx}`,
            description: item.description,
            item_kind: item.item_kind === "discount" ? "discount" : "product",
            price: item.price,
            category_id: item.category_id !== null ? String(item.category_id) : "",
            entity_id: item.entity_id !== null ? String(item.entity_id) : "",
            exchange:
              et && (et.exchanges.length > 0 || et.price_to_be_returned !== 0)
                ? {
                    entity_id: et.entity_id,
                    price: et.price,
                    price_to_be_returned: et.price_to_be_returned,
                    loan_return_percentage: et.loan_return_percentage,
                    exchanges: et.exchanges.map((ex) => ({
                      bound_type: ex.bound_type === "card_bound" ? "card_bound" : "standalone",
                      exchange_type:
                        ex.exchange_type === "non_monetary" ? "non_monetary" : "monetary",
                      price: ex.price,
                      date: ex.date,
                      month: ex.month,
                      year: ex.year,
                      paid: isDuplicateHydration ? false : Boolean(ex.cash_transaction_paid),
                      locked: isDuplicateHydration ? false : Boolean(ex.cash_transaction_paid),
                    })),
                  }
                : undefined,
          };
        }),
      );
    }
  }, [showLineItemsQuery.data, showLineItemExchangesQuery.data, view, initialParams.duplicateFrom]);

  useEffect(() => {
    const ets = showExchangesQuery.data?.entity_transactions ?? [];
    if (
      (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      ets.length > 0
    ) {
      const isDuplicateHydration = view === "new" && initialParams.duplicateFrom !== undefined;
      const map: Record<number, DraftEntityExchange> = {};
      for (const et of ets) {
        if (et.exchanges.length > 0 || et.price_to_be_returned !== 0) {
          const firstBound = et.exchanges[0]?.bound_type === "card_bound" ? "card_bound" : "standalone";
          const firstType =
            et.exchanges[0]?.exchange_type === "non_monetary" ? "non_monetary" : "monetary";
          map[et.entity_id] = {
            entity_id: et.entity_id,
            price: et.price,
            price_to_be_returned: et.price_to_be_returned,
            loan_return_percentage: et.loan_return_percentage,
            default_bound_type: firstBound,
            default_exchange_type: firstType,
            exchanges: et.exchanges.map((ex) => ({
              bound_type: ex.bound_type === "card_bound" ? "card_bound" : "standalone",
              exchange_type: ex.exchange_type === "non_monetary" ? "non_monetary" : "monetary",
              price: ex.price,
              date: ex.date,
              month: ex.month,
              year: ex.year,
              paid: isDuplicateHydration ? false : Boolean(ex.cash_transaction_paid),
              locked: isDuplicateHydration ? false : Boolean(ex.cash_transaction_paid),
            })),
          };
        }
      }
      setDraftExchanges(map);
      if (isDuplicateHydration) {
        setHydratedExchangeVersion((v) => v + 1);
      }
    }
  }, [showExchangesQuery.data, view, initialParams.duplicateFrom]);

  const indexQuery = useQuery({
    queryKey: [
      "card_installments",
      filterCardId,
      filterCardTxIds,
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
        card_transaction_ids: filterCardTxIds.length > 0 ? filterCardTxIds : undefined,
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
        avatarAttachmentId: e.avatar_attachment_id,
      })),
    [entities],
  );

  const isBx = Boolean(filterCardId);
  const bxCard = isBx ? cards.find((c) => c.id === Number(filterCardId)) : undefined;
  const activeFormCardId = formCardId ? Number(formCardId) : (cards[0]?.id ?? 0);
  const selectedFormCard = cards.find((c) => c.id === activeFormCardId);
  const isFormNonCredit = selectedFormCard ? selectedFormCard.card_kind !== "credit" : false;
  const hasExchangeCategorySelected = categories.some(
    (c) =>
      c.built_in &&
      c.category_name.toUpperCase() === "EXCHANGE" &&
      formCategoryIds.includes(String(c.id)),
  );
  const formEntityIdsKey = formEntityIds.join(",");

  useEffect(() => {
    if (view !== "new" || initialParams.duplicateFrom === undefined || splitMode) return;
    if (!hasExchangeCategorySelected) return;
    const selectedIds = formEntityIdsKey
      .split(",")
      .map(Number)
      .filter((n) => Number.isFinite(n) && n > 0);
    if (selectedIds.length === 0) return;
    const effectiveInstallments = isFormNonCredit ? 1 : Math.max(1, Number(installmentsCount) || 1);
    const firstDraft = buildInstallmentDrafts({
      priceCents,
      installmentsCount: effectiveInstallments,
      date,
      isNonCredit: isFormNonCredit,
      dueDateDay: selectedFormCard?.due_date_day,
      daysUntilDueDate: selectedFormCard?.days_until_due_date,
    })[0];
    const firstBillingDate =
      !isFormNonCredit &&
      typeof selectedFormCard?.due_date_day === "number" &&
      typeof selectedFormCard?.days_until_due_date === "number"
        ? calculateCardBillingDueDate(
            date,
            selectedFormCard.due_date_day,
            selectedFormCard.days_until_due_date,
          ).date
        : firstDraft?.date;
    setDraftExchanges((prev) =>
      syncDraftExchangesForDuplicate({
        prev,
        selectedEntityIds: selectedIds,
        parentPriceCents: priceCents,
        installmentsCount: effectiveInstallments,
        defaultDate: date,
        firstBillingDate,
        cardDueDateDay: selectedFormCard?.due_date_day ?? null,
        isCardTransaction: true,
        isNonCreditCard: isFormNonCredit,
      }),
    );
  }, [
    view,
    initialParams.duplicateFrom,
    splitMode,
    hasExchangeCategorySelected,
    formEntityIdsKey,
    priceCents,
    installmentsCount,
    date,
    formCardId,
    isFormNonCredit,
    selectedFormCard?.due_date_day,
    selectedFormCard?.days_until_due_date,
    hydratedExchangeVersion,
  ]);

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

  const countsByMonthForYear = useMemo(
    () => buildCountsByMonthForYear(indexData?.month_year_counts, filterYear),
    [indexData?.month_year_counts, filterYear],
  );

  const availableYears = useMemo(
    () => buildAvailableYears(indexData?.available_years, filterYear),
    [indexData?.available_years, filterYear],
  );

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
    const details = getErrorToastDetails(
      locale,
      err instanceof ApiClientError ? err.body.error_key : undefined,
    );
    setErrorText(details.message);
    notifyError(details.message, {
      title: details.title,
      suggestedFix: details.suggestedFix,
    });
  };

  const invalidateCardQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["card_installments"] });
    await queryClient.invalidateQueries({ queryKey: ["card_transactions"] });
    await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
    await queryClient.invalidateQueries({ queryKey: ["categories"] });
    await queryClient.invalidateQueries({ queryKey: ["entities"] });
  };

  const saveMutation = useMutation({
    mutationFn: async (opts?: { finishChain?: boolean }) => {
      const parsedCategories = splitMode
        ? []
        : formCategoryIds.map(Number).filter((n) => Number.isFinite(n));
      const parsedEntities = splitMode
        ? []
        : formEntityIds.map(Number).filter((n) => Number.isFinite(n));

      const normalizedDate = date;
      const isEditMode = view === "edit" && transactionId !== undefined;
      const isDuplicateMode = !isEditMode && initialParams.duplicateFrom !== undefined;
      const persistedForPayload = isEditMode ? detailQuery.data?.installments : undefined;
      const computedDrafts = buildInstallmentDrafts({
        persistedInstallments: persistedForPayload,
        priceCents,
        installmentsCount: Number(installmentsCount) || 1,
        date: normalizedDate,
        isNonCredit: isFormNonCredit,
        dueDateDay: selectedFormCard?.due_date_day,
        daysUntilDueDate: selectedFormCard?.days_until_due_date,
      }).map((inst) => {
        const periodOverride = installmentPeriodOverrides[inst.key];
        return {
          ...inst,
          priceCents: installmentPriceOverrides[inst.key] ?? inst.priceCents,
          date: installmentDateOverrides[inst.key] ?? inst.date,
          month: periodOverride ? periodOverride.month : inst.month,
          year: periodOverride ? periodOverride.year : inst.year,
        };
      });
      const hasInstallmentOverrides =
        Object.keys(installmentPriceOverrides).length > 0 ||
        Object.keys(installmentDateOverrides).length > 0 ||
        Object.keys(installmentPeriodOverrides).length > 0;
      const installmentCountChanged =
        isEditMode &&
        persistedForPayload !== undefined &&
        computedDrafts.length !== persistedForPayload.length;
      const priceChanged =
        isEditMode &&
        detailQuery.data !== undefined &&
        priceCents !== detailQuery.data.transaction.price;
      const installmentsPayload =
        hasInstallmentOverrides || installmentCountChanged || priceChanged
          ? computedDrafts.map((inst) => {
              const numericId = Number(inst.key);
              const existingId =
                isEditMode && Number.isFinite(numericId) && !inst.key.startsWith("draft-")
                  ? numericId
                  : undefined;
              return {
                ...(existingId !== undefined ? { id: existingId } : {}),
                number: inst.number,
                date: inst.date,
                month: inst.month,
                year: inst.year,
                price: inst.priceCents,
              };
            })
          : undefined;

      const res = isEditMode
        ? await updateCardTransactionApi(transactionId, {
            user_card_id: activeFormCardId,
            description: description.trim(),
            comment: comment.trim() || null,
            date: normalizedDate,
            price: priceCents,
            category_ids: parsedCategories,
            entity_ids: parsedEntities,
            historical_correction_confirmation: confirmPaidHistory,
            installments: installmentsPayload,
          })
        : await createCardTransactionApi({
            user_card_id: activeFormCardId,
            description: description.trim(),
            comment: comment.trim() || undefined,
            date: normalizedDate,
            price: priceCents,
            installments_count: isFormNonCredit ? 1 : Number(installmentsCount) || 1,
            category_ids: parsedCategories,
            entity_ids: parsedEntities,
            installments: installmentsPayload,
          });

      const txId = res.transaction.id;

      if (splitMode && draftLineItems.length >= 2) {
        await replaceLineItemsApi({
          transactable_type: "CardTransaction",
          transactable_id: txId,
          items: draftLineItems.map((item) => {
            const hasExchange =
              Boolean(item.exchange) &&
              ((item.exchange?.exchanges.length ?? 0) > 0 ||
                (item.exchange?.price_to_be_returned ?? 0) !== 0);
            return {
              description: item.description.trim() || (isPt ? "Item" : "Item"),
              item_kind: item.item_kind,
              price: item.price,
              category_id: item.category_id ? Number(item.category_id) : null,
              entity_id: item.entity_id ? Number(item.entity_id) : null,
              ...(hasExchange && item.exchange
                ? {
                    price_to_be_returned: item.exchange.price_to_be_returned,
                    exchanges: item.exchange.exchanges.map((row) => ({
                      bound_type: row.bound_type,
                      exchange_type: row.exchange_type,
                      price: row.price,
                      date: row.date,
                      month: row.month,
                      year: row.year,
                    })),
                    historical_correction_confirmation: confirmPaidHistory,
                  }
                : {}),
            };
          }),
        });
      }

      if (!splitMode) {
        for (const entId of parsedEntities) {
          const ex = draftExchanges[entId];
          if (ex && (ex.exchanges.length > 0 || ex.price_to_be_returned !== 0)) {
            await upsertEntityTransactionApi({
              transactable_type: "CardTransaction",
              transactable_id: txId,
              entity_id: entId,
              price: ex.price,
              price_to_be_returned: ex.price_to_be_returned,
              exchanges: ex.exchanges.map((row) => ({
                bound_type: row.bound_type,
                exchange_type: row.exchange_type,
                price: row.price,
                date: row.date,
                month: row.month,
                year: row.year,
              })),
              historical_correction_confirmation: confirmPaidHistory,
            });
          }
        }
      }

      for (const file of pendingFiles) {
        await uploadAttachmentApi("CardTransaction", txId, file);
      }

      if (view === "new" && activeFiscalDraft) {
        if (activeFiscalDraft.accessKey) {
          try {
            await linkFiscalDocumentApi({
              access_key: activeFiscalDraft.accessKey,
              transactable_type: "CardTransaction",
              transactable_id: txId,
            });
          } catch {
            // Keep transaction save succeeding even if duplicate link exists
          }
        }
        try {
          await deleteFiscalDraftApi(activeFiscalDraft.draftId);
        } catch {
          // Draft may already have been deleted
        }
        await queryClient.invalidateQueries({ queryKey: ["fiscal-drafts"] });
      }

      return { res, finishChain: opts?.finishChain ?? false, isDuplicateMode };
    },
    onSuccess: async ({ res, finishChain, isDuplicateMode }) => {
      setErrorText(null);
      notifySuccess(
        view === "edit"
          ? isPt
            ? "Transação de cartão atualizada."
            : "Card transaction updated."
          : isPt
            ? "Transação de cartão criada."
            : "Card transaction created.",
      );
      await invalidateCardQueries();
      await queryClient.invalidateQueries({
        queryKey: ["card_transaction", res.transaction.id],
      });

      const nextChainIds = Array.from(new Set([...chainRecordIds, res.transaction.id]));

      if (view === "new" && continueChain && !finishChain) {
        setChainRecordIds(nextChainIds);
        setPriceCents(0);
        setPendingFiles([]);
        setInstallmentPriceOverrides({});
        setInstallmentDateOverrides({});
        setInstallmentPeriodOverrides({});
        setComment("");
        if (!isDuplicateMode) {
          setDescription("");
          setInstallmentsCount("1");
          setFormCategoryIds([]);
          setFormEntityIds([]);
          setSplitMode(false);
          setDraftLineItems([]);
          setDraftExchanges({});
        }
        return;
      }

      const params = new URLSearchParams();
      if (formCardId) params.set("user_card_id", formCardId);
      if (view === "new" && (chainRecordIds.length > 0 || finishChain)) {
        params.set("card_transaction_ids", nextChainIds.join(","));
      }
      setChainRecordIds([]);
      const qs = params.toString();
      navigate(qs ? `/card-transactions?${qs}` : "/card-transactions");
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
      notifySuccess(isPt ? "Adiantamento de cartão registrado." : "Card paid in advance.");
      await invalidateCardQueries();
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, confirmHistory }: { id: number; confirmHistory: boolean }) =>
      deleteCardTransactionApi(id, confirmHistory),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      setShowDeleteOpen(false);
      notifySuccess(isPt ? "Transação de cartão excluída." : "Card transaction deleted.");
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
      notifySuccess(isPt ? "Transações adicionadas à assinatura." : "Added to subscription.");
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
    const isDuplicate = !isEdit && initialParams.duplicateFrom !== undefined;
    const formMode = isEdit ? "edit" : isDuplicate ? "duplicate" : "new";
    const backHref = formCardId
      ? `/card-transactions?user_card_id=${formCardId}`
      : "/card-transactions";

    const editTx = detailQuery.data?.transaction;
    const persistedInstallments = isEdit ? detailQuery.data?.installments : undefined;
    const installmentDrafts = buildInstallmentDrafts({
      persistedInstallments,
      priceCents,
      installmentsCount: Number(installmentsCount) || 1,
      date,
      isNonCredit: isFormNonCredit,
      dueDateDay: selectedFormCard?.due_date_day,
      daysUntilDueDate: selectedFormCard?.days_until_due_date,
    }).map((inst) => {
      const periodOverride = installmentPeriodOverrides[inst.key];
      return {
        ...inst,
        priceCents: installmentPriceOverrides[inst.key] ?? inst.priceCents,
        date: installmentDateOverrides[inst.key] ?? inst.date,
        month: periodOverride ? periodOverride.month : inst.month,
        year: periodOverride ? periodOverride.year : inst.year,
      };
    });

    const focusSelectTrigger = (id: string) => {
      const el = document.getElementById(id);
      if (!el) return;
      if (document.activeElement === el) {
        el.click();
      } else {
        el.focus();
      }
    };

    const quickJumpFields: QuickJumpField[] = [
      {
        key: "description",
        label: t.descriptionLabel,
        targetId: "card-tx-desc",
        focus: () => document.getElementById("card-tx-desc")?.focus(),
      },
      {
        key: "comment",
        label: isPt ? "Comentário" : "Comment",
        targetId: "card-tx-comment",
        focus: () => document.getElementById("card-tx-comment")?.focus(),
      },
      {
        key: "card",
        label: t.cardLabel,
        targetId: "card-tx-card",
        focus: () => focusSelectTrigger("card-tx-card"),
      },
      ...(!splitMode
        ? [
            {
              key: "category",
              label: t.subCategories,
              targetId: "card-tx-category-add",
              focus: () => focusSelectTrigger("card-tx-category-add"),
            },
            {
              key: "entity",
              label: t.subEntities,
              targetId: "card-tx-entity-add",
              focus: () => focusSelectTrigger("card-tx-entity-add"),
            },
          ]
        : []),
      {
        key: "date",
        label: t.dateLabel,
        targetId: "card-tx-date",
        focus: () => document.getElementById("card-tx-date")?.focus(),
      },
      {
        key: "time",
        label: isPt ? "Hora" : "Time",
        targetId: "card-tx-date-time",
        focus: () => document.getElementById("card-tx-date-time")?.focus(),
      },
      {
        key: "price",
        label: t.amountLabel,
        targetId: "card-tx-price",
        focus: () => document.getElementById("card-tx-price")?.focus(),
      },
      ...(!isFormNonCredit
        ? [
            {
              key: "installments",
              label: t.installmentsLabel,
              targetId: "card-tx-inst-wrap",
              focus: () => document.getElementById("card-tx-inst")?.focus(),
            },
          ]
        : []),
    ];

    const chainLabel = isDuplicate
      ? isPt
        ? "Duplicar mais"
        : "Duplicate more"
      : isPt
        ? "Criar mais"
        : "Create more";

    const isChainProduct = !isEdit && chainRecordIds.length > 0;
    const handleFinishChainWithoutSaving = () => {
      if (!isChainProduct) return;
      const params = new URLSearchParams();
      if (formCardId) params.set("user_card_id", formCardId);
      params.set("card_transaction_ids", chainRecordIds.join(","));
      setChainRecordIds([]);
      const qs = params.toString();
      navigate(qs ? `/card-transactions?${qs}` : "/card-transactions");
    };

    const focusInstallmentCard = (num: number) => {
      const cardEl = document.querySelector<HTMLElement>(`[data-installment-number="${num}"]`);
      if (typeof cardEl?.scrollIntoView === "function") {
        cardEl.scrollIntoView({ behavior: "smooth", inline: "center", block: "center" });
      }
      const target =
        document.getElementById(`tx-inst-${num}-date`) ??
        document.getElementById(`tx-inst-${num}-price`) ??
        document.getElementById(`tx-inst-${num}-lock`);
      target?.focus();
    };

    const attachmentsTrigger = (
      <TransactionAttachmentsModal
        buttonId="card-tx-attachments-btn"
        showLabel
        buttonClassName="h-10 w-auto min-w-44 justify-center gap-2 px-4 sm:min-w-48"
        existingAttachments={isEdit ? (showAttachmentsQuery.data?.attachments ?? []) : []}
        pendingFiles={pendingFiles}
        onChangePendingFiles={setPendingFiles}
        deletingId={deletingAttachmentId}
        onDeleteExistingAttachment={
          isEdit && transactionId !== undefined
            ? async (attId) => {
                setDeletingAttachmentId(attId);
                try {
                  await deleteAttachmentApi(attId);
                  await queryClient.invalidateQueries({
                    queryKey: ["attachments", "CardTransaction", transactionId],
                  });
                  notifySuccess(isPt ? "Anexo removido." : "Attachment removed.");
                } catch (err) {
                  handleApiError(err);
                } finally {
                  setDeletingAttachmentId(null);
                }
              }
            : undefined
        }
      />
    );

    return (
      <>
        <FormScreenShell
          mode={formMode}
          backTo={backHref}
          errorText={errorText}
          floatingTopAction={
            view === "new" ? (
              <SafeLink
                to={
                  fiscalDraftIdParam
                    ? `/cash/new?fiscal_receipt_draft_id=${fiscalDraftIdParam}`
                    : "/cash/new"
                }
                title={isPt ? "Mudar para transação em caixa" : "Switch to cash transaction"}
                aria-label={isPt ? "Mudar para transação em caixa" : "Switch to cash transaction"}
                className="group inline-flex h-7 items-center gap-1 rounded-full border border-border/80 bg-background/95 px-2 text-xs font-medium text-muted-foreground shadow-xs backdrop-blur-sm transition-all hover:border-sky-500/60 hover:text-sky-700 dark:hover:text-sky-300"
              >
                <HelpCircle className="h-3.5 w-3.5 shrink-0" />
                <span className="hidden max-w-0 overflow-hidden whitespace-nowrap transition-all duration-150 group-hover:max-w-[14rem] sm:inline">
                  {isPt ? "Mudar para caixa" : "Switch to cash transaction"}
                </span>
              </SafeLink>
            ) : undefined
          }
        >
          <form
            ref={formRef}
            className="space-y-3.5"
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              if (!description.trim() || !activeFormCardId) return;
              saveMutation.mutate({});
            }}
          >
            {activeFiscalDraft && (
              <div
                data-testid="fiscal-draft-banner"
                className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-sky-300/70 bg-sky-50/70 px-3 py-1.5 text-xs text-sky-900 dark:border-sky-700/60 dark:bg-sky-950/30 dark:text-sky-200"
              >
                <span className="font-medium">
                  {isPt
                    ? `Cupom salvo aplicado: ${activeFiscalDraft.issuer}`
                    : `Saved receipt applied: ${activeFiscalDraft.issuer}`}
                </span>
                <span className="font-mono">{formatCents(activeFiscalDraft.totalCents)}</span>
              </div>
            )}
            {/* Row 1: Description in OutdoorInput */}
            <OutdoorInput
              id="card-tx-desc"
              aria-label={t.descriptionLabel}
              placeholder={t.descriptionLabel}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              autoFocus
              autoComplete="off"
              required
            />

            {/* Row 2: Comment in AutoGrowTextarea */}
            <AutoGrowTextarea
              id="card-tx-comment"
              aria-label={isPt ? "Comentário" : "Comment"}
              placeholder={isPt ? "Comentário opcional..." : "Optional comment..."}
              value={comment}
              onChange={(e) => setComment(e.target.value)}
            />

            {/* Row 3: Card, Category, Entity, Date/Time, Price + =, Installments */}
            <div className="flex flex-wrap items-center gap-2 lg:flex-nowrap">
              <div className="w-full sm:w-48 lg:w-40 lg:flex-none xl:w-48">
                <Select
                  id="card-tx-card"
                  ariaLabel={t.cardLabel}
                  value={String(activeFormCardId || "")}
                  onValueChange={setFormCardId}
                  searchable
                  options={cards.map((c) => ({
                    value: String(c.id),
                    label: `${c.name} (${c.card_kind})`,
                  }))}
                />
              </div>

              <div
                className={`grid w-full grid-cols-2 gap-2 lg:min-w-0 lg:flex-1 ${
                  splitMode ? "pointer-events-none opacity-50" : ""
                }`}
              >
                <Select
                  id="card-tx-category-add"
                  ariaLabel={t.subCategories}
                  value=""
                  disabled={splitMode}
                  searchable
                  placeholder={isPt ? "+ Categoria" : "+ Category"}
                  onValueChange={(val) => {
                    if (val && !formCategoryIds.includes(val)) {
                      setFormCategoryIds([...formCategoryIds, val]);
                    }
                  }}
                  options={categoryOptions}
                />
                <Select
                  id="card-tx-entity-add"
                  ariaLabel={t.subEntities}
                  value=""
                  disabled={splitMode}
                  searchable
                  placeholder={isPt ? "+ Entidade" : "+ Entity"}
                  onValueChange={(val) => {
                    if (val && !formEntityIds.includes(val)) {
                      setFormEntityIds([...formEntityIds, val]);
                    }
                  }}
                  options={entityOptions}
                />
              </div>

              <div className="w-full sm:w-auto lg:w-[14.75rem] lg:flex-none xl:w-[16rem]">
                <DatetimePickerInput
                  id="card-tx-date"
                  label={t.dateLabel}
                  value={date}
                  onChange={setDate}
                  showTime
                  hideLabel
                  required
                />
              </div>

              <div className="w-full sm:w-52 lg:w-[11.5rem] lg:flex-none xl:w-[13rem]">
                <CurrencyInput
                  id="card-tx-price"
                  label={t.amountLabel}
                  valueCents={priceCents}
                  onChangeCents={(next) => {
                    setPriceCents(next);
                    setInstallmentPriceOverrides({});
                  }}
                  hideLabel
                  compactSign
                  endAdornment={
                    <button
                      type="button"
                      tabIndex={-1}
                      aria-label={
                        isPt
                          ? "Calcular valor total das parcelas"
                          : "Calculate total from installments"
                      }
                      title={
                        isPt
                          ? "Calcular valor total das parcelas"
                          : "Calculate total from installments"
                      }
                      onClick={() => {
                        const snapshot: Record<string, number> = {};
                        let total = 0;
                        for (const inst of installmentDrafts) {
                          snapshot[inst.key] = inst.priceCents;
                          total += inst.priceCents;
                        }
                        setInstallmentPriceOverrides(snapshot);
                        setPriceCents(total);
                      }}
                      className="inline-flex h-10 w-9 shrink-0 cursor-pointer items-center justify-center rounded-r-sm border border-l-0 border-slate-300/90 bg-white font-mono text-sm font-bold text-foreground transition-colors hover:bg-accent dark:border-slate-700/90 dark:bg-slate-950/60 dark:text-slate-200 dark:hover:bg-slate-800"
                    >
                      =
                    </button>
                  }
                />
              </div>

              <div
                id="card-tx-inst-wrap"
                className="flex h-10 w-full items-stretch overflow-hidden rounded-sm border border-slate-300/90 bg-white shadow-xs transition-[border-color,box-shadow] focus-within:border-sky-500/80 focus-within:ring-2 focus-within:ring-sky-500/25 sm:w-40 lg:w-[8.75rem] lg:flex-none xl:w-[9.5rem] dark:border-slate-700/90 dark:bg-slate-950/60 dark:focus-within:border-sky-400/80 dark:focus-within:ring-sky-400/25"
              >
                <input
                  id="card-tx-inst"
                  aria-label={t.installmentsLabel}
                  type="number"
                  min={1}
                  max={120}
                  disabled={isFormNonCredit}
                  value={isFormNonCredit ? "1" : installmentsCount}
                  onFocus={(e) => e.currentTarget.select()}
                  onChange={(e) => {
                    setInstallmentsCount(e.target.value);
                    setInstallmentPriceOverrides({});
                    setInstallmentDateOverrides({});
                    setInstallmentPeriodOverrides({});
                  }}
                  className="w-10 min-w-0 flex-1 bg-transparent px-1.5 text-center font-mono text-sm font-semibold text-foreground focus:outline-none disabled:cursor-not-allowed disabled:opacity-60 dark:text-slate-100"
                />
                <span className="flex shrink-0 items-center border-l border-border/70 bg-muted/40 px-2 text-xs font-medium text-muted-foreground select-none">
                  {isPt ? "parcelas" : "installments"}
                </span>
              </div>
            </div>

            {/* Row 4: Single Purchase / Split Purchase + Entity Exchange Modal */}
            <TransactionAllocationsAndSplit
              splitMode={splitMode}
              onSplitModeChange={setSplitMode}
              splitSupported={!isEdit || (detailQuery.data?.installments.length ?? 1) <= 1}
              parentPriceCents={priceCents}
              selectedCategoryIds={formCategoryIds}
              onRemoveCategory={(id) =>
                setFormCategoryIds(formCategoryIds.filter((c) => c !== id))
              }
              selectedEntityIds={formEntityIds}
              onRemoveEntity={(id) => {
                setFormEntityIds(formEntityIds.filter((e) => e !== id));
                const nextEx = { ...draftExchanges };
                delete nextEx[Number(id)];
                setDraftExchanges(nextEx);
              }}
              categories={categories}
              entities={entities}
              categoryOptions={categoryOptions}
              entityOptions={entityOptions}
              draftLineItems={draftLineItems}
              onChangeDraftLineItems={setDraftLineItems}
              draftExchanges={draftExchanges}
              onChangeDraftExchanges={setDraftExchanges}
              defaultDate={date}
              firstBillingDate={
                !isFormNonCredit &&
                typeof selectedFormCard?.due_date_day === "number" &&
                typeof selectedFormCard?.days_until_due_date === "number"
                  ? calculateCardBillingDueDate(
                      date,
                      selectedFormCard.due_date_day,
                      selectedFormCard.days_until_due_date,
                    ).date
                  : installmentDrafts[0]?.date
              }
              cardDueDateDay={selectedFormCard?.due_date_day ?? null}
              isCardTransaction
              isNonCreditCard={isFormNonCredit}
              parentInstallmentsCount={isFormNonCredit ? 1 : Number(installmentsCount) || 1}
              onEnsureExchangeCategory={() => {
                const exCat = categories.find(
                  (c) => c.built_in && c.category_name.toUpperCase() === "EXCHANGE",
                );
                if (exCat && !formCategoryIds.includes(String(exCat.id))) {
                  setFormCategoryIds((prev) =>
                    prev.includes(String(exCat.id)) ? prev : [...prev, String(exCat.id)],
                  );
                }
              }}
            />

            {/* Row 5: Installments Section */}
            <TransactionInstallmentsSection
              items={installmentDrafts}
              onChangeItemPrice={(key, nextCents) =>
                setInstallmentPriceOverrides((prev) => ({
                  ...prev,
                  [key]: nextCents,
                }))
              }
              onChangeItemDate={(key, nextDateTime) =>
                setInstallmentDateOverrides((prev) => ({
                  ...prev,
                  [key]: nextDateTime,
                }))
              }
              onChangeItemMonthYear={(key, nextMonth, nextYear) =>
                setInstallmentPeriodOverrides((prev) => ({
                  ...prev,
                  [key]: { month: nextMonth, year: nextYear },
                }))
              }
            />

            {/* Row 6: Chain checkbox (#new) or Paid History Confirmation (#edit) */}
            {!isEdit ? (
              <label className="flex cursor-pointer items-center justify-center gap-2 text-sm font-medium text-foreground">
                <input
                  type="checkbox"
                  checked={continueChain}
                  onChange={(e) => setContinueChain(e.target.checked)}
                  className="h-4 w-4 rounded border-border accent-sky-600"
                />
                <span>{chainLabel}</span>
              </label>
            ) : (
              editTx?.paid && (
                <label className="flex cursor-pointer items-center justify-center gap-2 text-sm font-medium text-amber-700 dark:text-amber-300">
                  <input
                    type="checkbox"
                    checked={confirmPaidHistory}
                    onChange={(e) => setConfirmPaidHistory(e.target.checked)}
                    className="h-4 w-4 rounded border-amber-500 accent-amber-600"
                  />
                  <span>
                    {isPt
                      ? "Confirmar correção em histórico pago"
                      : "Confirm historical correction on paid transaction"}
                  </span>
                </label>
              )
            )}

            {/* Row 7: FormActionRow */}
            <FormActionRow
              submitting={saveMutation.isPending}
              deleting={deleteMutation.isPending}
              extraActions={
                !isEdit ? (
                  <>
                    <Button
                      type="button"
                      variant="outline"
                      className="min-w-44 sm:min-w-56"
                      disabled={!isChainProduct}
                      onClick={handleFinishChainWithoutSaving}
                    >
                      {isPt ? "Finalizar sem salvar" : "Finish Chain without Saving"}
                    </Button>
                    {attachmentsTrigger}
                  </>
                ) : (
                  <>
                    <SafeLink
                      to={`/card-transactions/new?duplicate_from=${transactionId}&user_card_id=${activeFormCardId}`}
                      className="inline-flex h-10 min-w-44 items-center justify-center gap-2 rounded-sm border border-orange-500/60 bg-orange-500/10 px-4 py-2 text-sm font-medium text-orange-800 transition-colors hover:bg-orange-500/20 sm:min-w-48 dark:text-orange-300"
                    >
                      <Copy className="h-4 w-4" />
                      <span>{isPt ? "Duplicar" : "Duplicate"}</span>
                    </SafeLink>
                    {attachmentsTrigger}
                  </>
                )
              }
              onDelete={
                isEdit && transactionId !== undefined ? () => setEditDeleteOpen(true) : undefined
              }
            />
          </form>

          <TransactionQuickJump
            formRef={formRef}
            fields={quickJumpFields}
            onFinishChainWithoutSaving={!isEdit ? handleFinishChainWithoutSaving : undefined}
            canFinishChainWithoutSaving={isChainProduct}
            onToggleChain={!isEdit ? () => setContinueChain((prev) => !prev) : undefined}
            chainLabel={!isEdit ? chainLabel : undefined}
            onOpenAttachments={() => document.getElementById("card-tx-attachments-btn")?.click()}
            attachmentsTargetId="card-tx-attachments-btn"
            singleQuickJump={
              !splitMode
                ? {
                    onFocusCategoriesStack: () =>
                      document.getElementById("single-categories-stack")?.focus(),
                    onFocusEntitiesStack: () =>
                      document.getElementById("single-entities-stack")?.focus(),
                  }
                : undefined
            }
            installmentCount={installmentDrafts.length}
            onFocusInstallment={focusInstallmentCard}
            splitQuickJump={
              splitMode
                ? {
                    lineItemCount: draftLineItems.length,
                    onAddItem: () => document.getElementById("split-add-item-btn")?.click(),
                    onOpenDefaults: () => document.getElementById("split-defaults-btn")?.click(),
                    onAddDiscount: () => document.getElementById("split-add-discount-btn")?.click(),
                    onFocusLineItem: (num) => {
                      const idx = num - 1;
                      const item = draftLineItems[idx];
                      const targetId =
                        item?.item_kind === "discount" ? `li-price-${idx}` : `li-desc-${idx}`;
                      document.getElementById(targetId)?.focus();
                    },
                  }
                : undefined
            }
          />
        </FormScreenShell>

        {isEdit && transactionId !== undefined && (
          <ConfirmDeleteDialog
            open={editDeleteOpen}
            targetName={editTx?.description ?? description}
            pending={deleteMutation.isPending}
            onClose={() => setEditDeleteOpen(false)}
            onConfirm={() =>
              deleteMutation.mutate({
                id: transactionId,
                confirmHistory: confirmPaidHistory,
              })
            }
          />
        )}
      </>
    );
  }

  // --- Dedicated #show screen ---
  if (view === "show" && transactionId !== undefined) {
    const detail = detailQuery.data;
    const tx = detail?.transaction;
    const backHref = tx
      ? `/card-transactions?user_card_id=${tx.user_card_id}`
      : "/card-transactions";
    const cardInfo = tx ? cards.find((c) => c.id === tx.user_card_id) : undefined;
    const lineItems = showLineItemsQuery.data?.line_items ?? [];
    const attachments = showAttachmentsQuery.data?.attachments ?? [];
    const entityTxs = (showExchangesQuery.data?.entity_transactions ?? []).filter(
      (et) => et.exchanges.length > 0 || et.price_to_be_returned !== 0,
    );
    const paidInstallmentsCount = (detail?.installments ?? []).filter((i) => i.paid).length;
    const totalInstallmentsCount = detail?.installments.length ?? 0;
    const isPartiallyPaid =
      !tx?.paid && paidInstallmentsCount > 0 && paidInstallmentsCount < totalInstallmentsCount;
    const isCreditCard = cardInfo?.card_kind === "credit" || !cardInfo;
    const links = detail?.links;
    const hasAnyLinks = Boolean(
      links &&
        (links.subscription ||
          links.advance_cash_transaction ||
          links.reference ||
          links.descendants.length > 0),
    );
    const linkHrefForTyped = (recordType: string, id: number) => {
      if (recordType === "CashTransaction") return `/cash/${id}`;
      if (recordType === "CardTransaction") return `/card-transactions/${id}`;
      if (recordType === "Budget") return `/budgets/${id}`;
      return `/card-transactions/${id}`;
    };
    const linkLabelForTyped = (recordType: string) => {
      if (recordType === "CashTransaction") return isPt ? "Transação em Caixa" : "Cash Transaction";
      if (recordType === "CardTransaction") return isPt ? "Transação de Cartão" : "Card Transaction";
      if (recordType === "Budget") return isPt ? "Orçamento" : "Budget";
      return recordType;
    };
    const txTimePart = tx?.date.split("T")[1]?.slice(0, 5);
    const monthLabel = tx
      ? new Intl.DateTimeFormat(intlLocale, { month: "long", year: "numeric" }).format(
          new Date(tx.year, tx.month - 1, 1),
        )
      : "-";

    return (
      <div className="w-full space-y-4">
        {detail && tx ? (
          <ShowDashboardShell
            title={tx.description}
            badges={
              <>
                <span
                  className={`rounded-full px-3 py-1 text-xs font-black uppercase tracking-[0.16em] ${
                    tx.paid
                      ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                      : isPartiallyPaid
                        ? "bg-amber-100 text-amber-900 dark:bg-amber-950/60 dark:text-amber-200"
                        : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                  }`}
                >
                  {tx.paid
                    ? t.paidBadge
                    : isPartiallyPaid
                      ? isPt
                        ? "Parcialmente pago"
                        : "Partially paid"
                      : t.unpaidBadge}
                </span>
                {cardInfo && (
                  <>
                    <SafeLink
                      to={`/cards/${cardInfo.id}`}
                      className="rounded-full border border-border bg-background px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-foreground hover:bg-muted"
                    >
                      {cardInfo.name}
                    </SafeLink>
                    <span className="rounded-full bg-sky-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-sky-900 dark:bg-sky-950/60 dark:text-sky-200">
                      {cardInfo.card_kind}
                    </span>
                  </>
                )}
                {lineItems.length > 0 && (
                  <span className="rounded-full border border-amber-300 bg-amber-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
                    {isPt ? "Composta" : "Composite"}
                  </span>
                )}
                {entityTxs.length > 0 && (
                  <span className="rounded-full border border-amber-300 bg-amber-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
                    {isPt ? "Reembolso / Câmbio" : "Exchanges"}
                  </span>
                )}
              </>
            }
            actions={
              <>
                <SafeLink
                  to={backHref}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=CardTransaction&item_id=${tx.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                <SafeLink
                  to={`/card-transactions?user_card_id=${tx.user_card_id}&all_months=1`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ListFilter className="h-3.5 w-3.5" />
                  {isPt ? "Ver na lista" : "View in list"}
                </SafeLink>
                <SafeLink
                  to={`/card-transactions/${tx.id}/edit?user_card_id=${tx.user_card_id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                <SafeLink
                  to={`/card-transactions/new?duplicate_from=${tx.id}&user_card_id=${tx.user_card_id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-amber-500 bg-amber-100 px-3 text-sm font-medium text-amber-900 hover:bg-amber-500 hover:text-white dark:bg-amber-950/60 dark:text-amber-200"
                >
                  <Copy className="h-3.5 w-3.5" />
                  {isPt ? "Duplicar" : "Duplicate"}
                </SafeLink>
                <Button
                  type="button"
                  variant="destructive"
                  size="sm"
                  onClick={() => setShowDeleteOpen(true)}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {t.deleteItem}
                </Button>
              </>
            }
          >
            {tx.comment && (
              <p className="max-w-3xl text-sm leading-6 text-muted-foreground">{tx.comment}</p>
            )}

            <ShowSectionCard title={isPt ? "Resumo" : "Summary"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <ShowStatCard
                  label={t.amountLabel}
                  value={formatCents(tx.price, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={t.dateLabel}
                  value={
                    txTimePart
                      ? `${formatShorterDate(tx.date, locale)} · ${txTimePart}`
                      : formatShorterDate(tx.date, locale)
                  }
                />
                <ShowStatCard
                  label={isPt ? "Mês" : "Month"}
                  value={monthLabel.charAt(0).toUpperCase() + monthLabel.slice(1)}
                />
                <ShowStatCard
                  label={isPt ? "Cartão" : "Card"}
                  value={
                    <SafeLink
                      to={`/cards/${tx.user_card_id}`}
                      className="text-sky-700 hover:underline dark:text-sky-400"
                    >
                      {cardInfo?.name ?? `#${tx.user_card_id}`}
                    </SafeLink>
                  }
                />
              </div>

              <div className="mt-4 grid gap-3 border-t border-border pt-4 xl:grid-cols-2">
                <div className="rounded-2xl border border-border bg-card px-4 py-3">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {t.subCategories}
                  </p>
                  {detail.categories.length === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma categoria." : "No categories."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {detail.categories.map((cat) => (
                        <SafeLink
                          key={cat.id}
                          to={`/categories/${cat.id}`}
                          className="inline-flex min-h-9 items-center rounded-md border border-black/15 px-2.5 py-1 text-xs font-semibold hover:opacity-85"
                          style={{
                            backgroundColor: cat.colour,
                            color: cat.resolved_text_colour,
                          }}
                        >
                          {translateCategoryName(cat.category_name, cat.built_in, locale)}
                        </SafeLink>
                      ))}
                    </div>
                  )}
                </div>

                <div className="rounded-2xl border border-border bg-card px-4 py-3">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {t.subEntities}
                  </p>
                  {detail.entities.length === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma entidade." : "No entities."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {detail.entities.map((ent) => (
                        <SafeLink
                          key={ent.id}
                          to={`/entities/${ent.id}`}
                          className="inline-flex min-h-9 items-center gap-2 rounded-lg border border-border bg-background px-2.5 py-1 text-xs font-semibold hover:bg-muted"
                        >
                          <EntityAvatar
                            name={ent.entity_name}
                            avatarName={ent.avatar_name}
                            avatarAttachmentId={ent.avatar_attachment_id}
                            sizeClass="h-5 w-5"
                            iconClass="h-3 w-3"
                            alt=""
                          />
                          <span>{ent.entity_name}</span>
                        </SafeLink>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </ShowSectionCard>

            {lineItems.length > 0 && (
              <TransactionLineItemsSection
                lineItems={lineItems}
                intlLocale={intlLocale}
                isPt={isPt}
              />
            )}

            <ShowSectionCard
              title={
                isCreditCard
                  ? isPt
                    ? "Parcelas e Faturas"
                    : "Installments & Invoices"
                  : isPt
                    ? "Parcela da Compra"
                    : "Purchase Installment"
              }
            >
              <div className={isCreditCard ? "grid gap-4 xl:grid-cols-2 xl:items-start" : ""}>
                <div className="space-y-2">
                  {isCreditCard && (
                    <p className="text-[11px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                      {isPt ? "Parcelas do Cartão" : "Card Installments"}
                    </p>
                  )}
                  <div className="overflow-x-auto rounded-2xl border border-border bg-card">
                    <table className="w-full border-collapse text-sm">
                      <thead>
                        <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                          <th className="w-20 px-3 py-2.5 text-center">#</th>
                          <th className="px-3 py-2.5 text-left">
                            {isPt ? "Mês Ref." : "Ref. Month"}
                          </th>
                          <th className="px-3 py-2.5 text-left">{t.dateLabel}</th>
                          <th className="px-3 py-2.5 text-center">Status</th>
                          <th className="px-3 py-2.5 text-right">{t.amountLabel}</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-border/70">
                        {detail.installments.map((inst) => (
                          <tr key={inst.id} className="hover:bg-muted/30">
                            <td className="px-3 py-2.5 text-center font-mono text-xs font-semibold">
                              {String(inst.number).padStart(2, "0")}/
                              {String(tx.card_installments_count).padStart(2, "0")}
                            </td>
                            <td className="px-3 py-2.5 font-mono text-xs font-semibold">
                              {String(inst.month).padStart(2, "0")}/{inst.year}
                            </td>
                            <td className="px-3 py-2.5 text-xs">
                              {formatShorterDate(inst.date, locale)}
                            </td>
                            <td className="px-3 py-2.5 text-center">
                              <span
                                className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                                  inst.paid
                                    ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                                    : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                                }`}
                              >
                                {inst.paid ? t.paidBadge : t.unpaidBadge}
                              </span>
                            </td>
                            <td className="px-3 py-2.5 text-right font-mono font-bold">
                              {formatCents(inst.price, intlLocale)}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>

                {isCreditCard && (
                  <div className="space-y-2">
                    <p className="text-[11px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                      {isPt ? "Faturas" : "Invoices"}
                    </p>
                    {detail.invoice_cash_transactions.length === 0 ? (
                      <div className="rounded-2xl border border-border bg-card px-4 py-6 text-center text-sm text-muted-foreground">
                        {isPt ? "Nenhuma fatura." : "No invoices."}
                      </div>
                    ) : (
                      <div className="overflow-x-auto rounded-2xl border border-border bg-card">
                        <table className="w-full border-collapse text-sm">
                          <thead>
                            <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                              <th className="w-20 px-3 py-2.5 text-center">#</th>
                              <th className="px-3 py-2.5 text-left">
                                {isPt ? "Mês Ref." : "Ref. Month"}
                              </th>
                              <th className="px-3 py-2.5 text-left">{t.dateLabel}</th>
                              <th className="px-3 py-2.5 text-center">Status</th>
                              <th className="px-3 py-2.5 text-right">{t.amountLabel}</th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-border/70">
                            {detail.invoice_cash_transactions.map((inv) => (
                              <tr key={inv.id} className="hover:bg-muted/30">
                                <td className="px-3 py-2.5 text-center font-mono text-xs font-semibold">
                                  <SafeLink
                                    to={`/cash/${inv.id}`}
                                    className="text-sky-700 hover:underline dark:text-sky-400"
                                  >
                                    #{inv.id}
                                  </SafeLink>
                                </td>
                                <td className="px-3 py-2.5 font-mono text-xs font-semibold">
                                  <SafeLink
                                    to={`/cash/${inv.id}`}
                                    className="hover:underline"
                                  >
                                    {String(inv.month).padStart(2, "0")}/{inv.year}
                                  </SafeLink>
                                </td>
                                <td className="px-3 py-2.5 text-xs">
                                  {formatShorterDate(inv.date, locale)}
                                </td>
                                <td className="px-3 py-2.5 text-center">
                                  <span
                                    className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                                      inv.paid
                                        ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                                        : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                                    }`}
                                  >
                                    {inv.paid ? t.paidBadge : t.unpaidBadge}
                                  </span>
                                </td>
                                <td className="px-3 py-2.5 text-right font-mono font-bold">
                                  {formatCents(inv.price, intlLocale)}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    )}
                  </div>
                )}
              </div>
            </ShowSectionCard>

            <ShowSectionCard title={isPt ? "Reembolsos / Câmbios" : "Exchanges"}>
              {entityTxs.length === 0 ? (
                <p className="py-4 text-center text-sm text-muted-foreground">
                  {isPt ? "Nenhum reembolso." : "No exchanges."}
                </p>
              ) : (
                <div className="space-y-3">
                  {entityTxs.map((et) => {
                    const matchedEnt =
                      detail.entities.find((e) => e.id === et.entity_id) ??
                      entities.find((e) => e.id === et.entity_id);
                    const entLabel = matchedEnt?.entity_name ?? `Entity #${et.entity_id}`;
                    const hasExchanges = et.exchanges.length > 0;
                    const allExchangesPaid = hasExchanges
                      ? et.exchanges.every((ex) => ex.cash_transaction_paid === true)
                      : et.status === "finished";
                    const anyExchangePaid =
                      hasExchanges && et.exchanges.some((ex) => ex.cash_transaction_paid === true);
                    const primaryBound = et.exchanges[0]?.bound_type;
                    return (
                      <div
                        key={et.id}
                        className="rounded-2xl border border-border bg-card p-3.5 text-xs"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex flex-wrap items-center gap-2">
                            <EntityAvatar
                              name={entLabel}
                              avatarName={matchedEnt?.avatar_name}
                              avatarAttachmentId={matchedEnt?.avatar_attachment_id}
                              sizeClass="h-6 w-6"
                              iconClass="h-3.5 w-3.5"
                              alt=""
                            />
                            <SafeLink
                              to={`/entities/${et.entity_id}`}
                              className="text-sm font-bold hover:underline"
                            >
                              {entLabel}
                            </SafeLink>
                            <Badge variant="outline">
                              {et.is_payer
                                ? isPt
                                  ? "Pagador"
                                  : "Payer"
                                : isPt
                                  ? "Não pagador"
                                  : "Non-Payer"}
                            </Badge>
                            {primaryBound && (
                              <Badge variant="outline">
                                {primaryBound === "card_bound"
                                  ? isPt
                                    ? "Vinculado ao cartão"
                                    : "Card Bound"
                                  : isPt
                                    ? "Avulso"
                                    : "Standalone"}
                              </Badge>
                            )}
                            <span
                              className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                                allExchangesPaid
                                  ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                                  : anyExchangePaid
                                    ? "bg-amber-100 text-amber-900 dark:bg-amber-950/60 dark:text-amber-200"
                                    : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                              }`}
                            >
                              {allExchangesPaid
                                ? t.paidBadge
                                : anyExchangePaid
                                  ? isPt
                                    ? "Parcialmente pago"
                                    : "Partially paid"
                                  : isPt
                                    ? "Pendente"
                                    : "Pending"}
                            </span>
                          </div>
                          <div className="flex items-center gap-3 font-mono">
                            <span className="text-muted-foreground">
                              {et.loan_return_percentage}%
                            </span>
                            <span className="font-bold">
                              {formatCents(et.price_to_be_returned, intlLocale)}
                            </span>
                          </div>
                        </div>

                        {et.exchanges.length > 0 && (
                          <div className="mt-3 overflow-x-auto rounded-2xl border border-border bg-card">
                            <table className="w-full border-collapse text-sm">
                              <thead>
                                <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                                  <th className="w-20 px-3 py-2 text-center">#</th>
                                  <th className="px-3 py-2 text-left">
                                    {isPt ? "Mês/Ano" : "Month/Year"}
                                  </th>
                                  <th className="px-3 py-2 text-left">{t.dateLabel}</th>
                                  <th className="px-3 py-2 text-center">Status</th>
                                  <th className="px-3 py-2 text-right">{t.amountLabel}</th>
                                </tr>
                              </thead>
                              <tbody className="divide-y divide-border/70">
                                {et.exchanges.map((ex) => {
                                  const exPaid = ex.cash_transaction_paid === true;
                                  const numLabel = `${String(ex.number).padStart(2, "0")}/${String(et.exchanges_count || et.exchanges.length).padStart(2, "0")}`;
                                  return (
                                    <tr key={ex.id} className="hover:bg-muted/30">
                                      <td className="px-3 py-2 text-center font-mono text-xs font-semibold">
                                        {ex.cash_transaction_id ? (
                                          <SafeLink
                                            to={`/cash/${ex.cash_transaction_id}`}
                                            className="text-sky-700 hover:underline dark:text-sky-400"
                                          >
                                            {numLabel}
                                          </SafeLink>
                                        ) : (
                                          numLabel
                                        )}
                                      </td>
                                      <td className="px-3 py-2 font-mono text-xs font-semibold">
                                        {ex.cash_transaction_id ? (
                                          <SafeLink
                                            to={`/cash/${ex.cash_transaction_id}`}
                                            className="hover:underline"
                                          >
                                            {String(ex.month).padStart(2, "0")}/{ex.year}
                                          </SafeLink>
                                        ) : (
                                          `${String(ex.month).padStart(2, "0")}/${ex.year}`
                                        )}
                                      </td>
                                      <td className="px-3 py-2 text-xs">
                                        {formatShorterDate(ex.date, locale)}
                                      </td>
                                      <td className="px-3 py-2 text-center">
                                        <span
                                          className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                                            exPaid
                                              ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                                              : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                                          }`}
                                        >
                                          {exPaid
                                            ? t.paidBadge
                                            : isPt
                                              ? "Pendente"
                                              : "Pending"}
                                        </span>
                                      </td>
                                      <td className="px-3 py-2 text-right font-mono font-bold">
                                        {formatCents(ex.price, intlLocale)}
                                      </td>
                                    </tr>
                                  );
                                })}
                              </tbody>
                            </table>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </ShowSectionCard>

            <TransactionAttachmentsSection
              attachments={attachments}
              isPt={isPt}
              emptyLabel={isPt ? "Nenhum anexo." : "No attachments."}
              onError={handleApiError}
            />

            <ShowSectionCard title="Links">
              {!hasAnyLinks || !links ? (
                <p className="py-4 text-center text-sm text-muted-foreground">
                  {isPt ? "Sem vínculos." : "No links."}
                </p>
              ) : (
                <div className="space-y-3">
                  {(links.subscription || links.advance_cash_transaction || links.reference) && (
                    <div className="flex flex-col gap-2">
                      {links.subscription && (
                        <SafeLink
                          to={`/subscriptions/${links.subscription.id}`}
                          className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                        >
                          <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                            {isPt ? "Assinatura" : "Subscription"}
                          </div>
                          <div className="mt-0.5 font-bold text-foreground">
                            {links.subscription.description}
                          </div>
                        </SafeLink>
                      )}
                      {links.advance_cash_transaction && (
                        <SafeLink
                          to={`/cash/${links.advance_cash_transaction.id}`}
                          className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                        >
                          <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                            {isPt ? "Adiantamento em Caixa" : "Advance Cash Transaction"}
                          </div>
                          <div className="mt-0.5 font-bold text-foreground">
                            {links.advance_cash_transaction.description}
                          </div>
                        </SafeLink>
                      )}
                      {links.reference && (
                        <SafeLink
                          to={linkHrefForTyped(links.reference.record_type, links.reference.id)}
                          className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                        >
                          <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                            {isPt ? "Referência" : "Reference"}
                          </div>
                          <div className="mt-0.5 font-bold text-foreground">
                            {links.reference.description}
                          </div>
                        </SafeLink>
                      )}
                    </div>
                  )}

                  {links.descendants.length > 0 && (
                    <div className="space-y-2">
                      <p className="rounded-xl border border-border bg-card px-3.5 py-2 text-xs font-semibold text-muted-foreground">
                        {isPt
                          ? `Dependentes de Referência (${links.descendants.length})`
                          : `Reference Descendants (${links.descendants.length})`}
                      </p>
                      <div className="flex flex-col gap-2">
                        {links.descendants.map((desc) => (
                          <SafeLink
                            key={`${desc.record_type}-${desc.id}`}
                            to={linkHrefForTyped(desc.record_type, desc.id)}
                            className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                          >
                            <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                              {linkLabelForTyped(desc.record_type)}
                            </div>
                            <div className="mt-0.5 font-bold text-foreground">
                              {desc.description}
                            </div>
                          </SafeLink>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}
            </ShowSectionCard>
          </ShowDashboardShell>
        ) : (
          <div className="rounded-2xl border border-border bg-card p-6 text-sm text-muted-foreground">
            Loading...
          </div>
        )}
        <ConfirmDeleteDialog
          open={showDeleteOpen && Boolean(tx)}
          targetName={tx?.description ?? null}
          pending={deleteMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() =>
            tx &&
            deleteMutation.mutate({
              id: tx.id,
              confirmHistory: tx.paid,
            })
          }
        />
      </div>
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

  return (
    <div className="w-full min-w-0 space-y-6">
      {/* 1. Floating bookmark rendered into outer PageCard slot */}
      <FloatingTotalBookmark
        totalCents={totalFilteredCents}
        intlLocale={intlLocale}
        label={isPt ? "Total filtrado" : "Filtered total"}
      />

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
          <div className="hidden flex-wrap items-center justify-end gap-2 md:flex">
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

          {filterCardTxIds.length > 0 && (
            <button
              type="button"
              onClick={() => {
                setFilterCardTxIds([]);
                const params = new URLSearchParams(urlSearch ?? window.location.search);
                params.delete("card_transaction_ids");
                const qs = params.toString();
                navigate(qs ? `/card-transactions?${qs}` : "/card-transactions");
              }}
              className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-sky-500/40 bg-sky-500/10 px-2.5 py-0.5 text-xs font-medium text-sky-700 hover:bg-sky-500/20 dark:text-sky-300"
            >
              <span>
                {isPt
                  ? `Cadeia (${filterCardTxIds.length} transações)`
                  : `Chain (${filterCardTxIds.length} transactions)`}
              </span>
              <span aria-hidden="true">×</span>
            </button>
          )}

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
        onSelectAll={() =>
          setCheckedTxIds(
            Array.from(new Set(installmentRows.map((r) => r.card_transaction_id))),
          )
        }
        onClearSelection={() => setCheckedTxIds([])}
        onOpenAllocations={() => setAllocationsOpen(true)}
      />

      {/* 6. Grouped per-ref_month_year DataTables directly inside outer PageCard */}
      {groupedByPeriod.length === 0 ? (
        <div className="rounded-lg border border-border bg-card p-8 text-center text-sm text-muted-foreground">
          {t.noTransactions}
        </div>
      ) : (
        <div className="min-w-0 space-y-6">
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
                className="min-w-0 rounded-lg border border-border bg-card/40 p-2 sm:p-3"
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

                {isMobile ? (
                  <div className="space-y-5 pt-2.5">
                    {group.rows.map((row) => {
                      const checked = checkedTxIds.includes(row.card_transaction_id);
                      const inlineRowStyle = rowColourStyle(row.categories, rowColorMode);
                      const isColoured = Boolean(inlineRowStyle);
                      const prettyInstallments = `${String(row.number).padStart(2, "0")}/${String(row.card_installments_count).padStart(2, "0")}`;
                      return (
                        <div
                          key={row.installment_id}
                          data-tx-row
                          data-paid={String(row.paid)}
                          style={inlineRowStyle}
                          className={`relative w-full min-w-0 space-y-2.5 rounded-xl border border-border px-4 pt-5 pb-4 shadow-sm ${
                            isColoured ? "" : "bg-card"
                          }`}
                        >
                          <MobileCardPriceBookmark cents={row.price} intlLocale={intlLocale} />
                          <div className="flex min-w-0 items-center gap-1.5">
                            {row.line_items.length > 0 && (
                              <span className="shrink-0">
                                <CompositeBadgeCell
                                  lineItems={row.line_items}
                                  installmentsCount={row.card_installments_count}
                                />
                              </span>
                            )}
                            <SafeLink
                              to={
                                isBx
                                  ? `/card-transactions/${row.card_transaction_id}/edit?user_card_id=${filterCardId}`
                                  : `/card-transactions/${row.card_transaction_id}/edit`
                              }
                              title={row.comment ?? row.description}
                              className="block min-w-0 flex-1 truncate text-[15px] leading-snug font-semibold underline underline-offset-2"
                            >
                              {row.description}
                            </SafeLink>
                            {row.attachments_count > 0 && (
                              <SafeLink
                                to={
                                  isBx
                                    ? `/card-transactions/${row.card_transaction_id}?user_card_id=${filterCardId}#attachments`
                                    : `/card-transactions/${row.card_transaction_id}#attachments`
                                }
                                aria-label={
                                  isPt
                                    ? `Anexos (${row.attachments_count})`
                                    : `Attachments (${row.attachments_count})`
                                }
                                className="inline-flex shrink-0 items-center opacity-75"
                              >
                                <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
                              </SafeLink>
                            )}
                          </div>

                          <div className="flex flex-wrap items-center justify-between gap-2 text-xs opacity-85">
                            <div className="flex items-center gap-1.5">
                              <span>{formatShorterDate(row.installment_date, locale)}</span>
                              <span>{row.installment_time}</span>
                            </div>
                            <div className="ml-auto flex items-center gap-1.5">
                              <span
                                className={`inline-flex h-5 items-center rounded-sm border px-1.5 font-mono text-[11px] font-semibold leading-none ${
                                  isColoured
                                    ? "border-black/30 bg-white text-black"
                                    : "border-border bg-background text-foreground"
                                } ${row.card_installments_count === 1 ? "opacity-50" : ""}`}
                              >
                                {prettyInstallments}
                              </span>
                              {!isBx && (
                                <SafeLink
                                  to={`/card-transactions?user_card_id=${row.user_card_id}`}
                                  className="inline-flex h-5 shrink-0 items-center rounded border border-sky-700/40 bg-sky-700 px-1.5 text-[11px] font-semibold leading-none text-white"
                                >
                                  {row.user_card_name}
                                </SafeLink>
                              )}
                            </div>
                          </div>

                          {row.categories.length > 0 && (
                            <div className="flex max-w-full min-w-0 items-center justify-start">
                              <CategoryPopoverCell categories={row.categories} align="start" />
                            </div>
                          )}

                          {row.entities.length > 0 && (
                            <div className="flex max-w-full min-w-0 items-center justify-start">
                              <EntityPopoverCell
                                entities={row.entities}
                                userCardId={isBx ? Number(filterCardId) : undefined}
                                align="start"
                              />
                            </div>
                          )}

                          <div className="flex items-center justify-between gap-2 border-t border-current/10 pt-2.5">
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
                              className="h-7 w-7 shrink-0 cursor-pointer rounded-md border border-border bg-background/90 accent-primary"
                            />
                            <div className="ml-auto shrink-0">
                              <CardInstallmentRowActions
                                txId={row.card_transaction_id}
                                description={row.description}
                                userCardId={isBx ? filterCardId : undefined}
                                onDelete={() => setDeleteTarget(row)}
                              />
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                ) : (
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
                                    to={
                                      isBx
                                        ? `/card-transactions/${row.card_transaction_id}/edit?user_card_id=${filterCardId}`
                                        : `/card-transactions/${row.card_transaction_id}/edit`
                                    }
                                    title={row.comment ?? undefined}
                                    className="truncate font-medium underline underline-offset-3 hover:opacity-80"
                                  >
                                    {row.description}
                                  </SafeLink>
                                  {row.attachments_count > 0 && (
                                    <SafeLink
                                      to={
                                        isBx
                                          ? `/card-transactions/${row.card_transaction_id}?user_card_id=${filterCardId}#attachments`
                                          : `/card-transactions/${row.card_transaction_id}#attachments`
                                      }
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
                )}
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
        subscriptions={subscriptions}
        onAttachSubscription={(id) => bulkSubscribeMutation.mutateAsync(id)}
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
