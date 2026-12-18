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
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { ShowDashboardShell, ShowSectionCard, ShowStatCard } from "@/components/ShowDashboard";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  bulkUpdateSubscriptionsApi,
  createSubscriptionApi,
  deleteSubscriptionApi,
  getSubscriptionDetail,
  listCategories,
  listEntities,
  listSubscriptions,
  transitionSubscriptionApi,
  updateSubscriptionApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { SubscriptionDto } from "@/types/generated/SubscriptionDto";
import type { SubscriptionKind } from "@/types/generated/SubscriptionKind";
import type { SubscriptionLifecycleEvent } from "@/types/generated/SubscriptionLifecycleEvent";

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
  const [mainCategoryId, setMainCategoryId] = useState("");
  const [formCategoryIds, setFormCategoryIds] = useState<string[]>([]);
  const [formEntityIds, setFormEntityIds] = useState<string[]>([]);

  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });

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
      })),
    [entities],
  );

  const subscriptions = Array.isArray(subsQuery.data?.subscriptions)
    ? subsQuery.data.subscriptions
    : [];

  const onErr = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic;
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
      if (view === "edit" && subscriptionId !== undefined) {
        return updateSubscriptionApi(subscriptionId, {
          description: description.trim(),
          comment: comment.trim() || null,
          main_category_id: mainCatNum,
          category_ids: parsedCats,
          entity_ids: parsedEnts,
        });
      }
      return createSubscriptionApi({
        description: description.trim(),
        comment: comment.trim() || undefined,
        subscription_kind: kind,
        main_category_id: mainCatNum,
        category_ids: parsedCats,
        entity_ids: parsedEnts,
      });
    },
    onSuccess: async () => {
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
    return (
      <FormScreenShell
        title={
          isEdit
            ? `${t.editLabel}: ${detailQuery.data?.subscription.description ?? `#${subscriptionId}`}`
            : t.newSubscription
        }
        backTo="/subscriptions"
        errorText={null}
      >
        <form
          className="grid gap-4 sm:grid-cols-2"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (!description.trim()) return;
            saveMutation.mutate();
          }}
        >
          <div className="space-y-1">
            <Label htmlFor="sub-desc">{t.descriptionLabel}</Label>
            <Input
              id="sub-desc"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              required
            />
          </div>

          <div className="space-y-1">
            <Label htmlFor="sub-comment">{isPt ? "Comentário" : "Comment"}</Label>
            <Input
              id="sub-comment"
              value={comment}
              onChange={(e) => setComment(e.target.value)}
            />
          </div>

          {!isEdit && (
            <div className="space-y-1">
              <Label htmlFor="sub-kind">{isPt ? "Tipo" : "Kind"}</Label>
              <Select
                id="sub-kind"
                ariaLabel={isPt ? "Tipo" : "Kind"}
                searchable={false}
                value={kind}
                onValueChange={(v) => setKind(v as SubscriptionKind)}
                options={[
                  { value: "expense", label: isPt ? "Despesa" : "Expense" },
                  { value: "income", label: isPt ? "Receita" : "Income" },
                ]}
              />
            </div>
          )}

          <div className="space-y-1">
            <Label htmlFor="sub-main-cat">
              {isPt ? "Categoria Principal" : "Main Category"}
            </Label>
            <Select
              id="sub-main-cat"
              ariaLabel={isPt ? "Categoria Principal" : "Main Category"}
              value={mainCategoryId}
              onValueChange={setMainCategoryId}
              options={[
                { value: "", label: isPt ? "Automático" : "Auto" },
                ...categoryOptions,
              ]}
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
              selectAllLabel={t.allMonths}
              searchPlaceholder={t.searchPlaceholder}
              emptyText={isPt ? "Sem opções" : "No options"}
              selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
            />
          </div>

          <div className="flex justify-end sm:col-span-2">
            <Button type="submit" disabled={saveMutation.isPending}>
              {isEdit ? t.saveChanges : t.newSubscription}
            </Button>
          </div>
        </form>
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
                          {ent.avatar_name && (
                            <img
                              src={`/avatars/${ent.avatar_name}`}
                              alt=""
                              className="h-5 w-5 rounded-full border border-border bg-white object-cover"
                            />
                          )}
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
                        to={`/subscriptions/${sub.id}`}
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
                          className="inline-flex shrink-0 items-center rounded-sm border border-current/25 px-2 py-0.5 text-[11px] font-semibold whitespace-nowrap"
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
                        <SafeLink
                          to={`/subscriptions/${sub.id}/edit`}
                          className={ACTION_ICON_BTN}
                          aria-label={`Edit ${sub.description}`}
                          title={`Edit ${sub.description}`}
                        >
                          <Pencil className="h-3.5 w-3.5" />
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
