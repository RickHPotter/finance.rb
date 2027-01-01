import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowDownLeft,
  ArrowLeft,
  ArrowUpRight,
  CheckCircle2,
  Eye,
  History,
  Pause,
  Pencil,
  Play,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type CSSProperties, type FormEvent } from "react";
import { BulkSelectionControls } from "@/components/BulkActionBar";
import {
  buildCategoryOptions,
  CategoryPopoverCell,
  EntityPopoverCell,
  resolveRowColorMode,
  rowColourStyle,
  useShiftKeyHeld,
} from "@/components/CardTransactionWidgets";
import { CurrencyInput } from "@/components/CurrencyInput";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { EntityAvatar } from "@/components/EntityAvatar";
import { AutoGrowTextarea, FormActionRow, OutdoorInput } from "@/components/FormPrimitives";
import { ModalDialog } from "@/components/ModalDialog";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { ShowDashboardShell, ShowSectionCard, ShowStatCard } from "@/components/ShowDashboard";
import { TransactionQuickJump, type QuickJumpField } from "@/components/transaction-form/TransactionQuickJump";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  attachSubscriptionTransactionsApi,
  bulkUpdateSubscriptionsApi,
  createCardTransactionApi,
  createCashTransactionApi,
  createSubscriptionApi,
  deleteCardTransactionApi,
  deleteCashTransactionApi,
  deleteSubscriptionApi,
  getSubscriptionDetail,
  listCategories,
  listEntities,
  listSubscriptions,
  listUserBankAccounts,
  listUserCards,
  transitionSubscriptionApi,
  updateCardTransactionApi,
  updateCashTransactionApi,
  updateSubscriptionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import { useIsMobile } from "@/lib/use-is-mobile";
import type { AttachedSubscriptionTxDto } from "@/types/generated/AttachedSubscriptionTxDto";
import type { SubscriptionDto } from "@/types/generated/SubscriptionDto";
import type { SubscriptionKind } from "@/types/generated/SubscriptionKind";
import type { SubscriptionLifecycleEvent } from "@/types/generated/SubscriptionLifecycleEvent";
import type { SubscriptionStatus } from "@/types/generated/SubscriptionStatus";

interface PendingSubscriptionTx {
  tempId: string;
  kind: "cash" | "card";
  date: string;
  referenceMonthYear: string;
  priceCents: number;
  userBankAccountId?: number | null;
  userCardId?: number;
  sourceLabel?: string;
}

function currentMonthYearIso(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

function addMonthsToMonthStr(ym: string, deltaMonths: number): string {
  const [yStr, mStr] = ym.split("-");
  const y = Number(yStr);
  const m = Number(mStr);
  if (!Number.isFinite(y) || !Number.isFinite(m)) return ym;
  const dt = new Date(Date.UTC(y, m - 1 + deltaMonths, 1));
  return `${dt.getUTCFullYear()}-${String(dt.getUTCMonth() + 1).padStart(2, "0")}`;
}

function clampDateToMonthStr(baseDate: string, targetYm: string): string {
  const [yStr, mStr] = targetYm.split("-");
  const y = Number(yStr);
  const m = Number(mStr);
  const dayRaw = Number(baseDate.split("-")[2]);
  if (!Number.isFinite(y) || !Number.isFinite(m)) return baseDate;
  const lastDay = new Date(Date.UTC(y, m, 0)).getUTCDate();
  const d = Math.max(1, Math.min(lastDay, Number.isFinite(dayRaw) ? dayRaw : 1));
  return `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
}

function generateOccurrenceSchedule(
  startYm: string,
  endYm: string,
  intervalMonths: number,
  startDate: string,
): Array<{ referenceMonthYear: string; date: string }> {
  if (!startYm || !endYm || startYm > endYm) return [];
  const step = Math.max(1, intervalMonths);
  const out: Array<{ referenceMonthYear: string; date: string }> = [];
  let cursor = startYm;
  for (let i = 0; i < 120 && cursor <= endYm; i += 1) {
    out.push({
      referenceMonthYear: cursor,
      date: clampDateToMonthStr(startDate, cursor),
    });
    cursor = addMonthsToMonthStr(cursor, step);
  }
  return out;
}

const ACTION_ICON_BTN =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

function subscriptionRowStyle(
  sub: SubscriptionDto,
  mode: "row_coloured" | "badges_only",
): CSSProperties | undefined {
  if (mode !== "row_coloured") return undefined;
  const fromChips = rowColourStyle(sub.categories ?? [], mode);
  if (fromChips) return fromChips;
  if (sub.main_category_colour) {
    return {
      backgroundColor: sub.main_category_colour,
      color: sub.main_category_text_colour || "#ffffff",
    };
  }
  return undefined;
}

function SubscriptionStatusBadge({
  status,
  isPt,
}: {
  status: string;
  isPt: boolean;
}) {
  const tone =
    status === "active"
      ? {
          pill: "border-emerald-300/80 bg-emerald-100/95 text-emerald-900 dark:border-emerald-700/60 dark:bg-emerald-950/85 dark:text-emerald-200",
          dot: "bg-emerald-500",
          label: isPt ? "Ativa" : "Active",
        }
      : status === "paused"
        ? {
            pill: "border-amber-300/80 bg-amber-100/95 text-amber-900 dark:border-amber-700/60 dark:bg-amber-950/85 dark:text-amber-200",
            dot: "bg-amber-500",
            label: isPt ? "Pausada" : "Paused",
          }
        : {
            pill: "border-slate-300/80 bg-slate-100/95 text-slate-700 dark:border-slate-600/60 dark:bg-slate-800/85 dark:text-slate-300",
            dot: "bg-slate-400",
            label: isPt ? "Finalizada" : "Finished",
          };

  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-semibold tracking-wide whitespace-nowrap ${tone.pill}`}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${tone.dot}`} aria-hidden="true" />
      <span>{tone.label}</span>
    </span>
  );
}

function SubscriptionKindBadge({
  kind,
  isPt,
}: {
  kind: string;
  isPt: boolean;
}) {
  const isIncome = kind === "income";
  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium whitespace-nowrap ${
        isIncome
          ? "border-teal-300/80 bg-teal-50/95 text-teal-800 dark:border-teal-700/60 dark:bg-teal-950/85 dark:text-teal-200"
          : "border-rose-300/80 bg-rose-50/95 text-rose-800 dark:border-rose-700/60 dark:bg-rose-950/85 dark:text-rose-200"
      }`}
    >
      {isIncome ? (
        <ArrowUpRight className="h-3 w-3 shrink-0" aria-hidden="true" />
      ) : (
        <ArrowDownLeft className="h-3 w-3 shrink-0" aria-hidden="true" />
      )}
      <span>{isIncome ? (isPt ? "Receita" : "Income") : isPt ? "Despesa" : "Expense"}</span>
    </span>
  );
}

export function SubscriptionsPage({
  view = "index",
  subscriptionId,
}: {
  view?: "index" | "new" | "show" | "edit";
  subscriptionId?: number;
} = {}) {
  const { locale, me } = useAuth();
  const isMobile = useIsMobile();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { notifyError, notifySuccess } = useNotifications();
  const rowColorMode = resolveRowColorMode(me?.preference?.row_color_mode);

  // #index filters & selection
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState("");
  const [filterCategoryIds, setFilterCategoryIds] = useState<string[]>([]);
  const [filterEntityIds, setFilterEntityIds] = useState<string[]>([]);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const lastAnchorIdRef = useRef<number | null>(null);
  const shiftPressedRef = useShiftKeyHeld();
  const [deleteTarget, setDeleteTarget] = useState<SubscriptionDto | null>(null);
  const [showDeleteOpen, setShowDeleteOpen] = useState(false);

  // #new / #edit form state
  const [description, setDescription] = useState("");
  const [comment, setComment] = useState("");
  const [kind, setKind] = useState<SubscriptionKind>("expense");
  const [status, setStatus] = useState<SubscriptionStatus>("active");
  const [mainCategoryId, setMainCategoryId] = useState("");
  const [formCategoryIds, setFormCategoryIds] = useState<string[]>([]);
  const [formEntityIds, setFormEntityIds] = useState<string[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);
  const subFormRef = useRef<HTMLFormElement | null>(null);

  // Attached & staged transaction modal state (#new / #edit)
  const [pendingTransactions, setPendingTransactions] = useState<PendingSubscriptionTx[]>([]);
  const [addTxModalOpen, setAddTxModalOpen] = useState(false);
  const [addTxKind, setAddTxKind] = useState<"cash" | "card">("cash");
  const [addTxIntervalMonths, setAddTxIntervalMonths] = useState(1);
  const [addTxStartMonthYear, setAddTxStartMonthYear] = useState(() => currentMonthYearIso());
  const [addTxEndMonthYear, setAddTxEndMonthYear] = useState(() => currentMonthYearIso());
  const [addTxBankId, setAddTxBankId] = useState("");
  const [addTxCardId, setAddTxCardId] = useState("");
  const [addTxDate, setAddTxDate] = useState(() => todayIsoDate());
  const [addTxPriceCents, setAddTxPriceCents] = useState(0);
  const [paidConfirmAction, setPaidConfirmAction] = useState<{
    mode: "edit" | "delete";
    tx: AttachedSubscriptionTxDto;
  } | null>(null);
  const [editingAttachedTx, setEditingAttachedTx] = useState<AttachedSubscriptionTxDto | null>(null);
  const [editTxDate, setEditTxDate] = useState(() => todayIsoDate());
  const [editTxPriceCents, setEditTxPriceCents] = useState(0);
  const [deletingAttachedTx, setDeletingAttachedTx] = useState<AttachedSubscriptionTxDto | null>(null);

  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });
  const bankAccountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
    enabled: view === "new" || view === "edit",
  });
  const userCardsQuery = useQuery({
    queryKey: ["user_cards"],
    queryFn: listUserCards,
    enabled: view === "new" || view === "edit",
  });

  const detailQuery = useQuery({
    queryKey: ["subscription-detail", subscriptionId],
    queryFn: () => getSubscriptionDetail(subscriptionId!),
    enabled: (view === "show" || view === "edit") && subscriptionId !== undefined,
  });

  useEffect(() => {
    const sub = detailQuery.data?.subscription;
    if (!sub || view !== "edit") return;
    setDescription(sub.description);
    setComment(sub.comment ?? "");
    setKind(sub.subscription_kind as SubscriptionKind);
    setStatus(sub.status as SubscriptionStatus);
    setMainCategoryId(String(sub.main_category_id));
    setFormCategoryIds(sub.category_ids.map(String));
    setFormEntityIds(sub.entity_ids.map(String));
  }, [detailQuery.data, view]);

  const subsQuery = useQuery({
    queryKey: [
      "subscriptions",
      search,
      statusFilter,
      filterCategoryIds,
      filterEntityIds,
    ],
    enabled: view === "index",
    queryFn: () =>
      listSubscriptions({
        status: statusFilter || undefined,
        search: search.trim() || undefined,
        category_ids: filterCategoryIds.map(Number).filter((n) => Number.isFinite(n)),
        entity_ids: filterEntityIds.map(Number).filter((n) => Number.isFinite(n)),
      }),
  });

  const categories = Array.isArray(categoriesQuery.data?.categories)
    ? categoriesQuery.data.categories
    : [];
  const entities = Array.isArray(entitiesQuery.data?.entities)
    ? entitiesQuery.data.entities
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

  const { mainCategoryOptions, mainCategoryKindById } = useMemo(() => {
    const familyNames = new Set(["SUBSCRIPTION", "SALARY", "SALARIO", "OTHER", "OTHER INCOME"]);
    const incomeFamilies = new Set(["SALARY", "SALARIO", "OTHER INCOME"]);
    const roots = categories.filter(
      (c) => c.parent_category_id === null && familyNames.has(c.category_name.toUpperCase()),
    );
    const kindMap = new Map<string, SubscriptionKind>();
    const opts: SelectOption[] = [];

    for (const root of roots) {
      const k: SubscriptionKind = incomeFamilies.has(root.category_name.toUpperCase())
        ? "income"
        : "expense";
      const kindLabel = k === "income" ? (isPt ? "Receita" : "Income") : isPt ? "Despesa" : "Expense";
      const rootLabel = `${translateCategoryName(root.category_name, root.built_in, locale)} (${kindLabel})`;
      opts.push({ value: String(root.id), label: rootLabel });
      kindMap.set(String(root.id), k);

      const children = categories
        .filter((c) => c.parent_category_id === root.id)
        .sort((a, b) => a.category_name.localeCompare(b.category_name));
      for (const child of children) {
        opts.push({
          value: String(child.id),
          label: `${rootLabel} → ${translateCategoryName(child.category_name, child.built_in, locale)}`,
        });
        kindMap.set(String(child.id), k);
      }
    }

    if (opts.length === 0) {
      return { mainCategoryOptions: categoryOptions, mainCategoryKindById: kindMap };
    }
    return { mainCategoryOptions: opts, mainCategoryKindById: kindMap };
  }, [categories, categoryOptions, isPt, locale]);

  useEffect(() => {
    if (view !== "new" || mainCategoryId) return;
    const defaultSubRoot = categories.find(
      (c) => c.parent_category_id === null && c.category_name.toUpperCase() === "SUBSCRIPTION",
    );
    if (defaultSubRoot) {
      setMainCategoryId(String(defaultSubRoot.id));
      setKind("expense");
    }
  }, [categories, mainCategoryId, view]);

  const subscriptions = Array.isArray(subsQuery.data?.subscriptions)
    ? subsQuery.data.subscriptions
    : [];

  const onErr = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic;
    setErrorText(msg);
    notifyError(msg);
  };

  const invalidateSubQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["subscriptions"] });
    if (subscriptionId !== undefined) {
      await queryClient.invalidateQueries({ queryKey: ["subscription-detail", subscriptionId] });
    }
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const parsedCats = formCategoryIds.map(Number).filter((n) => Number.isFinite(n));
      const parsedEnts = formEntityIds.map(Number).filter((n) => Number.isFinite(n));
      const mainCatNum = mainCategoryId ? Number(mainCategoryId) : undefined;
      let targetSub: SubscriptionDto;
      if (view === "edit" && subscriptionId !== undefined) {
        targetSub = await updateSubscriptionApi(subscriptionId, {
          description: description.trim(),
          comment: comment.trim() || null,
          main_category_id: mainCatNum,
          category_ids: parsedCats,
          entity_ids: parsedEnts,
        });
        const prevStatus = detailQuery.data?.subscription.status;
        if (prevStatus && status !== prevStatus) {
          const event: SubscriptionLifecycleEvent =
            status === "paused" ? "pause" : status === "finished" ? "finish" : "resume";
          targetSub = await transitionSubscriptionApi(subscriptionId, { event });
        }
      } else {
        targetSub = await createSubscriptionApi({
          description: description.trim(),
          comment: comment.trim() || undefined,
          subscription_kind: kind,
          status,
          main_category_id: mainCatNum,
          category_ids: parsedCats,
          entity_ids: parsedEnts,
        });
      }

      if (pendingTransactions.length > 0) {
        const txDesc = description.trim() || targetSub.description || "Subscription";
        const attachTargets: Array<{ transactable_type: string; transactable_id: number }> = [];
        for (const staged of [...pendingTransactions].reverse()) {
          if (staged.kind === "card" && staged.userCardId) {
            const created = await createCardTransactionApi({
              user_card_id: staged.userCardId,
              description: txDesc,
              date: staged.date,
              reference_month_year: staged.referenceMonthYear,
              price: staged.priceCents,
              category_ids: parsedCats,
              entity_ids: parsedEnts,
            });
            attachTargets.push({
              transactable_type: "CardTransaction",
              transactable_id: created.transaction.id,
            });
          } else {
            const created = await createCashTransactionApi({
              description: txDesc,
              date: staged.date,
              reference_month_year: staged.referenceMonthYear,
              price: staged.priceCents,
              user_bank_account_id: staged.userBankAccountId ?? null,
              category_ids: parsedCats,
              entity_ids: parsedEnts,
            });
            attachTargets.push({
              transactable_type: "CashTransaction",
              transactable_id: created.transaction.id,
            });
          }
        }
        if (attachTargets.length > 0) {
          await attachSubscriptionTransactionsApi(targetSub.id, { transactions: attachTargets });
        }
      }
      return targetSub;
    },
    onSuccess: async () => {
      setErrorText(null);
      setPendingTransactions([]);
      notifySuccess(
        view === "edit"
          ? isPt
            ? "Assinatura atualizada."
            : "Subscription updated."
          : isPt
            ? "Assinatura criada."
            : "Subscription created.",
      );
      await invalidateSubQueries();
      navigate("/subscriptions");
    },
    onError: onErr,
  });

  const updateAttachedTxMutation = useMutation({
    mutationFn: async () => {
      if (!editingAttachedTx) throw new Error("Missing transaction");
      const normalizedDate = editTxDate.split("T")[0] || editTxDate;
      if (editingAttachedTx.transactable_type === "CardTransaction") {
        return updateCardTransactionApi(editingAttachedTx.transactable_id, {
          date: normalizedDate,
          price: editTxPriceCents,
        });
      }
      return updateCashTransactionApi(editingAttachedTx.transactable_id, {
        date: normalizedDate,
        price: editTxPriceCents,
        historical_correction_confirmation: editingAttachedTx.paid,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      setEditingAttachedTx(null);
      notifySuccess(isPt ? "Transação atualizada." : "Transaction updated.");
      await invalidateSubQueries();
    },
    onError: onErr,
  });

  const deleteAttachedTxMutation = useMutation({
    mutationFn: async (tx: AttachedSubscriptionTxDto) => {
      if (tx.transactable_type === "CardTransaction") {
        return deleteCardTransactionApi(tx.transactable_id);
      }
      return deleteCashTransactionApi(tx.transactable_id, tx.paid);
    },
    onSuccess: async () => {
      setErrorText(null);
      setDeletingAttachedTx(null);
      setPaidConfirmAction(null);
      notifySuccess(isPt ? "Transação excluída." : "Transaction deleted.");
      await invalidateSubQueries();
    },
    onError: onErr,
  });

  const transitionMutation = useMutation({
    mutationFn: (p: { id: number; event: SubscriptionLifecycleEvent }) =>
      transitionSubscriptionApi(p.id, { event: p.event }),
    onSuccess: async (_data, vars) => {
      const msg =
        vars.event === "pause"
          ? isPt
            ? "Assinatura pausada."
            : "Subscription paused."
          : vars.event === "resume"
            ? isPt
              ? "Assinatura retomada."
              : "Subscription resumed."
            : isPt
              ? "Assinatura finalizada."
              : "Subscription finished.";
      notifySuccess(msg);
      await invalidateSubQueries();
    },
    onError: onErr,
  });

  const bulkTransitionMutation = useMutation({
    mutationFn: (actionValue: "pause" | "resume" | "finish") =>
      bulkUpdateSubscriptionsApi({
        ids: selectedIds,
        action: "status",
        value: actionValue,
      }),
    onSuccess: async (res) => {
      setSelectedIds([]);
      notifySuccess(
        isPt
          ? `${res.updated_count} assinatura(s) atualizada(s).`
          : `Updated ${res.updated_count} subscription(s).`,
      );
      await invalidateSubQueries();
    },
    onError: onErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteSubscriptionApi(id),
    onSuccess: async () => {
      setDeleteTarget(null);
      setShowDeleteOpen(false);
      notifySuccess(isPt ? "Assinatura excluída." : "Subscription deleted.");
      await invalidateSubQueries();
      if (view === "show" || view === "edit") {
        navigate("/subscriptions");
      }
    },
    onError: onErr,
  });

  const toggleCheckedRow = (id: number, checked: boolean, shiftHeld: boolean) => {
    const currentIdx = subscriptions.findIndex((s) => s.id === id);
    const anchorIdx =
      lastAnchorIdRef.current !== null
        ? subscriptions.findIndex((s) => s.id === lastAnchorIdRef.current)
        : -1;

    if ((shiftHeld || shiftPressedRef.current) && currentIdx !== -1 && anchorIdx !== -1) {
      const start = Math.min(anchorIdx, currentIdx);
      const end = Math.max(anchorIdx, currentIdx);
      const rangeIds = subscriptions.slice(start, end + 1).map((s) => s.id);
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const item of rangeIds) {
          if (checked) next.add(item);
          else next.delete(item);
        }
        return Array.from(next);
      });
    } else {
      setSelectedIds((prev) =>
        checked ? (prev.includes(id) ? prev : [...prev, id]) : prev.filter((x) => x !== id),
      );
    }
    lastAnchorIdRef.current = id;
  };

  // --- Dedicated #new / #edit view ---
  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const attachedTransactions = [...(detailQuery.data?.attached_transactions ?? [])].sort(
      (a, b) => {
        const keyA = `${a.reference_month_year || a.date.slice(0, 7)}-${a.date.slice(0, 10)}-${String(a.transactable_id).padStart(10, "0")}`;
        const keyB = `${b.reference_month_year || b.date.slice(0, 7)}-${b.date.slice(0, 10)}-${String(b.transactable_id).padStart(10, "0")}`;
        return keyB.localeCompare(keyA);
      },
    );
    const totalAttachedCents =
      detailQuery.data?.subscription.price ??
      attachedTransactions.reduce((sum, tx) => sum + tx.price, 0);
    const bankAccounts = Array.isArray(bankAccountsQuery.data) ? bankAccountsQuery.data : [];
    const userCards = Array.isArray(userCardsQuery.data) ? userCardsQuery.data : [];
    const bankOptions: SelectOption[] = bankAccounts.map((b) => ({
      value: String(b.id),
      label: b.name ?? b.bank_name ?? `#${b.id}`,
    }));
    const cardOptions: SelectOption[] = userCards.map((c) => ({
      value: String(c.id),
      label: c.name,
    }));

    const focusTriggerButton = (id: string) => {
      const el = document.getElementById(id);
      if (el instanceof HTMLElement) {
        if (document.activeElement === el) {
          el.click();
        } else {
          el.focus();
        }
      }
    };

    const quickJumpFields: QuickJumpField[] = [
      {
        key: "1",
        label: t.descriptionLabel,
        targetId: "sub-desc",
        focus: () => document.getElementById("sub-desc")?.focus(),
      },
      {
        key: "2",
        label: isPt ? "Comentário" : "Comment",
        targetId: "sub-comment",
        focus: () => document.getElementById("sub-comment")?.focus(),
      },
      {
        key: "3",
        label: isPt ? "Categoria Principal" : "Main Category",
        targetId: "sub-main-cat",
        focus: () => focusTriggerButton("sub-main-cat"),
      },
      {
        key: "4",
        label: t.subCategories,
        targetId: "sub-categories",
        focus: () => focusTriggerButton("sub-categories"),
      },
      {
        key: "5",
        label: t.subEntities,
        targetId: "sub-entities",
        focus: () => focusTriggerButton("sub-entities"),
      },
      {
        key: "6",
        label: "Status",
        targetId: "sub-status",
        focus: () => focusTriggerButton("sub-status"),
      },
    ];

    const openNextAttachedModal = () => {
      const latestPending = pendingTransactions[0];
      const latestAttached = attachedTransactions[0];
      const latestDate = latestPending?.date ?? latestAttached?.date;
      const latestKind = latestPending
        ? latestPending.kind
        : latestAttached?.transactable_type === "CardTransaction"
          ? "card"
          : "cash";
      const latestPrice = latestPending?.priceCents ?? latestAttached?.price;
      const baseMonth = latestPending?.referenceMonthYear ?? (latestDate ? latestDate.slice(0, 7) : currentMonthYearIso());
      const nextMonth = addMonthsToMonthStr(baseMonth, addTxIntervalMonths);
      const nextDate = latestDate ? clampDateToMonthStr(latestDate.split("T")[0], nextMonth) : todayIsoDate();

      const preferredBankId = me?.preference?.default_cash_transaction_user_bank_account_id;
      const defaultBankValue =
        (preferredBankId && bankOptions.some((b) => b.value === String(preferredBankId))
          ? String(preferredBankId)
          : undefined) ||
        bankOptions[0]?.value ||
        "";

      setAddTxKind(kind === "income" ? "cash" : latestKind);
      setAddTxStartMonthYear(nextMonth);
      setAddTxEndMonthYear(nextMonth);
      setAddTxDate(nextDate);
      setAddTxPriceCents(latestPrice ?? (kind === "income" ? 10000 : -10000));
      setAddTxBankId((prev) => prev || defaultBankValue);
      setAddTxCardId((prev) => prev || cardOptions[0]?.value || "");
      setAddTxModalOpen(true);
    };

    const openNewAttachedModal = () => {
      const nowYm = currentMonthYearIso();
      const preferredBankId = me?.preference?.default_cash_transaction_user_bank_account_id;
      const defaultBankValue =
        (preferredBankId && bankOptions.some((b) => b.value === String(preferredBankId))
          ? String(preferredBankId)
          : undefined) ||
        bankOptions[0]?.value ||
        "";

      setAddTxKind("cash");
      setAddTxIntervalMonths(1);
      setAddTxStartMonthYear(nowYm);
      setAddTxEndMonthYear(nowYm);
      setAddTxDate(todayIsoDate());
      setAddTxPriceCents(kind === "income" ? 10000 : -10000);
      setAddTxBankId((prev) => prev || defaultBankValue);
      setAddTxCardId((prev) => prev || cardOptions[0]?.value || "");
      setAddTxModalOpen(true);
    };

    const generatedOccurrences = generateOccurrenceSchedule(
      addTxStartMonthYear,
      addTxEndMonthYear,
      addTxIntervalMonths,
      addTxDate.split("T")[0] || todayIsoDate(),
    );
    const computedEndDate =
      generatedOccurrences.length > 0
        ? generatedOccurrences[generatedOccurrences.length - 1].date
        : addTxDate.split("T")[0] || todayIsoDate();

    const handleConfirmStageTransactions = () => {
      if (generatedOccurrences.length === 0) return;
      if (addTxKind === "card" && !addTxCardId) return;
      const sourceLabel =
        addTxKind === "card"
          ? cardOptions.find((c) => c.value === addTxCardId)?.label
          : bankOptions.find((b) => b.value === addTxBankId)?.label;
      const stagedBatch: PendingSubscriptionTx[] = [...generatedOccurrences]
        .reverse()
        .map((occ, idx) => ({
          tempId: `${Date.now()}-${idx}-${occ.referenceMonthYear}`,
          kind: addTxKind,
          date: occ.date,
          referenceMonthYear: occ.referenceMonthYear,
          priceCents: addTxPriceCents,
          userBankAccountId: addTxKind === "cash" && addTxBankId ? Number(addTxBankId) : null,
          userCardId: addTxKind === "card" && addTxCardId ? Number(addTxCardId) : undefined,
          sourceLabel,
        }));
      setPendingTransactions((prev) =>
        [...stagedBatch, ...prev].sort((a, b) =>
          `${b.referenceMonthYear}-${b.date}`.localeCompare(`${a.referenceMonthYear}-${a.date}`),
        ),
      );
      setAddTxModalOpen(false);
    };

    const totalTransactionsCount = attachedTransactions.length + pendingTransactions.length;
    const totalPendingCents = pendingTransactions.reduce((sum, tx) => sum + tx.priceCents, 0);
    const combinedTotalCents = totalAttachedCents + totalPendingCents;

    return (
      <FormScreenShell
        mode={isEdit ? "edit" : "new"}
        backTo="/subscriptions"
        errorText={errorText}
      >
        <form
          ref={subFormRef}
          className="space-y-4"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (!description.trim()) return;
            saveMutation.mutate();
          }}
        >
          <OutdoorInput
            id="sub-desc"
            aria-label={t.descriptionLabel}
            placeholder={t.descriptionLabel}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            autoFocus
            required
          />

          <AutoGrowTextarea
            id="sub-comment"
            aria-label={isPt ? "Comentário" : "Comment"}
            placeholder={isPt ? "Comentário..." : "Comment..."}
            value={comment}
            onChange={(e) => setComment(e.target.value)}
          />

          <div className="grid items-end gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <div className="space-y-1">
              <Label htmlFor="sub-main-cat">
                {isPt ? "Categoria Principal" : "Main Category"}
              </Label>
              <Select
                id="sub-main-cat"
                ariaLabel={isPt ? "Categoria Principal" : "Main Category"}
                value={mainCategoryId}
                onValueChange={(nextId) => {
                  setMainCategoryId(nextId);
                  const mappedKind = mainCategoryKindById.get(nextId);
                  if (mappedKind) setKind(mappedKind);
                }}
                options={[
                  { value: "", label: isPt ? "Automático" : "Auto" },
                  ...mainCategoryOptions,
                ]}
                searchable
                portal
                triggerClassName="rounded-sm"
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-categories">{t.subCategories}</Label>
              <MultiSelect
                id="sub-categories"
                ariaLabel={t.subCategories}
                placeholder={isPt ? "Categorias..." : "Categories..."}
                values={formCategoryIds}
                onValuesChange={setFormCategoryIds}
                options={categoryOptions}
                searchable
                triggerClassName="rounded-sm"
                selectAllLabel={t.allMonths}
                searchPlaceholder={t.searchPlaceholder}
                emptyText={isPt ? "Sem opções" : "No options"}
                selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-entities">{t.subEntities}</Label>
              <MultiSelect
                id="sub-entities"
                ariaLabel={t.subEntities}
                placeholder={isPt ? "Entidades..." : "Entities..."}
                values={formEntityIds}
                onValuesChange={setFormEntityIds}
                options={entityOptions}
                searchable
                triggerClassName="rounded-sm"
                selectAllLabel={t.allMonths}
                searchPlaceholder={t.searchPlaceholder}
                emptyText={isPt ? "Sem opções" : "No options"}
                selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-status">Status</Label>
              <Select
                id="sub-status"
                ariaLabel="Status"
                searchable={false}
                portal
                value={status}
                onValueChange={(v) => setStatus(v as SubscriptionStatus)}
                triggerClassName="rounded-sm"
                options={[
                  { value: "active", label: isPt ? "Ativa" : "Active" },
                  { value: "paused", label: isPt ? "Pausada" : "Paused" },
                  { value: "finished", label: isPt ? "Finalizada" : "Finished" },
                ]}
              />
            </div>
          </div>

          <section id="subscription_transactions" className="space-y-3 pt-2">
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
              <div className="flex flex-wrap items-center gap-2.5">
                <h3 className="text-base font-bold tracking-wide text-foreground uppercase">
                  {isPt ? "TRANSAÇÕES" : "TRANSACTIONS"}
                </h3>
                <span className="rounded-full bg-muted px-2.5 py-0.5 font-mono text-xs font-semibold text-muted-foreground">
                  {totalTransactionsCount}
                </span>
                <span className="rounded-full bg-muted px-2.5 py-0.5 font-mono text-xs font-semibold text-foreground">
                  {formatCents(combinedTotalCents, intlLocale)}
                </span>
              </div>

              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  className="rounded-sm bg-emerald-600 text-white hover:bg-emerald-700"
                  disabled={totalTransactionsCount === 0}
                  onClick={openNextAttachedModal}
                >
                  {isPt ? "Próxima" : "Next"}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  className="rounded-sm bg-blue-600 text-white hover:bg-blue-700"
                  onClick={openNewAttachedModal}
                >
                  <Plus className="mr-1 h-4 w-4" />
                  {isPt ? "Nova" : "New"}
                </Button>
              </div>
            </div>

            <div className="min-h-44 max-h-60 space-y-2 overflow-y-auto rounded-sm border border-border bg-card p-3 shadow-inner">
              {totalTransactionsCount === 0 ? (
                <p className="py-10 text-center text-xs text-muted-foreground">
                  {isPt
                    ? "Nenhuma transação vinculada. Clique em Nova para adicionar."
                    : "No transactions yet. Click New to add one or more."}
                </p>
              ) : (
                <>
                  {pendingTransactions.map((tx) => (
                    <div
                      key={tx.tempId}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-sky-300/80 bg-sky-50/50 px-3 py-2 text-sm dark:border-sky-800/70 dark:bg-sky-950/30"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="rounded-sm border border-border bg-muted px-1.5 py-0.5 text-[10px] font-semibold uppercase">
                          {tx.kind === "card"
                            ? isPt
                              ? "Cartão"
                              : "Card"
                            : isPt
                              ? "Dinheiro"
                              : "Cash"}
                        </span>
                        <span className="truncate font-semibold text-foreground">
                          {description.trim() || (isPt ? "Nova transação" : "New transaction")}
                        </span>
                        {tx.sourceLabel && (
                          <span className="text-xs text-muted-foreground">({tx.sourceLabel})</span>
                        )}
                        <span className="font-mono text-xs text-muted-foreground">
                          {formatShorterDate(tx.date, intlLocale)}
                        </span>
                        <span className="rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-[10px] font-semibold text-muted-foreground">
                          {tx.referenceMonthYear}
                        </span>
                      </div>
                      <div className="flex items-center gap-2">
                        <span className="rounded-sm bg-sky-100 px-1.5 py-0.5 text-[10px] font-semibold text-sky-800 dark:bg-sky-950/70 dark:text-sky-200">
                          {isPt ? "Pendente salvar" : "Staged"}
                        </span>
                        <span className="font-mono text-xs font-bold tabular-nums">
                          {formatCents(tx.priceCents, intlLocale)}
                        </span>
                        <button
                          type="button"
                          aria-label={isPt ? "Remover transação" : "Remove staged transaction"}
                          className="rounded-sm p-0.5 text-muted-foreground hover:bg-muted hover:text-foreground"
                          onClick={() =>
                            setPendingTransactions((prev) =>
                              prev.filter((item) => item.tempId !== tx.tempId),
                            )
                          }
                        >
                          <X className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                  {attachedTransactions.map((tx) => {
                  const isCard = tx.transactable_type === "CardTransaction";
                  const txPath = isCard
                    ? `/card-transactions/${tx.transactable_id}/edit`
                    : `/cash/${tx.transactable_id}/edit`;
                  return (
                    <div
                      key={`${tx.transactable_type}-${tx.transactable_id}`}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-border/70 bg-background px-3 py-2 text-sm"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="rounded-sm border border-border bg-muted px-1.5 py-0.5 text-[10px] font-semibold uppercase">
                          {isCard ? (isPt ? "Cartão" : "Card") : isPt ? "Dinheiro" : "Cash"}
                        </span>
                        <SafeLink
                          to={txPath}
                          className="truncate font-semibold text-foreground hover:underline"
                        >
                          {tx.description}
                        </SafeLink>
                        <span className="font-mono text-xs text-muted-foreground">
                          {formatShorterDate(tx.date, intlLocale)}
                        </span>
                        <span className="rounded-sm border border-border bg-muted/40 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-muted-foreground">
                          {tx.reference_month_year || tx.date.slice(0, 7)}
                        </span>
                      </div>
                      <div className="flex items-center gap-2">
                        <span
                          className={`rounded-sm px-1.5 py-0.5 text-[10px] font-semibold ${
                            tx.paid
                              ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300"
                              : "bg-rose-100 text-rose-800 dark:bg-rose-950/60 dark:text-rose-300"
                          }`}
                        >
                          {tx.paid ? (isPt ? "Pago" : "Paid") : isPt ? "Pendente" : "Unpaid"}
                        </span>
                        <span className="font-mono text-xs font-bold tabular-nums">
                          {formatCents(tx.price, intlLocale)}
                        </span>
                        <button
                          type="button"
                          aria-label={
                            isPt ? `Editar ${tx.description}` : `Edit ${tx.description}`
                          }
                          title={
                            isCard && tx.paid
                              ? isPt
                                ? "Fatura já paga — não é possível editar ou excluir"
                                : "Invoice already paid — cannot edit or delete"
                              : isPt
                                ? "Editar transação"
                                : "Edit transaction"
                          }
                          disabled={isCard && tx.paid}
                          className={`${ACTION_ICON_BTN} disabled:cursor-not-allowed disabled:opacity-40`}
                          onClick={() => {
                            if (isCard && tx.paid) return;
                            if (tx.paid) {
                              setPaidConfirmAction({ mode: "edit", tx });
                              return;
                            }
                            setEditTxDate(tx.date.slice(0, 10));
                            setEditTxPriceCents(tx.price);
                            setEditingAttachedTx(tx);
                          }}
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          aria-label={
                            isPt ? `Excluir ${tx.description}` : `Delete ${tx.description}`
                          }
                          title={
                            isCard && tx.paid
                              ? isPt
                                ? "Fatura já paga — não é possível editar ou excluir"
                                : "Invoice already paid — cannot edit or delete"
                              : isPt
                                ? "Excluir transação"
                                : "Delete transaction"
                          }
                          disabled={isCard && tx.paid}
                          className={`${ACTION_ICON_BTN} text-destructive hover:bg-destructive/10 disabled:cursor-not-allowed disabled:opacity-40`}
                          onClick={() => {
                            if (isCard && tx.paid) return;
                            if (tx.paid) {
                              setPaidConfirmAction({ mode: "delete", tx });
                              return;
                            }
                            setDeletingAttachedTx(tx);
                          }}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
                </>
              )}
            </div>
          </section>

          <FormActionRow
            submitting={saveMutation.isPending}
            deleting={deleteMutation.isPending}
            submitLabel={isEdit ? t.saveChanges : t.newSubscription}
            onDelete={
              isEdit && (detailQuery.data?.subscription.can_be_destroyed ?? true)
                ? () => setShowDeleteOpen(true)
                : undefined
            }
          />
        </form>

        <TransactionQuickJump formRef={subFormRef} fields={quickJumpFields} />

        <ModalDialog
          open={addTxModalOpen}
          title={isPt ? "Nova Transação da Assinatura" : "New Subscription Transaction"}
          onClose={() => setAddTxModalOpen(false)}
          maxWidthClass="max-w-lg"
        >
          <div className="grid grid-cols-1 gap-3 py-1 sm:grid-cols-2">
            <div className="space-y-1 sm:col-span-2">
              <Label htmlFor="sub-add-tx-kind">{isPt ? "Tipo" : "Type"}</Label>
              <Select
                id="sub-add-tx-kind"
                ariaLabel={isPt ? "Tipo" : "Type"}
                searchable={false}
                value={addTxKind}
                onValueChange={(v) => setAddTxKind(v as "cash" | "card")}
                triggerClassName="rounded-sm"
                options={[
                  { value: "cash", label: isPt ? "Dinheiro" : "Cash" },
                  ...(kind === "income"
                    ? []
                    : [{ value: "card", label: isPt ? "Cartão" : "Card" }]),
                ]}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-add-tx-interval">
                {isPt ? "Intervalo" : "Interval"}
              </Label>
              <Select
                id="sub-add-tx-interval"
                ariaLabel={isPt ? "Intervalo" : "Interval"}
                searchable={false}
                value={String(addTxIntervalMonths)}
                onValueChange={(v) => setAddTxIntervalMonths(Number(v) || 1)}
                triggerClassName="rounded-sm"
                options={[
                  { value: "1", label: isPt ? "Mensal" : "Monthly" },
                  { value: "2", label: isPt ? "A cada 2 meses" : "Every 2 months" },
                  { value: "3", label: isPt ? "A cada 3 meses" : "Every 3 months" },
                  { value: "6", label: isPt ? "A cada 6 meses" : "Every 6 months" },
                  { value: "12", label: isPt ? "Anual" : "Yearly" },
                  { value: "24", label: isPt ? "A cada 2 anos" : "Every 2 years" },
                ]}
              />
            </div>

            <div>
              <CurrencyInput
                id="sub-add-tx-price"
                label={t.amountLabel}
                compactSign
                valueCents={addTxPriceCents}
                onChangeCents={setAddTxPriceCents}
                inputClassName="rounded-sm"
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-add-tx-start-my">
                {isPt ? "Mês/Ano Inicial (Ref.)" : "Start Reference Month/Year"}
              </Label>
              <Input
                id="sub-add-tx-start-my"
                type="month"
                className="rounded-sm font-mono"
                value={addTxStartMonthYear}
                onChange={(e) => {
                  const next = e.target.value;
                  setAddTxStartMonthYear(next);
                  if (next && addTxEndMonthYear < next) {
                    setAddTxEndMonthYear(next);
                  }
                }}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-add-tx-end-my">
                {isPt ? "Mês/Ano Final (Ref.)" : "End Reference Month/Year"}
              </Label>
              <Input
                id="sub-add-tx-end-my"
                type="month"
                className="rounded-sm font-mono"
                value={addTxEndMonthYear}
                min={addTxStartMonthYear}
                onChange={(e) => setAddTxEndMonthYear(e.target.value)}
              />
            </div>

            <div>
              <DatetimePickerInput
                id="sub-add-tx-date"
                label={isPt ? "Data Inicial" : "Start Date"}
                showTime={false}
                value={addTxDate}
                onChange={(next) => {
                  setAddTxDate(next);
                  const ym = next.slice(0, 7);
                  if (/^\d{4}-\d{2}$/.test(ym)) {
                    setAddTxStartMonthYear(ym);
                    if (addTxEndMonthYear < ym) {
                      setAddTxEndMonthYear(ym);
                    }
                  }
                }}
              />
            </div>

            <div className="space-y-1">
              <Label htmlFor="sub-add-tx-end-date">
                {isPt ? "Data Final" : "End Date"}
              </Label>
              <Input
                id="sub-add-tx-end-date"
                type="date"
                className="rounded-sm font-mono"
                value={computedEndDate}
                disabled
              />
            </div>

            {addTxKind === "card" ? (
              <div className="space-y-1 sm:col-span-2">
                <Label htmlFor="sub-add-tx-card">{t.cardLabel}</Label>
                <Select
                  id="sub-add-tx-card"
                  ariaLabel={t.cardLabel}
                  value={addTxCardId}
                  onValueChange={setAddTxCardId}
                  options={cardOptions}
                  searchable
                  triggerClassName="rounded-sm"
                />
              </div>
            ) : (
              <div className="space-y-1 sm:col-span-2">
                <Label htmlFor="sub-add-tx-bank">{t.bankAccountLabel}</Label>
                <Select
                  id="sub-add-tx-bank"
                  ariaLabel={t.bankAccountLabel}
                  value={addTxBankId}
                  onValueChange={setAddTxBankId}
                  options={[
                    { value: "", label: isPt ? "Nenhuma" : "None" },
                    ...bankOptions,
                  ]}
                  searchable
                  triggerClassName="rounded-sm"
                />
              </div>
            )}

            <div className="rounded-sm border border-border/70 bg-muted/30 px-3 py-2 text-xs text-muted-foreground sm:col-span-2">
              {isPt
                ? `${generatedOccurrences.length} ocorrência(s) serão adicionadas.`
                : `${generatedOccurrences.length} occurrence(s) will be added.`}
            </div>
          </div>
          <div className="mt-4 flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setAddTxModalOpen(false)}
            >
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button
              type="button"
              disabled={
                generatedOccurrences.length === 0 ||
                (addTxKind === "card" && !addTxCardId)
              }
              onClick={handleConfirmStageTransactions}
            >
              {isPt ? "Confirmar" : "Confirm"}
            </Button>
          </div>
        </ModalDialog>

        <ConfirmDeleteDialog
          open={isEdit && showDeleteOpen}
          targetName={detailQuery.data?.subscription.description ?? `#${subscriptionId}`}
          pending={deleteMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() => subscriptionId !== undefined && deleteMutation.mutate(subscriptionId)}
        />

        <ModalDialog
          open={paidConfirmAction !== null}
          title={
            paidConfirmAction?.mode === "delete"
              ? isPt
                ? "Confirmar exclusão de transação paga"
                : "Confirm deleting paid transaction"
              : isPt
                ? "Confirmar edição de transação paga"
                : "Confirm editing paid transaction"
          }
          onClose={() => setPaidConfirmAction(null)}
          maxWidthClass="max-w-md"
        >
          <p className="text-sm text-muted-foreground">
            {isPt
              ? "Esta transação já está marcada como paga. Deseja realmente continuar com esta alteração?"
              : "This transaction is already marked as paid. Are you sure you want to continue?"}
          </p>
          <div className="mt-4 flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setPaidConfirmAction(null)}
            >
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button
              type="button"
              variant={paidConfirmAction?.mode === "delete" ? "destructive" : "default"}
              disabled={deleteAttachedTxMutation.isPending}
              onClick={() => {
                if (!paidConfirmAction) return;
                const { mode, tx } = paidConfirmAction;
                if (mode === "delete") {
                  deleteAttachedTxMutation.mutate(tx);
                } else {
                  setPaidConfirmAction(null);
                  setEditTxDate(tx.date.slice(0, 10));
                  setEditTxPriceCents(tx.price);
                  setEditingAttachedTx(tx);
                }
              }}
            >
              {isPt ? "Confirmar" : "Confirm"}
            </Button>
          </div>
        </ModalDialog>

        <ModalDialog
          open={editingAttachedTx !== null}
          title={
            isPt
              ? `Editar Transação: ${editingAttachedTx?.description ?? ""}`
              : `Edit Transaction: ${editingAttachedTx?.description ?? ""}`
          }
          onClose={() => setEditingAttachedTx(null)}
          maxWidthClass="max-w-md"
        >
          <div className="space-y-3 py-1">
            <DatetimePickerInput
              id="sub-edit-tx-date"
              label={t.dateLabel}
              showTime={false}
              value={editTxDate}
              onChange={setEditTxDate}
            />
            <CurrencyInput
              id="sub-edit-tx-price"
              label={t.amountLabel}
              compactSign
              valueCents={editTxPriceCents}
              onChangeCents={setEditTxPriceCents}
              inputClassName="rounded-sm"
            />
          </div>
          <div className="mt-4 flex justify-end gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => setEditingAttachedTx(null)}
            >
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button
              type="button"
              disabled={updateAttachedTxMutation.isPending}
              onClick={() => updateAttachedTxMutation.mutate()}
            >
              {t.saveChanges}
            </Button>
          </div>
        </ModalDialog>

        <ConfirmDeleteDialog
          open={deletingAttachedTx !== null}
          targetName={deletingAttachedTx?.description ?? null}
          pending={deleteAttachedTxMutation.isPending}
          onClose={() => setDeletingAttachedTx(null)}
          onConfirm={() =>
            deletingAttachedTx && deleteAttachedTxMutation.mutate(deletingAttachedTx)
          }
        />
      </FormScreenShell>
    );
  }

  // --- Dedicated #show view ---
  if (view === "show" && subscriptionId !== undefined) {
    const detail = detailQuery.data;
    const sub = detail?.subscription;
    const attachedTxs = detail?.attached_transactions ?? [];
    const derivedTotalCents =
      attachedTxs.length > 0
        ? attachedTxs.reduce((acc, item) => acc + item.price, 0)
        : (sub?.price ?? 0);
    const openTxs = attachedTxs.filter((tx) => !tx.paid);
    const paidTxs = attachedTxs.filter((tx) => tx.paid);
    const todayStr = new Date().toISOString().slice(0, 10);
    const txHref = (type: string, id: number) =>
      type === "CashTransaction" ? `/cash/${id}` : `/card-transactions/${id}`;
    const txTypeLabel = (type: string) =>
      type === "CashTransaction"
        ? isPt
          ? "Caixa"
          : "Cash"
        : isPt
          ? "Cartão"
          : "Card";

    const renderAttachedTable = (
      rows: typeof attachedTxs,
      emptyText: string,
      isOpenSection: boolean,
    ) => {
      if (rows.length === 0) {
        return <p className="py-4 text-center text-sm text-muted-foreground">{emptyText}</p>;
      }
      return (
        <div className="overflow-x-auto rounded-2xl border border-border bg-card">
          <table className="w-full border-collapse text-sm">
            <thead>
              <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                <th className="w-24 px-3 py-2.5 text-left">{isPt ? "Tipo" : "Type"}</th>
                <th className="px-3 py-2.5 text-left">{t.descriptionLabel}</th>
                <th className="px-3 py-2.5 text-left">{t.dateLabel}</th>
                <th className="px-3 py-2.5 text-right">{t.amountLabel}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border/70">
              {rows.map((tx) => {
                const dueKey =
                  tx.date < todayStr ? "overdue" : tx.date === todayStr ? "today" : "future";
                const dueLabel =
                  dueKey === "overdue"
                    ? isPt
                      ? "Atrasado"
                      : "Overdue"
                    : dueKey === "today"
                      ? isPt
                        ? "Hoje"
                        : "Today"
                      : isPt
                        ? "Previsto"
                        : "Upcoming";
                const dueClass =
                  dueKey === "overdue"
                    ? "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                    : dueKey === "today"
                      ? "bg-amber-100 text-amber-900 dark:bg-amber-950/60 dark:text-amber-200"
                      : "bg-sky-100 text-sky-900 dark:bg-sky-950/60 dark:text-sky-200";
                return (
                  <tr
                    key={`${tx.transactable_type}-${tx.transactable_id}`}
                    className="hover:bg-muted/30"
                  >
                    <td className="px-3 py-2.5 text-xs font-bold uppercase tracking-wider text-muted-foreground">
                      {txTypeLabel(tx.transactable_type)}
                    </td>
                    <td className="px-3 py-2.5 font-semibold">
                      <SafeLink
                        to={txHref(tx.transactable_type, tx.transactable_id)}
                        className="text-sky-700 hover:underline dark:text-sky-400"
                      >
                        {tx.description}
                      </SafeLink>
                    </td>
                    <td className="px-3 py-2.5 text-xs">
                      <div className="flex flex-wrap items-center gap-2">
                        <span>{formatShorterDate(tx.date, locale)}</span>
                        {isOpenSection && (
                          <span
                            className={`inline-flex items-center rounded-full px-2 py-0.5 text-[10px] font-bold ${dueClass}`}
                          >
                            {dueLabel}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="px-3 py-2.5 text-right font-mono font-bold">
                      {formatCents(tx.price, intlLocale)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      );
    };

    return (
      <div className="w-full space-y-4">
        {detail && sub ? (
          <ShowDashboardShell
            title={sub.description}
            badges={
              <>
                <SubscriptionStatusBadge status={sub.status} isPt={isPt} />
                <SubscriptionKindBadge kind={sub.subscription_kind} isPt={isPt} />
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/subscriptions"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=Subscription&item_id=${sub.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                <SafeLink
                  to={`/subscriptions/${sub.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                {sub.status === "active" && (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={transitionMutation.isPending}
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "pause" })}
                  >
                    <Pause className="h-3.5 w-3.5" />
                    {isPt ? "Pausar" : "Pause"}
                  </Button>
                )}
                {sub.status === "paused" && (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={transitionMutation.isPending}
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "resume" })}
                  >
                    <Play className="h-3.5 w-3.5" />
                    {isPt ? "Retomar" : "Resume"}
                  </Button>
                )}
                {sub.status !== "finished" && (
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={transitionMutation.isPending}
                    onClick={() => transitionMutation.mutate({ id: sub.id, event: "finish" })}
                  >
                    <CheckCircle2 className="h-3.5 w-3.5" />
                    {isPt ? "Finalizar" : "Finish"}
                  </Button>
                )}
                {sub.can_be_destroyed && (
                  <Button
                    type="button"
                    variant="destructive"
                    size="sm"
                    onClick={() => setShowDeleteOpen(true)}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.deleteItem}
                  </Button>
                )}
              </>
            }
          >
            {sub.comment && (
              <p className="max-w-3xl text-sm leading-6 text-muted-foreground">{sub.comment}</p>
            )}

            <ShowSectionCard title={isPt ? "Resumo" : "Summary"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-5">
                <ShowStatCard
                  label={isPt ? "Total Derivado" : "Derived Total"}
                  value={formatCents(derivedTotalCents, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={isPt ? "Tipo" : "Kind"}
                  value={
                    sub.subscription_kind === "income"
                      ? isPt
                        ? "Receita"
                        : "Income"
                      : isPt
                        ? "Despesa"
                        : "Expense"
                  }
                />
                <ShowStatCard
                  label="Status"
                  value={
                    sub.status === "active"
                      ? isPt
                        ? "Ativa"
                        : "Active"
                      : sub.status === "paused"
                        ? isPt
                          ? "Pausada"
                          : "Paused"
                        : isPt
                          ? "Finalizada"
                          : "Finished"
                  }
                />
                <ShowStatCard
                  label={isPt ? "Transações em Caixa" : "Cash Transactions"}
                  value={
                    sub.cash_transactions_count > 0 ? (
                      <SafeLink
                        to="/cash?all_months=1"
                        className="text-sky-700 hover:underline dark:text-sky-400"
                      >
                        {sub.cash_transactions_count}
                      </SafeLink>
                    ) : (
                      0
                    )
                  }
                />
                <ShowStatCard
                  label={isPt ? "Transações de Cartão" : "Card Transactions"}
                  value={
                    sub.card_transactions_count > 0 ? (
                      <SafeLink
                        to="/card-transactions?all_months=1"
                        className="text-sky-700 hover:underline dark:text-sky-400"
                      >
                        {sub.card_transactions_count}
                      </SafeLink>
                    ) : (
                      0
                    )
                  }
                />
              </div>

              <div className="mt-4 grid gap-3 border-t border-border pt-4 xl:grid-cols-3">
                <div className="rounded-2xl border border-border bg-card px-4 py-3">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {isPt ? "Categoria Principal" : "Main Category"}
                  </p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <SafeLink
                      to={`/categories/${sub.main_category_id}`}
                      className="inline-flex min-h-9 items-center rounded-md border border-black/15 px-2.5 py-1 text-xs font-semibold hover:opacity-85"
                      style={{
                        backgroundColor: sub.main_category_colour,
                        color: sub.main_category_text_colour,
                      }}
                    >
                      {sub.main_category_name}
                    </SafeLink>
                  </div>
                </div>

                <div className="rounded-2xl border border-border bg-card px-4 py-3">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {t.subCategories}
                  </p>
                  {(sub.categories?.length ?? 0) === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma categoria." : "No categories."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {sub.categories.map((cat) => (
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
                  {(sub.entities?.length ?? 0) === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma entidade." : "No entities."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {sub.entities.map((ent) => (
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

            <ShowSectionCard
              title={`${isPt ? "Transações em Aberto" : "Open Transactions"} (${openTxs.length})`}
            >
              {renderAttachedTable(
                openTxs,
                isPt ? "Nenhuma transação em aberto." : "No open transactions.",
                true,
              )}
            </ShowSectionCard>

            <ShowSectionCard
              title={`${isPt ? "Histórico Pago" : "Paid History"} (${paidTxs.length})`}
            >
              {renderAttachedTable(
                paidTxs,
                isPt ? "Nenhuma transação paga." : "No paid transactions.",
                false,
              )}
            </ShowSectionCard>
          </ShowDashboardShell>
        ) : (
          <div className="rounded-2xl border border-border bg-card p-6 text-sm text-muted-foreground">
            Loading...
          </div>
        )}
        <ConfirmDeleteDialog
          open={showDeleteOpen && Boolean(sub)}
          targetName={sub?.description ?? null}
          pending={deleteMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() => sub && deleteMutation.mutate(sub.id)}
        />
      </div>
    );
  }

  // --- #index view (C4 parity) ---
  const hasActiveFilters =
    Boolean(search.trim()) ||
    Boolean(statusFilter) ||
    filterCategoryIds.length > 0 ||
    filterEntityIds.length > 0;

  const clearAllFilters = () => {
    setSearch("");
    setStatusFilter("");
    setFilterCategoryIds([]);
    setFilterEntityIds([]);
  };

  const selectedSumCents = subscriptions
    .filter((s) => selectedIds.includes(s.id))
    .reduce((acc, s) => acc + s.price, 0);

  return (
    <div className="w-full space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold tracking-tight">{t.subscriptionsTitle}</h1>
        <SafeLink
          to="/subscriptions/new"
          className="inline-flex h-9 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
        >
          <Plus className="h-3.5 w-3.5" />
          <span>{t.newSubscription}</span>
        </SafeLink>
      </div>

      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-muted/30 p-2.5">
        <Input
          id="search_term"
          aria-label={t.searchPlaceholder}
          className="min-w-48 flex-1 bg-background sm:max-w-xs"
          placeholder={isPt ? "Buscar assinaturas..." : "Search subscriptions..."}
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

        <Select
          ariaLabel="Status"
          className="w-full sm:w-40"
          searchable={false}
          value={statusFilter}
          onValueChange={setStatusFilter}
          options={[
            { value: "", label: isPt ? "Todos os status" : "All statuses" },
            { value: "active", label: isPt ? "Ativa" : "Active" },
            { value: "paused", label: isPt ? "Pausada" : "Paused" },
            { value: "finished", label: isPt ? "Finalizada" : "Finished" },
          ]}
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
      </div>

      {selectedIds.length > 0 && (
        <div
          role="region"
          aria-label={t.selectedCountLabel}
          className="fixed inset-x-3 bottom-20 z-50 mx-auto max-w-3xl md:inset-x-auto md:bottom-6 md:left-1/2 md:-translate-x-1/2"
        >
          <div className="flex flex-col gap-2 rounded-2xl border border-border bg-card/95 px-5 py-3 text-xs shadow-2xl backdrop-blur">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="flex items-center gap-3">
                <span className="text-sm font-semibold text-foreground">
                  {selectedIds.length} {t.selectedCountLabel}
                </span>
                <span className="font-mono text-xs text-muted-foreground">
                  {formatCents(selectedSumCents, intlLocale)}
                </span>
              </div>
              <BulkSelectionControls
                selectedCount={selectedIds.length}
                totalRowCount={subscriptions.length}
                onSelectAll={() => setSelectedIds(subscriptions.map((s) => s.id))}
                onClearSelection={() => setSelectedIds([])}
              />
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button
                type="button"
                size="sm"
                variant="secondary"
                disabled={bulkTransitionMutation.isPending}
                onClick={() => bulkTransitionMutation.mutate("pause")}
              >
                <Pause className="h-3.5 w-3.5" />
                {isPt ? "Pausar" : "Pause"}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkTransitionMutation.isPending}
                onClick={() => bulkTransitionMutation.mutate("resume")}
              >
                <Play className="h-3.5 w-3.5" />
                {isPt ? "Retomar" : "Resume"}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkTransitionMutation.isPending}
                onClick={() => bulkTransitionMutation.mutate("finish")}
              >
                <CheckCircle2 className="h-3.5 w-3.5" />
                {isPt ? "Finalizar" : "Finish"}
              </Button>
            </div>
          </div>
        </div>
      )}

      {isMobile ? (
        <div className="space-y-3">
          {subscriptions.length === 0 ? (
            <div className="rounded-xl border border-border bg-card px-3 py-8 text-center text-sm text-muted-foreground">
              {t.noTransactions}
            </div>
          ) : (
            subscriptions.map((sub) => {
              const checked = selectedIds.includes(sub.id);
              const inlineRowStyle = subscriptionRowStyle(sub, rowColorMode);
              const isColoured = Boolean(inlineRowStyle);
              const totalTxCount = sub.cash_transactions_count + sub.card_transactions_count;
              const extraCategories = (sub.categories ?? []).filter(
                (c) => c.id !== sub.main_category_id,
              );
              return (
                <div
                  key={sub.id}
                  data-tx-row
                  style={inlineRowStyle}
                  className={`overflow-hidden rounded-xl border border-border p-4 shadow-sm ${
                    isColoured ? "" : "bg-card"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2.5">
                    <div className="flex min-w-0 flex-1 items-start gap-2.5">
                      <input
                        type="checkbox"
                        aria-label={`Select ${sub.description}`}
                        checked={checked}
                        onChange={(e) =>
                          toggleCheckedRow(
                            sub.id,
                            e.target.checked,
                            (e.nativeEvent as MouseEvent).shiftKey ?? false,
                          )
                        }
                        className="mt-1 h-4 w-4 shrink-0 rounded border-border"
                      />
                      <div className="min-w-0 flex-1 space-y-1.5">
                        <SafeLink
                          to={`/subscriptions/${sub.id}/edit`}
                          title={sub.description}
                          className="block min-w-0 truncate text-[15px] leading-snug font-semibold underline underline-offset-2"
                        >
                          {sub.description}
                        </SafeLink>
                        <div className="flex flex-wrap items-center gap-1.5">
                          <SubscriptionStatusBadge status={sub.status} isPt={isPt} />
                          <SubscriptionKindBadge kind={sub.subscription_kind} isPt={isPt} />
                          <span className="font-mono text-xs opacity-80">
                            {totalTxCount} tx
                          </span>
                        </div>
                      </div>
                    </div>
                    <span className="shrink-0 font-mono text-[15px] font-bold whitespace-nowrap">
                      {formatCents(sub.price, intlLocale)}
                    </span>
                  </div>
                  <div className="mt-3 flex max-w-full min-w-0 flex-wrap items-center gap-1.5">
                    <span
                      className="inline-flex h-[26px] max-w-full shrink-0 items-center overflow-hidden rounded-md border border-current/25 px-2.5 text-xs font-semibold leading-none whitespace-nowrap"
                      style={
                        sub.main_category_colour
                          ? {
                              backgroundColor: sub.main_category_colour,
                              color: sub.main_category_text_colour || "#ffffff",
                            }
                          : undefined
                      }
                    >
                      <span className="truncate">{sub.main_category_name}</span>
                    </span>
                    {extraCategories.length > 0 && (
                      <CategoryPopoverCell categories={extraCategories} />
                    )}
                    {(sub.entities?.length ?? 0) > 0 && (
                      <EntityPopoverCell entities={sub.entities ?? []} />
                    )}
                  </div>
                  <div className="mt-3 flex items-center justify-end gap-1 border-t border-current/10 pt-2.5">
                    <SafeLink
                      to={`/subscriptions/${sub.id}`}
                      className={ACTION_ICON_BTN}
                      aria-label={`Show ${sub.description}`}
                    >
                      <Eye className="h-3.5 w-3.5" />
                    </SafeLink>
                    {sub.status === "active" && (
                      <button
                        type="button"
                        className={ACTION_ICON_BTN}
                        aria-label={`Pause ${sub.description}`}
                        onClick={() => transitionMutation.mutate({ id: sub.id, event: "pause" })}
                      >
                        <Pause className="h-3.5 w-3.5" />
                      </button>
                    )}
                    {sub.status === "paused" && (
                      <button
                        type="button"
                        className={ACTION_ICON_BTN}
                        aria-label={`Resume ${sub.description}`}
                        onClick={() => transitionMutation.mutate({ id: sub.id, event: "resume" })}
                      >
                        <Play className="h-3.5 w-3.5" />
                      </button>
                    )}
                    {sub.status !== "finished" && (
                      <button
                        type="button"
                        className={ACTION_ICON_BTN}
                        aria-label={`Finish ${sub.description}`}
                        onClick={() => transitionMutation.mutate({ id: sub.id, event: "finish" })}
                      >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                    {sub.can_be_destroyed && (
                      <button
                        type="button"
                        onClick={() => setDeleteTarget(sub)}
                        aria-label={`Delete ${sub.description}`}
                        className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background/90 text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>
      ) : (
      <div className="overflow-x-auto rounded-lg border border-border bg-card shadow-xs">
        <table className="w-full border-collapse text-sm">
          <thead>
            <tr className="border-b border-border bg-muted/40 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              <th className="w-10 px-3 py-2 text-left" aria-label="Select" />
              <th className="px-3 py-2 text-center">{t.descriptionLabel}</th>
              <th className="px-3 py-2 text-center">Status</th>
              <th className="px-3 py-2 text-center">{t.subCategories}</th>
              <th className="px-3 py-2 text-center">{t.subEntities}</th>
              <th className="px-3 py-2 text-center">{isPt ? "Qtd." : "Count"}</th>
              <th className="px-3 py-2 text-right">{t.amountLabel}</th>
              <th className="w-36 px-3 py-2 text-right" aria-label="Actions" />
            </tr>
          </thead>
          <tbody className="divide-y divide-border/70">
            {subscriptions.length === 0 ? (
              <tr>
                <td colSpan={8} className="px-3 py-8 text-center text-sm text-muted-foreground">
                  {t.noTransactions}
                </td>
              </tr>
            ) : (
              subscriptions.map((sub) => {
                const checked = selectedIds.includes(sub.id);
                const inlineRowStyle = subscriptionRowStyle(sub, rowColorMode);
                const isColoured = Boolean(inlineRowStyle);
                const totalTxCount = sub.cash_transactions_count + sub.card_transactions_count;
                const extraCategories = (sub.categories ?? []).filter(
                  (c) => c.id !== sub.main_category_id,
                );

                return (
                  <tr
                    key={sub.id}
                    data-tx-row
                    style={inlineRowStyle}
                    onMouseDown={(e) => {
                      if (e.shiftKey || shiftPressedRef.current) e.preventDefault();
                    }}
                    className={
                      isColoured ? "transition-all hover:brightness-95" : "hover:bg-muted/30"
                    }
                  >
                    <td className="px-3 py-2.5">
                      <input
                        type="checkbox"
                        aria-label={`Select ${sub.description}`}
                        checked={checked}
                        onChange={(e) =>
                          toggleCheckedRow(
                            sub.id,
                            e.target.checked,
                            (e.nativeEvent as MouseEvent).shiftKey ?? false,
                          )
                        }
                        className="h-4 w-4 rounded border-border"
                      />
                    </td>

                    <td className="px-3 py-2.5 text-center">
                      <SafeLink
                        to={`/subscriptions/${sub.id}/edit`}
                        title={sub.comment ?? undefined}
                        className="font-semibold underline underline-offset-3 hover:opacity-80"
                      >
                        {sub.description}
                      </SafeLink>
                    </td>

                    <td className="px-3 py-2.5 text-center">
                      <div className="inline-flex items-center gap-1.5 whitespace-nowrap">
                        <SubscriptionStatusBadge status={sub.status} isPt={isPt} />
                        <SubscriptionKindBadge kind={sub.subscription_kind} isPt={isPt} />
                      </div>
                    </td>

                    <td className="px-3 py-2.5 text-center">
                      <div className="flex flex-nowrap items-center justify-center gap-1.5">
                        <span
                          className="inline-flex h-[26px] shrink-0 items-center rounded-md border border-current/25 px-2.5 text-xs font-semibold leading-none whitespace-nowrap"
                          style={
                            sub.main_category_colour
                              ? {
                                  backgroundColor: sub.main_category_colour,
                                  color: sub.main_category_text_colour || "#ffffff",
                                }
                              : undefined
                          }
                        >
                          {sub.main_category_name}
                        </span>
                        {extraCategories.length > 0 && (
                          <CategoryPopoverCell categories={extraCategories} />
                        )}
                      </div>
                    </td>

                    <td className="px-3 py-2.5 text-center">
                      <EntityPopoverCell entities={sub.entities ?? []} />
                    </td>

                    <td className="px-3 py-2.5 text-center font-mono text-xs font-semibold">
                      {totalTxCount}
                    </td>

                    <td className="px-3 py-2.5 text-right font-mono font-bold whitespace-nowrap">
                      {formatCents(sub.price, intlLocale)}
                    </td>

                    <td className="px-3 py-2.5 text-right">
                      <div className="flex items-center justify-end gap-1">
                        <SafeLink
                          to={`/subscriptions/${sub.id}`}
                          className={ACTION_ICON_BTN}
                          aria-label={`Show ${sub.description}`}
                          title={`Show ${sub.description}`}
                        >
                          <Eye className="h-3.5 w-3.5" />
                        </SafeLink>
                        {sub.status === "active" && (
                          <button
                            type="button"
                            className={ACTION_ICON_BTN}
                            aria-label={`Pause ${sub.description}`}
                            title={`Pause ${sub.description}`}
                            onClick={() =>
                              transitionMutation.mutate({ id: sub.id, event: "pause" })
                            }
                          >
                            <Pause className="h-3.5 w-3.5" />
                          </button>
                        )}
                        {sub.status === "paused" && (
                          <button
                            type="button"
                            className={ACTION_ICON_BTN}
                            aria-label={`Resume ${sub.description}`}
                            title={`Resume ${sub.description}`}
                            onClick={() =>
                              transitionMutation.mutate({ id: sub.id, event: "resume" })
                            }
                          >
                            <Play className="h-3.5 w-3.5" />
                          </button>
                        )}
                        {sub.status !== "finished" && (
                          <button
                            type="button"
                            className={ACTION_ICON_BTN}
                            aria-label={`Finish ${sub.description}`}
                            title={`Finish ${sub.description}`}
                            onClick={() =>
                              transitionMutation.mutate({ id: sub.id, event: "finish" })
                            }
                          >
                            <CheckCircle2 className="h-3.5 w-3.5" />
                          </button>
                        )}
                        {sub.can_be_destroyed && (
                          <button
                            type="button"
                            onClick={() => setDeleteTarget(sub)}
                            aria-label={`Delete ${sub.description}`}
                            title={`Delete ${sub.description}`}
                            className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background/90 text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>
      )}

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.description ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
      />
    </div>
  );
}
