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
  Scale,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AllocationMutationModal } from "@/components/AllocationMutationModal";
import { BudgetPerformanceCard, BudgetTableRowPair } from "@/components/BudgetPerformanceCard";
import { BulkActionBar } from "@/components/BulkActionBar";
import {
  buildAvailableYears,
  buildCategoryOptions,
  buildCountsByMonthForYear,
  CashAdvancedFilterModal,
  CashInstallmentRowActions,
  CashInstallmentRowActionsMenu,
  CategoryPopoverCell,
  CompositeBadgeCell,
  EntityPopoverCell,
  FiscalImportPeriodMenu,
  FloatingTotalBookmark,
  MobileCardBalanceRow,
  MobileCardPriceBookmark,
  resolveRowColorMode,
  rowColourStyle,
  useShiftKeyHeld,
  type CashAdvancedFilterState,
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
import { ModalDialog } from "@/components/ModalDialog";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { PiggyBankReconcileModal } from "@/components/PiggyBankReconcileModal";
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
  buildInstallmentDrafts,
  TransactionInstallmentsSection,
} from "@/components/transaction-form/TransactionInstallmentsSection";
import {
  TransactionQuickJump,
  type QuickJumpField,
} from "@/components/transaction-form/TransactionQuickJump";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  attachSubscriptionTransactionsApi,
  createCashTransactionApi,
  deleteAttachmentApi,
  deleteBudgetApi,
  deleteCashTransactionApi,
  deleteFiscalDraftApi,
  fetchCashTransaction,
  getFiscalDraft,
  linkFiscalDocumentApi,
  listAttachments,
  listBudgets,
  listCashInstallmentIndex,
  listCategories,
  listEntities,
  listEntityTransactions,
  listLineItems,
  listSubscriptions,
  listUserBankAccounts,
  payMultipleCashInstallmentsApi,
  replaceLineItemsApi,
  toggleCashInstallmentPaidApi,
  transferMultipleCashInstallmentsApi,
  updateCashTransactionApi,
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
import type { BudgetDto } from "@/types/generated/BudgetDto";
import type { CashInstallmentIndexItemDto } from "@/types/generated/CashInstallmentIndexItemDto";

function currentDateTimeLocal(): string {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${todayIsoDate()}T${hh}:${mm}`;
}

function isLocalDateTimePastOrNow(raw: string): boolean {
  const nowStr = currentDateTimeLocal();
  const candidate = raw.includes("T") ? raw.slice(0, 16) : `${raw.slice(0, 10)}T00:00`;
  return candidate <= nowStr;
}

type CashSortField = "installment_date" | "transaction_date" | "description" | "price";
type SortDirection = "asc" | "desc";

const DEFAULT_ADV_FILTERS: CashAdvancedFilterState = {
  paidFilter: "all",
  fromCtPrice: "",
  toCtPrice: "",
  fromPrice: "",
  toPrice: "",
  fromInstallmentsCount: "",
  toInstallmentsCount: "",
  fromDate: "",
  toDate: "",
  exchangeBoundType: "all",
};

function readCashUrlParams(urlSearch?: string) {
  if (typeof window === "undefined" && urlSearch === undefined) {
    return {
      accountId: "",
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
  const accountId = qs.get("user_bank_account_id") ?? "";
  return {
    accountId,
    categoryIds: catRaw ? [catRaw] : [],
    entityIds: entRaw ? [entRaw] : [],
    duplicateFrom: dupRaw && Number.isFinite(Number(dupRaw)) ? Number(dupRaw) : undefined,
    allMonths:
      qs.get("all_months") === "1" || Boolean(accountId) || Boolean(catRaw) || Boolean(entRaw),
  };
}

function normalizeSortField(raw?: string | null): CashSortField {
  if (raw === "cash_transaction_date" || raw === "transaction_date") {
    return "transaction_date";
  }
  if (raw === "description" || raw === "price") {
    return raw;
  }
  return "installment_date";
}

function isFailedZeroedReturn(row: CashInstallmentIndexItemDto): boolean {
  return row.price === 0 && row.cash_transaction_type === "failed_return";
}

function cashRowDescriptionHref(row: CashInstallmentIndexItemDto): string {
  if (row.cash_transaction_type === "investment" || row.investment_type_id !== null) {
    return "/piggy-banks";
  }
  const isCardAdvance =
    row.cash_transaction_type === "CardTransaction" ||
    row.cash_transaction_type === "card_advance" ||
    row.categories.some((c) => c.category_name.toUpperCase() === "CARD ADVANCE");
  if (isCardAdvance && row.user_card_id !== null) {
    return `/card-transactions?user_card_id=${row.user_card_id}`;
  }
  return `/cash/${row.cash_transaction_id}/edit`;
}

function truncateAccountWords(name: string, maxWords = 5): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length <= maxWords) {
    return words.join(" ");
  }
  return `${words.slice(0, maxWords).join(" ")}...`;
}

function CashBankAccountBadge({
  accountId,
  accountName,
  isColoured,
  isPt,
}: {
  accountId: number | null;
  accountName: string | null;
  isColoured: boolean;
  isPt: boolean;
}) {
  const sharedWidth =
    "inline-block h-5 w-12 sm:w-16 shrink-0 truncate rounded border px-1.5 text-center text-[11px] font-semibold leading-[18px]";

  if (accountId !== null && accountName) {
    const trimmed = accountName.trim();
    const displayLabel = truncateAccountWords(trimmed, 5);
    return (
      <SafeLink
        to={`/cash?user_bank_account_id=${accountId}`}
        title={trimmed}
        className={`${sharedWidth} border-emerald-700/40 bg-emerald-700 text-white hover:bg-emerald-800`}
      >
        {displayLabel}
      </SafeLink>
    );
  }

  const emptyLabel = isPt ? "Sem conta" : "No account";
  return (
    <span
      title={emptyLabel}
      aria-label={emptyLabel}
      className={`${sharedWidth} ${
        isColoured
          ? "border-black/25 bg-white/75 text-black/70"
          : "border-border bg-muted/60 text-muted-foreground"
      }`}
    >
      -
    </span>
  );
}

export function CashTransactionsPage({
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
  const prefSortOrder = normalizeSortField(me?.preference?.default_cash_transaction_date_order);

  const initialParams = readCashUrlParams(urlSearch);
  const [filterAccountId, setFilterAccountId] = useState(initialParams.accountId);
  const [filterCategoryIds, setFilterCategoryIds] = useState<string[]>(initialParams.categoryIds);
  const [filterEntityIds, setFilterEntityIds] = useState<string[]>(initialParams.entityIds);
  const [search, setSearch] = useState("");
  const [advFilters, setAdvFilters] = useState<CashAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advDraft, setAdvDraft] = useState<CashAdvancedFilterState>(DEFAULT_ADV_FILTERS);
  const [advModalOpen, setAdvModalOpen] = useState(false);

  const [sortField, setSortField] = useState<CashSortField>(prefSortOrder);
  const [userOverrodeSort, setUserOverrodeSort] = useState(false);
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [periodMode, setPeriodMode] = useState<"default" | "custom" | "all">(
    initialParams.allMonths ? "all" : "default",
  );
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[]>([]);
  const [showMonthGrid, setShowMonthGrid] = useState(true);

  const [checkedInstallmentIds, setCheckedInstallmentIds] = useState<number[]>([]);
  const lastAnchorInstallmentIdRef = useRef<number | null>(null);
  const shiftPressedRef = useShiftKeyHeld();
  const [deleteTarget, setDeleteTarget] = useState<CashInstallmentIndexItemDto | null>(null);
  const [showDeleteOpen, setShowDeleteOpen] = useState(false);
  const [unpaidConfirmInst, setUnpaidConfirmInst] = useState<{
    txId: number;
    instId: number;
    number: number;
    total: number;
  } | null>(null);
  const [reconcileModalOpen, setReconcileModalOpen] = useState(false);
  const [deleteBudgetTarget, setDeleteBudgetTarget] = useState<BudgetDto | null>(null);
  const [allocationsOpen, setAllocationsOpen] = useState(false);
  const [payModalOpen, setPayModalOpen] = useState(false);
  const [payFromSingleRow, setPayFromSingleRow] = useState(false);
  const [payDate, setPayDate] = useState(() => todayIsoDate());
  const [payAmountCents, setPayAmountCents] = useState(0);
  const [transferModalOpen, setTransferModalOpen] = useState(false);
  const [transferReferenceDate, setTransferReferenceDate] = useState(() => {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
  });
  const [transferDate, setTransferDate] = useState(() => todayIsoDate());

  // Form state (#new / #edit / #duplicate)
  const formRef = useRef<HTMLFormElement | null>(null);
  const defaultCashAccountId =
    view === "new" &&
    initialParams.duplicateFrom === undefined &&
    !initialParams.accountId &&
    me?.preference?.default_cash_transaction_user_bank_account_id
      ? String(me.preference.default_cash_transaction_user_bank_account_id)
      : "";
  const [formAccountId, setFormAccountId] = useState(
    initialParams.accountId || defaultCashAccountId,
  );
  const appliedDefaultAccountRef = useRef(Boolean(defaultCashAccountId));
  useEffect(() => {
    if (view !== "new") {
      appliedDefaultAccountRef.current = false;
      return;
    }
    if (
      initialParams.duplicateFrom !== undefined ||
      initialParams.accountId ||
      appliedDefaultAccountRef.current
    ) {
      return;
    }
    const prefId = me?.preference?.default_cash_transaction_user_bank_account_id;
    if (!prefId) return;
    if (!formAccountId) {
      setFormAccountId(String(prefId));
    }
    appliedDefaultAccountRef.current = true;
  }, [
    view,
    initialParams.duplicateFrom,
    initialParams.accountId,
    me?.preference?.default_cash_transaction_user_bank_account_id,
    formAccountId,
  ]);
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
  const [draftInstallmentPaidOverrides, setDraftInstallmentPaidOverrides] = useState<
    Record<string, boolean>
  >({});
  const [pendingFiles, setPendingFiles] = useState<File[]>([]);
  const [continueChain, setContinueChain] = useState(false);
  const [chainRecordIds, setChainRecordIds] = useState<number[]>([]);
  const [friendNotificationIntent, setFriendNotificationIntent] = useState<"loan" | "reimbursement">("loan");
  const [editDeleteOpen, setEditDeleteOpen] = useState(false);
  const [deletingAttachmentId, setDeletingAttachmentId] = useState<number | null>(null);
  const [appliedFiscalDraftId, setAppliedFiscalDraftId] = useState<number | null>(null);
  const [activeFiscalDraft, setActiveFiscalDraft] = useState<FiscalDraftPrefill | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const hydratedDetailKeyRef = useRef<string | null>(null);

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
    const next = readCashUrlParams(searchUrlKey);
    setFilterAccountId((prev) => {
      if (prev !== next.accountId) {
        setCheckedInstallmentIds([]);
      }
      return next.accountId;
    });
    if (view === "index") {
      setFilterCategoryIds(next.categoryIds);
      setFilterEntityIds(next.entityIds);
      setPeriodMode(next.allMonths ? "all" : "default");
      setSelectedMonthYears([]);
    } else if (view === "new") {
      if (next.categoryIds.length > 0) setFormCategoryIds(next.categoryIds);
      if (next.entityIds.length > 0) setFormEntityIds(next.entityIds);
    }
    if (next.accountId) {
      setFormAccountId(next.accountId);
    }
  }, [searchUrlKey, view]);

  const accountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
  });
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
    queryKey: ["cash_transaction", detailTargetId],
    queryFn: () => fetchCashTransaction(detailTargetId!),
    enabled: detailTargetId !== undefined,
  });
  const showLineItemsQuery = useQuery({
    queryKey: ["line_items", "CashTransaction", detailTargetId],
    queryFn: () => listLineItems("CashTransaction", detailTargetId!),
    enabled:
      (view === "show" || view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) &&
      detailTargetId !== undefined,
  });
  const showAttachmentsQuery = useQuery({
    queryKey: ["attachments", "CashTransaction", transactionId],
    queryFn: () => listAttachments("CashTransaction", transactionId!),
    enabled: (view === "show" || view === "edit") && transactionId !== undefined,
  });
  const showExchangesQuery = useQuery({
    queryKey: ["entity_transactions", "CashTransaction", detailTargetId],
    queryFn: () => listEntityTransactions("CashTransaction", detailTargetId!),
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
      "CashTransaction",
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
      setInstallmentPriceOverrides({});
      setInstallmentDateOverrides({});
      setInstallmentPeriodOverrides({});
      setDraftInstallmentPaidOverrides({});
      setPendingFiles([]);
      setFriendNotificationIntent("loan");
    }
  }, [view, initialParams.duplicateFrom]);

  useEffect(() => {
    if (!detailQuery.data) return;
    if (view === "edit" || (view === "new" && initialParams.duplicateFrom !== undefined)) {
      const hydrationKey = `${view}:${transactionId ?? initialParams.duplicateFrom ?? ""}`;
      if (hydratedDetailKeyRef.current === hydrationKey) return;
      hydratedDetailKeyRef.current = hydrationKey;
      const tx = detailQuery.data.transaction;
      setFormAccountId(tx.user_bank_account_id ? String(tx.user_bank_account_id) : "");
      setDescription(tx.description);
      setComment(view === "new" && initialParams.duplicateFrom !== undefined ? "" : (tx.comment ?? ""));
      setDate(tx.date);
      setPriceCents(tx.price);
      setInstallmentsCount(String(tx.cash_installments_count));
      setFormCategoryIds(detailQuery.data.categories.map((c) => String(c.id)));
      setFormEntityIds(detailQuery.data.entities.map((e) => String(e.id)));
      setFriendNotificationIntent(
        tx.friend_notification_intent === "reimbursement" ? "reimbursement" : "loan",
      );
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
            friend_notification_intent:
              detailQuery.data?.transaction.friend_notification_intent === "reimbursement"
                ? "reimbursement"
                : "loan",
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
      "cash_installments",
      filterAccountId,
      filterCategoryIds,
      filterEntityIds,
      search,
      advFilters,
      userOverrodeSort ? sortField : "server_default",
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
      return listCashInstallmentIndex({
        user_bank_account_id: filterAccountId ? Number(filterAccountId) : undefined,
        month_years: periodMode === "custom" ? selectedMonthYears : undefined,
        all_month_years: periodMode === "all" ? true : undefined,
        paid_state: advFilters.paidFilter === "all" ? undefined : advFilters.paidFilter,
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
        from_date: advFilters.fromDate || undefined,
        to_date: advFilters.toDate || undefined,
        exchange_bound_type:
          advFilters.exchangeBoundType === "all" ? undefined : advFilters.exchangeBoundType,
        sort: userOverrodeSort ? sortField : undefined,
        direction: sortDirection,
      });
    },
  });

  const indexData = indexQuery.data;
  const serverDefaultSort = normalizeSortField(
    indexData?.default_sort_order ?? prefSortOrder,
  );
  useEffect(() => {
    if (!userOverrodeSort && indexData?.default_sort_order) {
      setSortField(normalizeSortField(indexData.default_sort_order));
    }
  }, [indexData?.default_sort_order, userOverrodeSort]);

  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const categories = Array.isArray(categoriesQuery.data?.categories)
    ? categoriesQuery.data.categories
    : [];
  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
    : [];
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
    const effectiveInstallments = Math.max(1, Number(installmentsCount) || 1);
    setDraftExchanges((prev) =>
      syncDraftExchangesForDuplicate({
        prev,
        selectedEntityIds: selectedIds,
        parentPriceCents: priceCents,
        installmentsCount: effectiveInstallments,
        defaultDate: date,
        isCardTransaction: false,
        isNonCreditCard: true,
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
    hydratedExchangeVersion,
  ]);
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

  const installmentRows = Array.isArray(indexData?.rows) ? indexData.rows : [];

  const effectiveActiveMonthYears = useMemo(() => {
    if (periodMode === "custom") return selectedMonthYears;
    if (periodMode === "all") return [];
    return indexData?.active_month_years ?? [];
  }, [periodMode, selectedMonthYears, indexData?.active_month_years]);

  const budgetsForCashQuery = useQuery({
    queryKey: [
      "budgets",
      "cash_index",
      search,
      filterCategoryIds,
      filterEntityIds,
      periodMode,
      effectiveActiveMonthYears,
    ],
    enabled:
      view === "index" &&
      !filterAccountId &&
      advFilters.paidFilter !== "paid" &&
      (periodMode === "all" || effectiveActiveMonthYears.length > 0),
    queryFn: () =>
      listBudgets({
        all_month_years: periodMode === "all",
        month_years: periodMode === "all" ? undefined : effectiveActiveMonthYears,
        search: search.trim() || undefined,
        category_ids: filterCategoryIds.map(Number).filter((n) => Number.isFinite(n)),
        entity_ids: filterEntityIds.map(Number).filter((n) => Number.isFinite(n)),
      }),
  });

  const activeCashBudgets = useMemo(
    () =>
      (Array.isArray(budgetsForCashQuery.data?.budgets)
        ? budgetsForCashQuery.data.budgets
        : []
      ).filter((b) => b.active),
    [budgetsForCashQuery.data?.budgets],
  );

  const totalFilteredCents =
    (indexData?.total_filtered_cents ?? 0) +
    activeCashBudgets.reduce((acc, b) => acc + b.remaining_value, 0);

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

  const groupedByPeriod = useMemo(() => {
    const groups: Array<{
      monthYear: number;
      year: number;
      month: number;
      rows: CashInstallmentIndexItemDto[];
      budgets: BudgetDto[];
      totalCents: number;
    }> = [];
    const idxByPeriod = new Map<number, number>();

    const ensureGroup = (year: number, month: number) => {
      const my = year * 100 + month;
      let groupIdx = idxByPeriod.get(my);
      if (groupIdx === undefined) {
        groupIdx = groups.length;
        idxByPeriod.set(my, groupIdx);
        groups.push({
          monthYear: my,
          year,
          month,
          rows: [],
          budgets: [],
          totalCents: 0,
        });
      }
      return groups[groupIdx];
    };

    for (const row of installmentRows) {
      const g = ensureGroup(row.year, row.month);
      g.rows.push(row);
      g.totalCents += row.price;
    }

    for (const b of activeCashBudgets) {
      const g = ensureGroup(b.year, b.month);
      g.budgets.push(b);
      g.totalCents += b.remaining_value;
    }

    if (sortDirection === "desc" && sortField === "installment_date") {
      groups.sort((a, b) => b.monthYear - a.monthYear);
    } else if (sortField === "installment_date") {
      groups.sort((a, b) => a.monthYear - b.monthYear);
    }
    return groups;
  }, [installmentRows, activeCashBudgets, sortDirection, sortField]);

  const returnToIndexUrl = filterAccountId
    ? `/cash?user_bank_account_id=${filterAccountId}`
    : "/cash";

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

  const invalidateCashQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["cash_installments"] });
    await queryClient.invalidateQueries({ queryKey: ["cash_transactions"] });
    await queryClient.invalidateQueries({ queryKey: ["budgets"] });
    await queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] });
    await queryClient.invalidateQueries({ queryKey: ["categories"] });
    await queryClient.invalidateQueries({ queryKey: ["entities"] });
  };

  const deleteBudgetMutation = useMutation({
    mutationFn: (id: number) => deleteBudgetApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteBudgetTarget(null);
      notifySuccess(isPt ? "Orçamento excluído." : "Budget deleted.");
      await invalidateCashQueries();
    },
    onError: handleApiError,
  });

  const saveMutation = useMutation({
    mutationFn: async (opts?: { finishChain?: boolean }) => {
      const parsedCategories = splitMode
        ? []
        : formCategoryIds.map(Number).filter((n) => Number.isFinite(n));
      const parsedEntities = splitMode
        ? []
        : formEntityIds.map(Number).filter((n) => Number.isFinite(n));

      const normalizedDate = date;
      const isDuplicateMode =
        !(view === "edit" && transactionId !== undefined) &&
        initialParams.duplicateFrom !== undefined;
      const persistedForSubmit =
        view === "edit" ? detailQuery.data?.installments : undefined;
      const isEditSubmit = view === "edit" && transactionId !== undefined;
      const draftItemsForSubmit = buildInstallmentDrafts({
        persistedInstallments: persistedForSubmit,
        priceCents,
        installmentsCount: Number(installmentsCount) || 1,
        date: normalizedDate,
        isNonCredit: false,
      }).map((inst) => ({
        ...inst,
        priceCents: installmentPriceOverrides[inst.key] ?? inst.priceCents,
        date: installmentDateOverrides[inst.key] ?? inst.date,
        month: installmentPeriodOverrides[inst.key]?.month ?? inst.month,
        year: installmentPeriodOverrides[inst.key]?.year ?? inst.year,
        paid: isEditSubmit
          ? inst.paid
          : (draftInstallmentPaidOverrides[inst.key] ?? false),
      }));
      const installmentPayload = draftItemsForSubmit.map((inst) => ({
        ...(/^\d+$/.test(inst.key) ? { id: Number(inst.key) } : {}),
        number: inst.number,
        date: inst.date,
        month: inst.month,
        year: inst.year,
        price: inst.priceCents,
        ...(isEditSubmit ? {} : { paid: inst.paid }),
      }));

      const hasSelectedFriendEntity = formEntityIds.some((eid) => {
        const ent = entities.find((e) => String(e.id) === eid);
        return Boolean(ent && ent.friendship_id !== null);
      });
      const hasExchangeCategorySelected = formCategoryIds.some((cid) => {
        const cat = categories.find((c) => String(c.id) === cid);
        return Boolean(cat && cat.built_in && cat.category_name.toUpperCase() === "EXCHANGE");
      });
      const hasDraftedExchange = Object.values(draftExchanges).some(
        (ex) => ex.exchanges.length > 0 || ex.price_to_be_returned !== 0,
      );
      const editCategoryNamesForSubmit = new Set(
        (detailQuery.data?.categories ?? []).map((c) => c.category_name.toUpperCase()),
      );
      const editTxTypeForSubmit = detailQuery.data?.transaction.cash_transaction_type;
      const isSpecialEditSubmit =
        isEditSubmit &&
        (editCategoryNamesForSubmit.has("CARD PAYMENT") ||
          editCategoryNamesForSubmit.has("CARD ADVANCE") ||
          editCategoryNamesForSubmit.has("EXCHANGE RETURN") ||
          editTxTypeForSubmit === "CardInstallment" ||
          editTxTypeForSubmit === "card_payment" ||
          editTxTypeForSubmit === "CardTransaction" ||
          editTxTypeForSubmit === "card_advance" ||
          editTxTypeForSubmit === "Exchange" ||
          editTxTypeForSubmit === "exchange_return");
      const firstFriendIntent = parsedEntities
        .map((entId) => {
          const ent = entities.find((e) => e.id === entId);
          return ent && ent.friendship_id !== null
            ? draftExchanges[entId]?.friend_notification_intent
            : undefined;
        })
        .find((v): v is "loan" | "reimbursement" => v === "loan" || v === "reimbursement");
      const sendFriendIntent =
        !splitMode &&
        !isSpecialEditSubmit &&
        hasSelectedFriendEntity &&
        (hasDraftedExchange || hasExchangeCategorySelected)
          ? (firstFriendIntent ?? friendNotificationIntent)
          : null;

      const res =
        isEditSubmit
          ? await updateCashTransactionApi(transactionId, {
              description: description.trim(),
              comment: comment.trim() || null,
              date: normalizedDate,
              price: priceCents,
              user_bank_account_id: formAccountId ? Number(formAccountId) : null,
              category_ids: parsedCategories,
              entity_ids: parsedEntities,
              historical_correction_confirmation: confirmPaidHistory,
              installments: installmentPayload,
              ...(sendFriendIntent ? { friend_notification_intent: sendFriendIntent } : {}),
            })
          : await createCashTransactionApi({
              description: description.trim(),
              comment: comment.trim() || undefined,
              date: normalizedDate,
              price: priceCents,
              installments_count: Number(installmentsCount) || 1,
              paid:
                draftItemsForSubmit.length > 0 &&
                draftItemsForSubmit.every((item) => item.paid),
              user_bank_account_id: formAccountId ? Number(formAccountId) : null,
              category_ids: parsedCategories,
              entity_ids: parsedEntities,
              installments: installmentPayload,
              ...(sendFriendIntent ? { friend_notification_intent: sendFriendIntent } : {}),
            });

      const txId = res.transaction.id;

      if (splitMode && draftLineItems.length >= 2) {
        await replaceLineItemsApi({
          transactable_type: "CashTransaction",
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
            const ent = entities.find((e) => e.id === entId);
            const entIntent =
              ent && ent.friendship_id !== null
                ? (ex.friend_notification_intent ?? sendFriendIntent ?? undefined)
                : undefined;
            await upsertEntityTransactionApi({
              transactable_type: "CashTransaction",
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
              ...(entIntent ? { friend_notification_intent: entIntent } : {}),
            });
          }
        }
      }

      for (const file of pendingFiles) {
        await uploadAttachmentApi("CashTransaction", txId, file);
      }

      if (view === "new" && activeFiscalDraft) {
        if (activeFiscalDraft.accessKey) {
          try {
            await linkFiscalDocumentApi({
              access_key: activeFiscalDraft.accessKey,
              transactable_type: "CashTransaction",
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
            ? "Transação em caixa atualizada."
            : "Cash transaction updated."
          : isPt
            ? "Transação em caixa criada."
            : "Cash transaction created.",
      );
      await invalidateCashQueries();
      await queryClient.invalidateQueries({
        queryKey: ["cash_transaction", res.transaction.id],
      });

      const nextChainIds = Array.from(new Set([...chainRecordIds, res.transaction.id]));

      if (view === "new" && continueChain && !finishChain) {
        setChainRecordIds(nextChainIds);
        setPriceCents(0);
        setPendingFiles([]);
        setInstallmentPriceOverrides({});
        setInstallmentDateOverrides({});
        setInstallmentPeriodOverrides({});
        setDraftInstallmentPaidOverrides({});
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

      setChainRecordIds([]);
      navigate(
        initialParams.accountId
          ? `/cash?user_bank_account_id=${initialParams.accountId}`
          : "/cash",
      );
    },
    onError: handleApiError,
  });

  const togglePaidMutation = useMutation({
    mutationFn: ({ txId, instId }: { txId: number; instId: number }) =>
      toggleCashInstallmentPaidApi(txId, instId),
    onSuccess: async () => {
      setErrorText(null);
      await invalidateCashQueries();
      if (transactionId !== undefined) {
        await queryClient.invalidateQueries({ queryKey: ["cash_transaction", transactionId] });
      }
    },
    onError: handleApiError,
  });

  const selectedRows = useMemo(
    () => installmentRows.filter((r) => checkedInstallmentIds.includes(r.installment_id)),
    [installmentRows, checkedInstallmentIds],
  );
  const checkedTxIds = useMemo(
    () => Array.from(new Set(selectedRows.map((r) => r.cash_transaction_id))),
    [selectedRows],
  );

  const bulkTogglePaidMutation = useMutation({
    mutationFn: async () => {
      for (const row of selectedRows) {
        await toggleCashInstallmentPaidApi(row.cash_transaction_id, row.installment_id);
      }
    },
    onSuccess: async () => {
      setErrorText(null);
      setCheckedInstallmentIds([]);
      notifySuccess(isPt ? "Status de pagamento atualizado." : "Paid status updated.");
      await invalidateCashQueries();
    },
    onError: handleApiError,
  });

  const bulkPayMultipleMutation = useMutation({
    mutationFn: () => {
      const isMulti = selectedRows.length > 1;
      return payMultipleCashInstallmentsApi({
        installment_ids: checkedInstallmentIds,
        date: payDate,
        price_cents: isMulti ? selectedSumCents : payAmountCents,
        split_installment_id: undefined,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      setPayModalOpen(false);
      setPayFromSingleRow(false);
      setCheckedInstallmentIds([]);
      notifySuccess(isPt ? "Pagamento registrado." : "Payment recorded.");
      await invalidateCashQueries();
    },
    onError: handleApiError,
  });

  const bulkTransferMultipleMutation = useMutation({
    mutationFn: () =>
      transferMultipleCashInstallmentsApi({
        installment_ids: checkedInstallmentIds,
        reference_date: transferReferenceDate,
        date: transferDate,
      }),
    onSuccess: async () => {
      setErrorText(null);
      setTransferModalOpen(false);
      setCheckedInstallmentIds([]);
      notifySuccess(isPt ? "Transações transferidas." : "Transactions transferred.");
      await invalidateCashQueries();
    },
    onError: handleApiError,
  });

  const bulkTransferBankMutation = useMutation({
    mutationFn: async (targetBankId: number) => {
      const seenTx = new Set<number>();
      for (const row of selectedRows) {
        if (seenTx.has(row.cash_transaction_id)) {
          continue;
        }
        seenTx.add(row.cash_transaction_id);
        await updateCashTransactionApi(row.cash_transaction_id, {
          user_bank_account_id: targetBankId,
          historical_correction_confirmation: row.transaction_paid,
        });
      }
    },
    onSuccess: async () => {
      setErrorText(null);
      setCheckedInstallmentIds([]);
      notifySuccess(isPt ? "Conta bancária atualizada." : "Bank account updated.");
      await invalidateCashQueries();
    },
    onError: handleApiError,
  });

  const bulkSubscribeMutation = useMutation({
    mutationFn: (subscriptionId: number) =>
      attachSubscriptionTransactionsApi(subscriptionId, {
        transactions: checkedTxIds.map((id) => ({
          transactable_type: "CashTransaction",
          transactable_id: id,
        })),
      }),
    onSuccess: async () => {
      setCheckedInstallmentIds([]);
      await queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
      notifySuccess(isPt ? "Transações adicionadas à assinatura." : "Added to subscription.");
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: ({ id, confirmHistory }: { id: number; confirmHistory: boolean }) =>
      deleteCashTransactionApi(id, confirmHistory),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      setShowDeleteOpen(false);
      setEditDeleteOpen(false);
      notifySuccess(isPt ? "Transação excluída." : "Transaction deleted.");
      await invalidateCashQueries();
      if (view === "show" || view === "edit") {
        navigate(returnToIndexUrl);
      }
    },
    onError: handleApiError,
  });

  const selectedSumCents = useMemo(
    () => selectedRows.reduce((acc, row) => acc + row.price, 0),
    [selectedRows],
  );

  const toggleCheckedRow = (
    row: CashInstallmentIndexItemDto,
    checked: boolean,
    shiftHeld: boolean,
  ) => {
    const visibleRows = groupedByPeriod.flatMap((g) => g.rows);
    const currentIdx = visibleRows.findIndex((r) => r.installment_id === row.installment_id);
    const anchorIdx =
      lastAnchorInstallmentIdRef.current !== null
        ? visibleRows.findIndex((r) => r.installment_id === lastAnchorInstallmentIdRef.current)
        : -1;

    if ((shiftHeld || shiftPressedRef.current) && currentIdx !== -1 && anchorIdx !== -1) {
      const start = Math.min(anchorIdx, currentIdx);
      const end = Math.max(anchorIdx, currentIdx);
      const rangeIds = visibleRows.slice(start, end + 1).map((r) => r.installment_id);
      setCheckedInstallmentIds((prev) => {
        const next = new Set(prev);
        for (const id of rangeIds) {
          if (checked) next.add(id);
          else next.delete(id);
        }
        return Array.from(next);
      });
    } else {
      setCheckedInstallmentIds((prev) =>
        checked
          ? prev.includes(row.installment_id)
            ? prev
            : [...prev, row.installment_id]
          : prev.filter((id) => id !== row.installment_id),
      );
    }
    lastAnchorInstallmentIdRef.current = row.installment_id;
  };

  // --- Dedicated #new & #edit screen ---
  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const isDuplicate = !isEdit && initialParams.duplicateFrom !== undefined;
    const formMode = isEdit ? "edit" : isDuplicate ? "duplicate" : "new";
    const backHref = initialParams.accountId
      ? `/cash?user_bank_account_id=${initialParams.accountId}`
      : "/cash";

    const editTx = detailQuery.data?.transaction;
    const txType = editTx?.cash_transaction_type;
    const editCategoryNames = new Set(
      (detailQuery.data?.categories ?? []).map((c) => c.category_name.toUpperCase()),
    );
    const isCardPayment =
      isEdit &&
      (editCategoryNames.has("CARD PAYMENT") ||
        txType === "CardInstallment" ||
        txType === "card_payment");
    const isCardAdvance =
      isEdit &&
      (editCategoryNames.has("CARD ADVANCE") ||
        txType === "CardTransaction" ||
        txType === "card_advance");
    const isExchangeReturn =
      isEdit &&
      (editCategoryNames.has("EXCHANGE RETURN") ||
        txType === "Exchange" ||
        txType === "exchange_return");
    const isGeneratedPiggyBankReturn =
      isEdit &&
      (txType === "PiggyBank" ||
        txType === "piggy_bank_return" ||
        Boolean(detailQuery.data?.links?.piggy_bank_contributions?.length));
    const readOnlyAllocations =
      isCardPayment || isCardAdvance || isExchangeReturn || isGeneratedPiggyBankReturn;
    const allocationsDisabled = splitMode || readOnlyAllocations;
    const priceAndInstDisabled = isCardPayment || isCardAdvance || isGeneratedPiggyBankReturn;

    const persistedInstallments = isEdit ? detailQuery.data?.installments : undefined;
    const installmentDrafts = buildInstallmentDrafts({
      persistedInstallments,
      priceCents,
      installmentsCount: Number(installmentsCount) || 1,
      date,
      isNonCredit: false,
    }).map((inst) => ({
      ...inst,
      priceCents: installmentPriceOverrides[inst.key] ?? inst.priceCents,
      date: installmentDateOverrides[inst.key] ?? inst.date,
      month: installmentPeriodOverrides[inst.key]?.month ?? inst.month,
      year: installmentPeriodOverrides[inst.key]?.year ?? inst.year,
      paid: isEdit ? inst.paid : (draftInstallmentPaidOverrides[inst.key] ?? false),
      locked: isEdit ? inst.locked : false,
    }));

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
        targetId: "cash-tx-desc",
        focus: () => document.getElementById("cash-tx-desc")?.focus(),
      },
      {
        key: "comment",
        label: isPt ? "Comentário" : "Comment",
        targetId: "cash-tx-comment",
        focus: () => document.getElementById("cash-tx-comment")?.focus(),
      },
      {
        key: "bank_account",
        label: t.bankAccountLabel,
        targetId: "cash-tx-bank",
        focus: () => focusSelectTrigger("cash-tx-bank"),
      },
      ...(!allocationsDisabled
        ? [
            {
              key: "category",
              label: t.subCategories,
              targetId: "cash-tx-category-add",
              focus: () => focusSelectTrigger("cash-tx-category-add"),
            },
            {
              key: "entity",
              label: t.subEntities,
              targetId: "cash-tx-entity-add",
              focus: () => focusSelectTrigger("cash-tx-entity-add"),
            },
          ]
        : []),
      {
        key: "date",
        label: t.dateLabel,
        targetId: "cash-tx-date",
        focus: () => document.getElementById("cash-tx-date")?.focus(),
      },
      {
        key: "time",
        label: isPt ? "Hora" : "Time",
        targetId: "cash-tx-date-time",
        focus: () => document.getElementById("cash-tx-date-time")?.focus(),
      },
      ...(!priceAndInstDisabled
        ? [
            {
              key: "price",
              label: t.amountLabel,
              targetId: "cash-tx-price",
              focus: () => document.getElementById("cash-tx-price")?.focus(),
            },
            {
              key: "installments",
              label: t.installmentsLabel,
              targetId: "cash-tx-inst-wrap",
              focus: () => document.getElementById("cash-tx-inst")?.focus(),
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
      setChainRecordIds([]);
      navigate(backHref);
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
        buttonId="cash-tx-attachments-btn"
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
                    queryKey: ["attachments", "CashTransaction", transactionId],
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
                    ? `/card-transactions/new?fiscal_receipt_draft_id=${fiscalDraftIdParam}`
                    : "/card-transactions/new"
                }
                title={isPt ? "Mudar para transação de cartão" : "Switch to card transaction"}
                aria-label={isPt ? "Mudar para transação de cartão" : "Switch to card transaction"}
                className="group inline-flex h-7 items-center gap-1 rounded-full border border-border/80 bg-background/95 px-2 text-xs font-medium text-muted-foreground shadow-xs backdrop-blur-sm transition-all hover:border-sky-500/60 hover:text-sky-700 dark:hover:text-sky-300"
              >
                <HelpCircle className="h-3.5 w-3.5 shrink-0" />
                <span className="hidden max-w-0 overflow-hidden whitespace-nowrap transition-all duration-150 group-hover:max-w-[14rem] sm:inline">
                  {isPt ? "Mudar para cartão" : "Switch to card transaction"}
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
              if (!description.trim()) return;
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
              id="cash-tx-desc"
              aria-label={t.descriptionLabel}
              placeholder={t.descriptionLabel}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              disabled={isCardPayment}
              autoFocus
              autoComplete="off"
              required
            />

            {/* Row 2: Comment in AutoGrowTextarea */}
            <AutoGrowTextarea
              id="cash-tx-comment"
              aria-label={isPt ? "Comentário" : "Comment"}
              placeholder={isPt ? "Comentário opcional..." : "Optional comment..."}
              value={comment}
              onChange={(e) => setComment(e.target.value)}
              disabled={isCardPayment}
            />

            {/* Row 3: Bank Account, Category, Entity, Date/Time, Price + =, Installments */}
            <div className="flex flex-wrap items-center gap-2 lg:flex-nowrap">
              <div className="w-full sm:w-48 lg:w-40 lg:flex-none xl:w-48">
                <Select
                  id="cash-tx-bank"
                  ariaLabel={t.bankAccountLabel}
                  value={formAccountId}
                  onValueChange={setFormAccountId}
                  searchable
                  options={[
                    { value: "", label: "-" },
                    ...accounts.map((acc) => ({
                      value: String(acc.id),
                      label: acc.name ?? `#${acc.id}`,
                    })),
                  ]}
                />
              </div>

              <div
                className={`grid w-full grid-cols-2 gap-2 lg:min-w-0 lg:flex-1 ${
                  allocationsDisabled ? "pointer-events-none opacity-50" : ""
                }`}
              >
                <Select
                  id="cash-tx-category-add"
                  ariaLabel={t.subCategories}
                  value=""
                  disabled={allocationsDisabled}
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
                  id="cash-tx-entity-add"
                  ariaLabel={t.subEntities}
                  value=""
                  disabled={allocationsDisabled}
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
                  id="cash-tx-date"
                  label={t.dateLabel}
                  value={date}
                  onChange={(nextDate) => {
                    setDate(nextDate);
                    if (!isEdit) {
                      const nextDrafts = buildInstallmentDrafts({
                        priceCents,
                        installmentsCount: Number(installmentsCount) || 1,
                        date: nextDate,
                        isNonCredit: false,
                      });
                      const nextPaid: Record<string, boolean> = {};
                      for (const inst of nextDrafts) {
                        const effDate = installmentDateOverrides[inst.key] ?? inst.date;
                        nextPaid[inst.key] = isLocalDateTimePastOrNow(effDate);
                      }
                      setDraftInstallmentPaidOverrides(nextPaid);
                    }
                  }}
                  showTime
                  hideLabel
                  required
                />
              </div>

              <div className="w-full sm:w-52 lg:w-[11.5rem] lg:flex-none xl:w-[13rem]">
                <CurrencyInput
                  id="cash-tx-price"
                  label={t.amountLabel}
                  valueCents={priceCents}
                  disabled={priceAndInstDisabled}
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
                      disabled={priceAndInstDisabled}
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
                      className="inline-flex h-10 w-9 shrink-0 cursor-pointer items-center justify-center rounded-r-sm border border-l-0 border-slate-300/90 bg-white font-mono text-sm font-bold text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50 dark:border-slate-700/90 dark:bg-slate-950/60 dark:text-slate-200 dark:hover:bg-slate-800"
                    >
                      =
                    </button>
                  }
                />
              </div>

              <div
                id="cash-tx-inst-wrap"
                className="flex h-10 w-full items-stretch overflow-hidden rounded-sm border border-slate-300/90 bg-white shadow-xs transition-[border-color,box-shadow] focus-within:border-sky-500/80 focus-within:ring-2 focus-within:ring-sky-500/25 sm:w-40 lg:w-[8.75rem] lg:flex-none xl:w-[9.5rem] dark:border-slate-700/90 dark:bg-slate-950/60 dark:focus-within:border-sky-400/80 dark:focus-within:ring-sky-400/25"
              >
                <input
                  id="cash-tx-inst"
                  aria-label={t.installmentsLabel}
                  type="number"
                  min={1}
                  max={72}
                  disabled={priceAndInstDisabled}
                  value={installmentsCount}
                  onFocus={(e) => e.currentTarget.select()}
                  onChange={(e) => {
                    setInstallmentsCount(e.target.value);
                    setInstallmentPriceOverrides({});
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
              splitSupported={
                !readOnlyAllocations &&
                (!isEdit || (detailQuery.data?.installments.length ?? 1) <= 1)
              }
              readOnlyAllocations={readOnlyAllocations}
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
              isCardTransaction={false}
              isNonCreditCard
              parentInstallmentsCount={Number(installmentsCount) || 1}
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
              onChangeItemDate={(key, nextDate) => {
                setInstallmentDateOverrides((prev) => ({
                  ...prev,
                  [key]: nextDate,
                }));
                if (!isEdit) {
                  setDraftInstallmentPaidOverrides((prev) => ({
                    ...prev,
                    [key]: isLocalDateTimePastOrNow(nextDate),
                  }));
                }
              }}
              onChangeItemMonthYear={(key, nextMonth, nextYear) =>
                setInstallmentPeriodOverrides((prev) => ({
                  ...prev,
                  [key]: { month: nextMonth, year: nextYear },
                }))
              }
              onChangeItemPrice={
                priceAndInstDisabled
                  ? undefined
                  : (key, nextCents) =>
                      setInstallmentPriceOverrides((prev) => ({
                        ...prev,
                        [key]: nextCents,
                      }))
              }
              onTogglePaid={
                isEdit && transactionId !== undefined
                  ? (inst) => {
                      const instId = Number(inst.key);
                      if (!Number.isFinite(instId)) return;
                      if (inst.paid) {
                        setUnpaidConfirmInst({
                          txId: transactionId,
                          instId,
                          number: inst.number,
                          total: installmentDrafts.length,
                        });
                      } else {
                        togglePaidMutation.mutate({ txId: transactionId, instId });
                      }
                    }
                  : (inst) => {
                      setDraftInstallmentPaidOverrides((prev) => ({
                        ...prev,
                        [inst.key]: !inst.paid,
                      }));
                    }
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
                    {!readOnlyAllocations && (
                      <SafeLink
                        to={`/cash/new?duplicate_from=${transactionId}${formAccountId ? `&user_bank_account_id=${formAccountId}` : ""}`}
                        className="inline-flex h-10 min-w-44 items-center justify-center gap-2 rounded-sm border border-orange-500/60 bg-orange-500/10 px-4 py-2 text-sm font-medium text-orange-800 transition-colors hover:bg-orange-500/20 sm:min-w-48 dark:text-orange-300"
                      >
                        <Copy className="h-4 w-4" />
                        <span>{isPt ? "Duplicar" : "Duplicate"}</span>
                      </SafeLink>
                    )}
                    {isCardPayment && editTx?.user_card_id !== null && editTx?.user_card_id !== undefined && (
                      <SafeLink
                        to={`/card-transactions?user_card_id=${editTx.user_card_id}`}
                        className="inline-flex h-10 min-w-44 items-center justify-center rounded-sm border border-slate-300/90 bg-white px-4 py-2 text-sm font-medium text-foreground shadow-xs transition-colors hover:bg-accent hover:text-accent-foreground sm:min-w-48 dark:border-slate-700/90 dark:bg-slate-900/60 dark:shadow-none dark:hover:border-slate-600 dark:hover:bg-slate-800"
                      >
                        {t.navCards}
                      </SafeLink>
                    )}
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
            onOpenAttachments={() => document.getElementById("cash-tx-attachments-btn")?.click()}
            attachmentsTargetId="cash-tx-attachments-btn"
            singleQuickJump={
              !splitMode && !readOnlyAllocations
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
              splitMode && !readOnlyAllocations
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

        <ModalDialog
          open={unpaidConfirmInst !== null}
          title={isPt ? "Marcar como não paga" : "Mark as unpaid"}
          onClose={() => setUnpaidConfirmInst(null)}
        >
          <div className="space-y-4">
            <p className="text-sm text-muted-foreground">
              {isPt
                ? `Tem certeza que deseja marcar a parcela #${unpaidConfirmInst?.number}/${unpaidConfirmInst?.total} como não paga?`
                : `Are you sure you want to mark installment #${unpaidConfirmInst?.number}/${unpaidConfirmInst?.total} as unpaid?`}
            </p>
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => setUnpaidConfirmInst(null)}
              >
                {isPt ? "Cancelar" : "Cancel"}
              </Button>
              <Button
                type="button"
                variant="destructive"
                disabled={togglePaidMutation.isPending}
                onClick={() => {
                  if (!unpaidConfirmInst) return;
                  togglePaidMutation.mutate(
                    { txId: unpaidConfirmInst.txId, instId: unpaidConfirmInst.instId },
                    { onSuccess: () => setUnpaidConfirmInst(null) },
                  );
                }}
              >
                {isPt ? "Confirmar" : "Confirm"}
              </Button>
            </div>
          </div>
        </ModalDialog>
      </>
    );
  }

  // --- Dedicated #show screen ---
  if (view === "show" && transactionId !== undefined) {
    const detail = detailQuery.data;
    const tx = detail?.transaction;
    const backHref = tx?.user_bank_account_id
      ? `/cash?user_bank_account_id=${tx.user_bank_account_id}`
      : "/cash";
    const accountInfo = tx?.user_bank_account_id
      ? accounts.find((a) => a.id === tx.user_bank_account_id)
      : undefined;
    const lineItems = showLineItemsQuery.data?.line_items ?? [];
    const attachments = showAttachmentsQuery.data?.attachments ?? [];
    const entityTxs = (showExchangesQuery.data?.entity_transactions ?? []).filter(
      (et) => et.exchanges.length > 0 || et.price_to_be_returned !== 0,
    );
    const paidInstallmentsCount = (detail?.installments ?? []).filter((i) => i.paid).length;
    const totalInstallmentsCount = detail?.installments.length ?? 0;
    const isPartiallyPaid =
      !tx?.paid && paidInstallmentsCount > 0 && paidInstallmentsCount < totalInstallmentsCount;
    const isInvestmentTx = tx?.cash_transaction_type === "investment";
    const links = detail?.links;
    const hasAnyLinks = Boolean(
      links &&
        (links.subscription ||
          links.reference ||
          links.piggy_bank_return ||
          links.piggy_bank_contributions.length > 0 ||
          links.descendants.length > 0),
    );
    const linkHrefForTyped = (recordType: string, id: number) => {
      if (recordType === "CashTransaction") return `/cash/${id}`;
      if (recordType === "CardTransaction") return `/card-transactions/${id}`;
      if (recordType === "Budget") return `/budgets/${id}`;
      return `/cash/${id}`;
    };
    const linkLabelForTyped = (recordType: string) => {
      if (recordType === "CashTransaction") return isPt ? "Transação em Caixa" : "Cash Transaction";
      if (recordType === "CardTransaction") return isPt ? "Transação de Cartão" : "Card Transaction";
      if (recordType === "Budget") return isPt ? "Orçamento" : "Budget";
      return recordType;
    };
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
                {tx.cash_transaction_type && tx.cash_transaction_type !== "ordinary" && (
                  <span className="rounded-full bg-sky-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-sky-900 dark:bg-sky-950/60 dark:text-sky-200">
                    {tx.cash_transaction_type.replace(/_/g, " ")}
                  </span>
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
                  to={`/audits?item_type=CashTransaction&item_id=${tx.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                <SafeLink
                  to="/cash?all_months=1"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ListFilter className="h-3.5 w-3.5" />
                  {isPt ? "Ver na lista" : "View in list"}
                </SafeLink>
                <SafeLink
                  to={`/cash/${tx.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                <SafeLink
                  to={`/cash/new?duplicate_from=${tx.id}`}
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
                <ShowStatCard label={t.dateLabel} value={formatShorterDate(tx.date, locale)} />
                <ShowStatCard
                  label={isPt ? "Mês" : "Month"}
                  value={monthLabel.charAt(0).toUpperCase() + monthLabel.slice(1)}
                />
                <ShowStatCard
                  label={t.bankAccountLabel}
                  value={
                    tx.user_bank_account_id ? (
                      <SafeLink
                        to={`/accounts/${tx.user_bank_account_id}`}
                        className="text-sky-700 hover:underline dark:text-sky-400"
                      >
                        {accountInfo?.name || accountInfo?.bank_name || `#${tx.user_bank_account_id}`}
                      </SafeLink>
                    ) : (
                      "-"
                    )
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

            {detail.piggy_bank_return_summary &&
              (() => {
                const pb = detail.piggy_bank_return_summary;
                const paidReturnCents = detail.installments
                  .filter((i) => i.paid)
                  .reduce((acc, i) => acc + i.price, 0);
                const remainingCents = tx.price - paidReturnCents;
                const hasUnpaidInstallment = detail.installments.some((i) => !i.paid);
                return (
                  <ShowSectionCard
                    title={isPt ? "Retorno de Cofrinho" : "Piggy Bank Return"}
                    defaultOpen
                  >
                    <div className="space-y-3">
                      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                        <ShowStatCard
                          label={isPt ? "Principal" : "Baseline"}
                          value={formatCents(pb.baseline_cents, intlLocale)}
                        />
                        <ShowStatCard
                          label={
                            isPt
                              ? `Ajustes (${pb.valuations.length})`
                              : `Adjustments (${pb.valuations.length})`
                          }
                          value={formatCents(pb.adjustments_cents, intlLocale)}
                        />
                        <ShowStatCard
                          label={isPt ? "Retorno Pago" : "Paid Return"}
                          value={formatCents(paidReturnCents, intlLocale)}
                        />
                        <ShowStatCard
                          label={t.remainingLabel}
                          value={formatCents(remainingCents, intlLocale)}
                          emphasis
                        />
                      </div>

                      {hasUnpaidInstallment && (
                        <div className="flex flex-col gap-3 rounded-2xl border border-emerald-500/30 bg-emerald-500/5 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                          <div className="min-w-0">
                            <p className="text-sm font-bold text-foreground">
                              {isPt
                                ? "Conciliar rendimento líquido observado"
                                : "Reconcile observed net balance"}
                            </p>
                            <p className="text-xs text-muted-foreground">
                              {isPt
                                ? "Atualize o retorno projetado com base no saldo líquido real."
                                : "Adjust the projected return to match the real net balance."}
                            </p>
                          </div>
                          <Button
                            type="button"
                            size="sm"
                            onClick={() => setReconcileModalOpen(true)}
                            className="shrink-0 bg-emerald-600 text-white hover:bg-emerald-500"
                          >
                            <Scale className="h-3.5 w-3.5" />
                            <span>
                              {isPt ? "Conciliar Saldo" : "Reconcile Valuation"}
                            </span>
                          </Button>
                        </div>
                      )}

                      {pb.valuations.length > 0 && (
                        <div className="max-h-56 overflow-y-auto rounded-2xl border border-border bg-card">
                          <table className="w-full border-collapse text-xs">
                            <thead className="sticky top-0 z-10">
                              <tr className="bg-zinc-950 text-[10px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                                <th className="px-3 py-2 text-left">{t.dateLabel}</th>
                                <th className="px-3 py-2 text-left">{t.descriptionLabel}</th>
                                <th className="px-3 py-2 text-right">{t.amountLabel}</th>
                              </tr>
                            </thead>
                            <tbody className="divide-y divide-border/70">
                              {pb.valuations.map((v) => (
                                <tr key={v.id} className="hover:bg-muted/30">
                                  <td className="px-3 py-1.5 whitespace-nowrap">
                                    {formatShorterDate(v.date, locale)}
                                  </td>
                                  <td className="px-3 py-1.5 font-medium">
                                    <SafeLink
                                      to={`/piggy-banks/${v.id}`}
                                      className="text-sky-700 hover:underline dark:text-sky-400"
                                    >
                                      {v.description || `#${v.id}`}
                                    </SafeLink>
                                  </td>
                                  <td className="px-3 py-1.5 text-right font-mono font-bold whitespace-nowrap">
                                    {formatCents(v.price, intlLocale)}
                                  </td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        </div>
                      )}
                    </div>
                  </ShowSectionCard>
                );
              })()}

            {lineItems.length > 0 && (
              <TransactionLineItemsSection
                lineItems={lineItems}
                intlLocale={intlLocale}
                isPt={isPt}
                locale={locale}
              />
            )}

            <ShowSectionCard title={t.installmentsLabel}>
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
                      <th className="px-3 py-2.5 text-right">{isPt ? "Saldo" : "Balance"}</th>
                      <th className="w-32 px-3 py-2.5 text-right" aria-label="Action" />
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border/70">
                    {detail.installments.map((inst) => {
                      const canTogglePaid = !(isInvestmentTx && inst.paid);
                      return (
                        <tr key={inst.id} className="hover:bg-muted/30">
                          <td className="px-3 py-2.5 text-center font-mono text-xs font-semibold">
                            {String(inst.number).padStart(2, "0")}/
                            {String(tx.cash_installments_count).padStart(2, "0")}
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
                          <td className="px-3 py-2.5 text-right font-mono text-xs text-muted-foreground">
                            {inst.balance !== null ? formatCents(inst.balance, intlLocale) : "-"}
                          </td>
                          <td className="px-3 py-2.5 text-right">
                            {canTogglePaid ? (
                              <Button
                                size="sm"
                                variant={inst.paid ? "secondary" : "outline"}
                                onClick={() => {
                                  if (inst.paid) {
                                    setUnpaidConfirmInst({
                                      txId: tx.id,
                                      instId: inst.id,
                                      number: inst.number,
                                      total: tx.cash_installments_count,
                                    });
                                  } else {
                                    togglePaidMutation.mutate({
                                      txId: tx.id,
                                      instId: inst.id,
                                    });
                                  }
                                }}
                              >
                                {inst.paid ? t.markUnpaid : t.togglePaid}
                              </Button>
                            ) : null}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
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
                  {(links.subscription || links.reference || links.piggy_bank_return) && (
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
                      {links.piggy_bank_return && (
                        <SafeLink
                          to={`/cash/${links.piggy_bank_return.id}`}
                          className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                        >
                          <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                            {isPt ? "Retorno de Cofrinho" : "Piggy Bank Return"}
                          </div>
                          <div className="mt-0.5 font-bold text-foreground">
                            {links.piggy_bank_return.description}
                          </div>
                        </SafeLink>
                      )}
                    </div>
                  )}

                  {links.piggy_bank_contributions.length > 0 && (
                    <div className="space-y-2">
                      <p className="rounded-xl border border-border bg-card px-3.5 py-2 text-xs font-semibold text-muted-foreground">
                        {isPt
                          ? `Aportes de Cofrinho (${links.piggy_bank_contributions.length})`
                          : `Piggy Bank Contributions (${links.piggy_bank_contributions.length})`}
                      </p>
                      <div className="flex flex-col gap-2">
                        {links.piggy_bank_contributions.map((c) => (
                          <SafeLink
                            key={c.id}
                            to={`/cash/${c.id}`}
                            className="block w-full rounded-xl border border-border bg-card px-3.5 py-2.5 text-sm transition-colors hover:bg-muted/40"
                          >
                            <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-muted-foreground">
                              {isPt ? "Aporte" : "Contribution"}
                            </div>
                            <div className="mt-0.5 font-bold text-foreground">{c.description}</div>
                          </SafeLink>
                        ))}
                      </div>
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
        <ModalDialog
          open={unpaidConfirmInst !== null}
          onClose={() => setUnpaidConfirmInst(null)}
          title={t.markUnpaid}
        >
          <div className="space-y-4">
            {unpaidConfirmInst && (
              <p className="text-sm text-muted-foreground">
                {isPt
                  ? `Tem certeza que deseja marcar a parcela ${String(unpaidConfirmInst.number).padStart(2, "0")}/${String(unpaidConfirmInst.total).padStart(2, "0")} como não paga?`
                  : `Are you sure you want to mark installment ${String(unpaidConfirmInst.number).padStart(2, "0")}/${String(unpaidConfirmInst.total).padStart(2, "0")} as unpaid?`}
              </p>
            )}
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => setUnpaidConfirmInst(null)}
                disabled={togglePaidMutation.isPending}
              >
                {isPt ? "Cancelar" : "Cancel"}
              </Button>
              <Button
                type="button"
                variant="destructive"
                data-autofocus="true"
                disabled={togglePaidMutation.isPending}
                onClick={() => {
                  if (!unpaidConfirmInst) return;
                  togglePaidMutation.mutate(
                    { txId: unpaidConfirmInst.txId, instId: unpaidConfirmInst.instId },
                    { onSuccess: () => setUnpaidConfirmInst(null) },
                  );
                }}
              >
                {t.markUnpaid}
              </Button>
            </div>
          </div>
        </ModalDialog>
        {tx && detail?.piggy_bank_return_summary && (
          <PiggyBankReconcileModal
            open={reconcileModalOpen}
            onClose={() => setReconcileModalOpen(false)}
            returnCashTransactionId={tx.id}
            targetLabel={tx.description}
            initialObservedNetCents={tx.price}
            intlLocale={intlLocale}
            isPt={isPt}
            onApplied={async () => {
              notifySuccess(
                isPt ? "Conciliação aplicada." : "Reconciliation applied.",
              );
              await invalidateCashQueries();
              await queryClient.invalidateQueries({
                queryKey: ["cash_transaction", tx.id],
              });
            }}
            onError={handleApiError}
          />
        )}
      </div>
    );
  }

  // --- #index view (Group C1 parity) ---
  const hasActiveFilters =
    Boolean(search.trim()) ||
    Boolean(filterAccountId) ||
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
    Boolean(advFilters.fromDate) ||
    Boolean(advFilters.toDate) ||
    advFilters.exchangeBoundType !== "all";

  const clearAllFilters = () => {
    setSearch("");
    setFilterAccountId("");
    setFilterCategoryIds([]);
    setFilterEntityIds([]);
    setPeriodMode("default");
    setSelectedMonthYears([]);
    setAdvFilters(DEFAULT_ADV_FILTERS);
    setAdvDraft(DEFAULT_ADV_FILTERS);
    navigate("/cash");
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
        to={filterAccountId ? `/cash/new?user_bank_account_id=${filterAccountId}` : "/cash/new"}
        className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
      >
        <Plus className="h-3.5 w-3.5" />
        <span>{t.newTransaction}</span>
      </SafeLink>
    </>
  );

  const monthFmtHeader = new Intl.DateTimeFormat(intlLocale, {
    month: "long",
    year: "numeric",
  });
  const monthFmtShort = new Intl.DateTimeFormat(intlLocale, {
    month: "short",
  });

  const prefDefaultLabel = isPt ? "Padrão" : "Default";
  const sortOptions: SelectOption[] = [
    {
      value: "installment_date",
      label: isPt ? "Data da Parcela" : "Cash Installment Date",
      badge: serverDefaultSort === "installment_date" ? prefDefaultLabel : undefined,
    },
    {
      value: "transaction_date",
      label: isPt ? "Data da Transação" : "Cash Transaction Date",
      badge: serverDefaultSort === "transaction_date" ? prefDefaultLabel : undefined,
    },
    {
      value: "description",
      label: t.descriptionLabel,
      badge: serverDefaultSort === "description" ? prefDefaultLabel : undefined,
    },
    {
      value: "price",
      label: t.amountLabel,
      badge: serverDefaultSort === "price" ? prefDefaultLabel : undefined,
    },
  ];

  const bulkPending =
    bulkTogglePaidMutation.isPending ||
    bulkPayMultipleMutation.isPending ||
    bulkTransferMultipleMutation.isPending ||
    bulkTransferBankMutation.isPending ||
    bulkSubscribeMutation.isPending;

  const transferMonthOptions = useMemo<SelectOption[]>(() => {
    const now = new Date();
    return Array.from({ length: 13 }, (_, idx) => {
      const d = new Date(now.getFullYear(), now.getMonth() + idx, 1);
      const shortM = monthFmtShort.format(d).replace(/\.$/, "").toUpperCase();
      const yy = String(d.getFullYear()).slice(-2);
      return {
        value: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`,
        label: `${shortM} ${yy}`,
      };
    });
  }, [monthFmtShort]);

  return (
    <div className="w-full min-w-0 space-y-6">
      <FloatingTotalBookmark
        totalCents={totalFilteredCents}
        intlLocale={intlLocale}
        label={isPt ? "Total filtrado" : "Filtered total"}
      />

      <div className="space-y-3 rounded-lg border border-border bg-card p-3 shadow-xs">
        {showMonthGrid ? (
          <MonthYearSelector
            year={filterYear}
            month={null}
            selectedMonthYears={effectiveActiveMonthYears}
            years={availableYears}
            countsByMonth={countsByMonthForYear}
            rightSlot={periodGridRightButtons}
            onChangeYear={(y) => setFilterYear(y)}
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
              className="w-56"
              searchable={false}
              value={sortField}
              onValueChange={(v) => {
                setUserOverrodeSort(true);
                setSortField(v as CashSortField);
              }}
              options={sortOptions}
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
        selectedIds={checkedInstallmentIds}
        selectedSumCents={selectedSumCents}
        totalRowCount={installmentRows.length}
        pending={bulkPending}
        onSelectAll={() =>
          setCheckedInstallmentIds(installmentRows.map((r) => r.installment_id))
        }
        onClearSelection={() => setCheckedInstallmentIds([])}
        onBulkPay={() => bulkTogglePaidMutation.mutate()}
        onOpenPayModal={() => {
          setPayFromSingleRow(false);
          setPayDate(currentDateTimeLocal());
          setPayAmountCents(selectedSumCents);
          setPayModalOpen(true);
        }}
        onOpenTransferModal={() => {
          const now = new Date();
          setTransferReferenceDate(
            `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`,
          );
          setTransferDate(currentDateTimeLocal());
          setTransferModalOpen(true);
        }}
        onOpenAllocations={() => setAllocationsOpen(true)}
      />

      {groupedByPeriod.length === 0 ? (
        <div className="rounded-lg border border-border bg-card p-8 text-center text-sm text-muted-foreground">
          {t.noTransactions}
        </div>
      ) : (
        <div className="min-w-0 space-y-6">
          {groupedByPeriod.map((group) => {
            const rawLabel = monthFmtHeader.format(new Date(group.year, group.month - 1, 1));
            const periodLabel = rawLabel.charAt(0).toUpperCase() + rawLabel.slice(1);

            return (
              <fieldset
                key={group.monthYear}
                className="min-w-0 rounded-lg border border-border bg-card/40 p-2 sm:p-3"
              >
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                  <MonthYearHeader periodLabel={periodLabel} totalCents={group.totalCents} />
                </div>

                {isMobile ? (
                  <div className="space-y-5 pt-2.5">
                    {group.rows.map((row) => {
                      const checked = checkedInstallmentIds.includes(row.installment_id);
                      const inlineRowStyle = rowColourStyle(row.categories, rowColorMode);
                      const isColoured = Boolean(inlineRowStyle);
                      const failedZeroed = isFailedZeroedReturn(row);
                      const pulsing = !row.paid && !failedZeroed;
                      const prettyInstallments = `${String(row.number).padStart(2, "0")}/${String(row.cash_installments_count).padStart(2, "0")}`;
                      return (
                        <div
                          key={row.installment_id}
                          data-tx-row
                          data-paid={String(row.paid)}
                          style={inlineRowStyle}
                          className={`relative w-full min-w-0 space-y-2.5 rounded-xl border border-border px-4 pt-5 pb-4 shadow-sm ${
                            isColoured ? "" : "bg-card"
                          } ${pulsing ? "animate-pulse" : ""}`}
                        >
                          <MobileCardPriceBookmark
                            cents={row.price}
                            intlLocale={intlLocale}
                            strikeThrough={failedZeroed}
                          />
                          <div className="flex min-w-0 items-center gap-1.5">
                            {row.line_items.length > 0 && (
                              <span className="shrink-0">
                                <CompositeBadgeCell
                                  lineItems={row.line_items}
                                  installmentsCount={row.cash_installments_count}
                                />
                              </span>
                            )}
                            <SafeLink
                              to={cashRowDescriptionHref(row)}
                              title={row.comment ?? row.description}
                              className="block min-w-0 flex-1 truncate text-[15px] leading-snug font-semibold underline underline-offset-2"
                            >
                              {row.description}
                            </SafeLink>
                            {row.attachments_count > 0 && (
                              <SafeLink
                                to={`/cash/${row.cash_transaction_id}#attachments`}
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
                                } ${row.cash_installments_count === 1 ? "opacity-50" : ""}`}
                              >
                                {prettyInstallments}
                              </span>
                              <CashBankAccountBadge
                                accountId={row.user_bank_account_id}
                                accountName={row.user_bank_account_name}
                                isColoured={isColoured}
                                isPt={isPt}
                              />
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
                                newTxBasePath="/cash/new"
                                align="start"
                              />
                            </div>
                          )}

                          <MobileCardBalanceRow
                            balanceCents={row.balance}
                            intlLocale={intlLocale}
                            isColoured={isColoured}
                            isPt={isPt}
                          />

                          <div className="flex items-center justify-between gap-2 border-t border-current/10 pt-2.5">
                            <input
                              type="checkbox"
                              aria-label={`Select ${row.description} ${row.number}/${row.cash_installments_count}`}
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
                              <CashInstallmentRowActions
                                txId={row.cash_transaction_id}
                                description={row.description}
                                paid={row.paid}
                                canUnpay={row.investment_type_id === null}
                                canBeDestroyed={row.can_be_destroyed}
                                isPt={isPt}
                                onTogglePaid={() => {
                                  if (row.paid) {
                                    togglePaidMutation.mutate({
                                      txId: row.cash_transaction_id,
                                      instId: row.installment_id,
                                    });
                                  } else {
                                    setCheckedInstallmentIds([row.installment_id]);
                                    setPayFromSingleRow(true);
                                    setPayDate(currentDateTimeLocal());
                                    setPayAmountCents(row.price);
                                    setPayModalOpen(true);
                                  }
                                }}
                                onDelete={() => setDeleteTarget(row)}
                              />
                            </div>
                          </div>
                        </div>
                      );
                    })}
                    {group.budgets.map((b) => (
                      <BudgetPerformanceCard
                        key={`budget-${b.id}`}
                        budget={b}
                        intlLocale={intlLocale}
                        rowColorMode={rowColorMode}
                        onDelete={() => setDeleteBudgetTarget(b)}
                      />
                    ))}
                  </div>
                ) : (
                  <div className="overflow-x-auto rounded-lg border border-border bg-card shadow-xs">
                  <table className="w-full border-collapse text-sm">
                    <thead>
                      <tr className="border-b border-border bg-muted/40 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                        <th className="w-28 px-3 py-2 text-left">{t.dateLabel}</th>
                        <th className="px-3 py-2 text-center">{t.descriptionLabel}</th>
                        <th className="px-3 py-2 text-center">{t.subCategories}</th>
                        <th className="px-3 py-2 text-center">{t.subEntities}</th>
                        <th className="px-3 py-2 text-right">{t.amountLabel}</th>
                        <th className="px-3 py-2 text-right">
                          {isPt ? "Saldo" : "Balance"}
                        </th>
                        <th className="w-12 px-3 py-2 text-right" aria-label="Actions" />
                      </tr>
                    </thead>
                    <tbody>
                      {group.rows.map((row) => {
                        const checked = checkedInstallmentIds.includes(row.installment_id);
                        const inlineRowStyle = rowColourStyle(row.categories, rowColorMode);
                        const isColoured = Boolean(inlineRowStyle);
                        const failedZeroed = isFailedZeroedReturn(row);
                        const pulsing = !row.paid && !failedZeroed;
                        const prettyInstallments = `${String(row.number).padStart(2, "0")}/${String(row.cash_installments_count).padStart(2, "0")}`;
                        const investmentPeriodLabel =
                          row.investment_type_id !== null
                            ? (() => {
                                const shortMonth = monthFmtShort
                                  .format(new Date(row.year, row.month - 1, 1))
                                  .replace(/\.$/, "");
                                const capShort =
                                  shortMonth.charAt(0).toUpperCase() + shortMonth.slice(1);
                                return `${capShort} ${String(row.year).slice(-2)}`;
                              })()
                            : null;

                        return (
                          <tr
                            key={row.installment_id}
                            data-tx-row
                            data-paid={String(row.paid)}
                            style={inlineRowStyle}
                            onMouseDown={(e) => {
                              if (e.shiftKey || shiftPressedRef.current) e.preventDefault();
                            }}
                            className={`border-b border-border/70 ${
                              isColoured
                                ? "transition-all hover:brightness-95"
                                : "hover:bg-muted/30"
                            } ${pulsing ? "animate-pulse" : ""}`}
                          >
                            <td className="px-3 py-2.5 whitespace-nowrap">
                              <div className="flex items-center gap-2">
                                <input
                                  type="checkbox"
                                  aria-label={`Select ${row.description} ${row.number}/${row.cash_installments_count}`}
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
                                {investmentPeriodLabel ? (
                                  <span
                                    className={`text-xs font-medium ${isColoured ? "" : "text-foreground"}`}
                                  >
                                    {investmentPeriodLabel}
                                  </span>
                                ) : (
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
                                )}
                              </div>
                            </td>

                            <td className="px-3 py-2.5">
                              <div className="flex items-center gap-2">
                                <CashBankAccountBadge
                                  accountId={row.user_bank_account_id}
                                  accountName={row.user_bank_account_name}
                                  isColoured={isColoured}
                                  isPt={isPt}
                                />
                                <div className="flex min-w-0 flex-1 items-center justify-center gap-1.5">
                                  {row.line_items.length > 0 && (
                                    <CompositeBadgeCell
                                      lineItems={row.line_items}
                                      installmentsCount={row.cash_installments_count}
                                    />
                                  )}
                                  <SafeLink
                                    to={cashRowDescriptionHref(row)}
                                    title={row.comment ?? undefined}
                                    className="truncate font-medium underline underline-offset-3 hover:opacity-80"
                                  >
                                    {row.description}
                                  </SafeLink>
                                  {row.attachments_count > 0 && (
                                    <SafeLink
                                      to={`/cash/${row.cash_transaction_id}#attachments`}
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
                                  } ${row.cash_installments_count === 1 ? "opacity-40" : ""}`}
                                >
                                  {prettyInstallments}
                                </span>
                              </div>
                            </td>

                            <td className="px-3 py-2.5 text-center">
                              <CategoryPopoverCell categories={row.categories} />
                            </td>

                            <td className="px-3 py-2.5 text-center">
                              <EntityPopoverCell
                                entities={row.entities}
                                newTxBasePath="/cash/new"
                              />
                            </td>

                            <td
                              className={`px-3 py-2.5 text-right font-mono font-bold whitespace-nowrap ${
                                failedZeroed ? "line-through decoration-2 opacity-70" : ""
                              }`}
                              title={
                                row.cash_installments_count > 1
                                  ? formatCents(row.transaction_price, intlLocale)
                                  : undefined
                              }
                            >
                              {formatCents(row.price, intlLocale)}
                            </td>

                            <td className="px-3 py-2.5 text-right whitespace-nowrap">
                              <span
                                className={`inline-flex items-center rounded-sm border px-2 py-1 font-mono text-xs font-semibold leading-none ${
                                  row.balance < 0
                                    ? isColoured
                                      ? "border-red-900/50 bg-red-100 text-red-900"
                                      : "border-red-400/60 bg-red-500/10 text-red-700 dark:text-red-300"
                                    : isColoured
                                      ? "border-black/30 bg-white/90 text-black"
                                      : "border-border bg-background text-foreground"
                                }`}
                              >
                                {formatCents(row.balance, intlLocale)}
                              </span>
                            </td>

                            <td className="px-3 py-2.5 text-right">
                              <CashInstallmentRowActionsMenu
                                txId={row.cash_transaction_id}
                                description={row.description}
                                paid={row.paid}
                                canUnpay={row.investment_type_id === null}
                                canBeDestroyed={row.can_be_destroyed}
                                isPt={isPt}
                                onTogglePaid={() => {
                                  if (row.paid) {
                                    togglePaidMutation.mutate({
                                      txId: row.cash_transaction_id,
                                      instId: row.installment_id,
                                    });
                                  } else {
                                    setCheckedInstallmentIds([row.installment_id]);
                                    setPayFromSingleRow(true);
                                    setPayDate(currentDateTimeLocal());
                                    setPayAmountCents(row.price);
                                    setPayModalOpen(true);
                                  }
                                }}
                                onDelete={() => setDeleteTarget(row)}
                              />
                            </td>
                          </tr>
                        );
                      })}
                      {group.budgets.map((b) => (
                        <BudgetTableRowPair
                          key={`budget-${b.id}`}
                          budget={b}
                          intlLocale={intlLocale}
                          rowColorMode={rowColorMode}
                          onDelete={() => setDeleteBudgetTarget(b)}
                        />
                      ))}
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
            filterAccountId ? `/cash/new?user_bank_account_id=${filterAccountId}` : "/cash/new",
          )
        }
      />

      <CashAdvancedFilterModal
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

      <AllocationMutationModal
        open={allocationsOpen}
        ownerType="CashTransaction"
        ownerIds={checkedTxIds}
        selectedRowCount={checkedInstallmentIds.length}
        categories={categories}
        entities={entities}
        subscriptions={subscriptions}
        onAttachSubscription={(id) => bulkSubscribeMutation.mutateAsync(id)}
        bankAccounts={accounts}
        onTransferBankAccount={(id) => bulkTransferBankMutation.mutateAsync(id)}
        onClose={() => setAllocationsOpen(false)}
        onApplied={async () => {
          setCheckedInstallmentIds([]);
          await invalidateCashQueries();
        }}
      />

      <ModalDialog
        open={payModalOpen}
        title={isPt ? "Pagar selecionadas" : "Pay selected"}
        onClose={() => {
          setPayModalOpen(false);
          if (payFromSingleRow) {
            setPayFromSingleRow(false);
            setCheckedInstallmentIds([]);
          }
        }}
      >
        <form
          className="space-y-4 text-sm"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            bulkPayMultipleMutation.mutate();
          }}
        >
          {(() => {
            const isMultiPay = selectedRows.length > 1;
            return (
              <>
                <div className="space-y-1 rounded-md border border-border bg-muted/30 px-3 py-2 text-xs">
                  <div className="flex items-center justify-between">
                    <span className="font-semibold">
                      {isPt ? "Total selecionado" : "Selected total"}
                    </span>
                    <span className="font-mono font-bold">
                      {formatCents(selectedSumCents, intlLocale)}
                    </span>
                  </div>
                  {isMultiPay && (
                    <p className="text-muted-foreground">
                      {isPt
                        ? `${selectedRows.length} parcelas serão pagas integralmente. Apenas data e hora podem ser alteradas.`
                        : `${selectedRows.length} installments will be paid in full. Only date and time can be changed.`}
                    </p>
                  )}
                </div>

                <CurrencyInput
                  id="bulk-pay-amount"
                  label={t.amountLabel}
                  valueCents={isMultiPay ? selectedSumCents : payAmountCents}
                  onChangeCents={setPayAmountCents}
                  disabled={isMultiPay}
                  forceExpense={selectedSumCents < 0}
                  forceIncome={selectedSumCents > 0}
                />
              </>
            );
          })()}

          <DatetimePickerInput
            id="bulk-pay-date"
            label={isPt ? "Data de pagamento" : "Payment date"}
            value={payDate}
            onChange={setPayDate}
            showTime
            required
          />

          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="outline" onClick={() => setPayModalOpen(false)}>
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="submit" disabled={bulkPayMultipleMutation.isPending}>
              {isPt ? "Pagar" : "Pay"}
            </Button>
          </div>
        </form>
      </ModalDialog>

      <ModalDialog
        open={transferModalOpen}
        title={isPt ? "Transferir parcelas" : "Transfer installments"}
        onClose={() => setTransferModalOpen(false)}
      >
        <form
          className="space-y-4 text-sm"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            bulkTransferMultipleMutation.mutate();
          }}
        >
          <div className="space-y-1">
            <Label>{isPt ? "Mês de referência" : "Reference month"}</Label>
            <Select
              ariaLabel={isPt ? "Mês de referência" : "Reference month"}
              value={transferReferenceDate}
              onValueChange={setTransferReferenceDate}
              portal
              searchable={false}
              options={transferMonthOptions}
            />
          </div>

          <DatetimePickerInput
            id="bulk-transfer-date"
            label={t.dateLabel}
            value={transferDate}
            onChange={setTransferDate}
            showTime
            required
          />

          <div className="flex justify-end gap-2 pt-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setTransferModalOpen(false)}
            >
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="submit" disabled={bulkTransferMultipleMutation.isPending}>
              {isPt ? "Confirmar" : "Confirm"}
            </Button>
          </div>
        </form>
      </ModalDialog>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.description ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() =>
          deleteTarget &&
          deleteMutation.mutate({
            id: deleteTarget.cash_transaction_id,
            confirmHistory: deleteTarget.transaction_paid,
          })
        }
      />

      <ConfirmDeleteDialog
        open={deleteBudgetTarget !== null}
        targetName={deleteBudgetTarget?.description ?? null}
        pending={deleteBudgetMutation.isPending}
        onClose={() => setDeleteBudgetTarget(null)}
        onConfirm={() =>
          deleteBudgetTarget && deleteBudgetMutation.mutate(deleteBudgetTarget.id)
        }
      />
    </div>
  );
}
