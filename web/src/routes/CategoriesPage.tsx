import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, FolderPlus, ListFilter, Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ColourPickerField } from "@/components/ColourPickerField";
import {
  ConfirmDeleteDialog,
  DataIndexShell,
  StatusBadge,
  TableRowActions,
  type ResourceStatusFilter,
} from "@/components/DataResourceTable";
import { ModalDialog } from "@/components/ModalDialog";
import {
  ActiveStatusCard,
  FormActionRow,
  OutdoorInput,
} from "@/components/FormPrimitives";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import {
  MonthlyTrendSection,
  PieBreakdownSection,
  ShowDashboardShell,
  ShowSectionCard,
  ShowStatCard,
  aggregateAccountBreakdowns,
  aggregateCardBreakdowns,
  aggregateEntityBreakdowns,
} from "@/components/ShowDashboard";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  applyCategoryMergeApi,
  createCategoryApi,
  deleteCategoryApi,
  listCardInstallmentIndex,
  listCashInstallmentIndex,
  listCategories,
  previewCategoryMergeApi,
  updateCategoryApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { CategoryMergePlanDto } from "@/types/generated/CategoryMergePlanDto";
import type { TextColourMode } from "@/types/generated/TextColourMode";

export function CategoriesPage({
  view = "index",
  categoryId,
}: {
  view?: "index" | "new" | "show" | "edit";
  categoryId?: number;
} = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPt = locale === "pt-BR";
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { notifyError, notifySuccess } = useNotifications();

  const readParentQuery = () => {
    if (typeof window === "undefined") return "";
    return new URLSearchParams(window.location.search).get("parent_category_id") ?? "";
  };

  const [searchTerm, setSearchTerm] = useState("");
  const [statusFilter, setStatusFilter] = useState<ResourceStatusFilter>("all");
  const [deleteTarget, setDeleteTarget] = useState<CategoryDto | null>(null);

  const [name, setName] = useState("");
  const [colour, setColour] = useState("#0f172a");
  const [textColourMode, setTextColourMode] = useState<TextColourMode>("automatic");
  const [manualTextColour, setManualTextColour] = useState("#ffffff");
  const [parentId, setParentId] = useState(readParentQuery);
  const [active, setActive] = useState(true);

  const [mergeSourceId, setMergeSourceId] = useState("");
  const [mergeDestId, setMergeDestId] = useState("");
  const [mergePlan, setMergePlan] = useState<CategoryMergePlanDto | null>(null);
  const [mergeModalOpen, setMergeModalOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const catQuery = useQuery({
    queryKey: ["categories"],
    queryFn: () => listCategories(),
  });

  const categories = Array.isArray(catQuery.data?.categories) ? catQuery.data.categories : [];
  const topLevelParents = categories.filter(
    (c) => c.parent_category_id === null && c.id !== categoryId,
  );
  const detail = categoryId !== undefined ? categories.find((c) => c.id === categoryId) : undefined;

  useEffect(() => {
    if (view === "new") {
      setName("");
      setColour("#0f172a");
      setTextColourMode("automatic");
      setManualTextColour("#ffffff");
      setParentId(readParentQuery());
      setActive(true);
    } else if (view === "edit" && detail) {
      setName(detail.category_name);
      setColour(detail.colour);
      setTextColourMode(detail.text_colour_mode === "manual" ? "manual" : "automatic");
      setManualTextColour(detail.text_colour ?? detail.resolved_text_colour);
      setParentId(detail.parent_category_id !== null ? String(detail.parent_category_id) : "");
      setActive(detail.active);
    }
  }, [view, detail, typeof window !== "undefined" ? window.location.search : ""]);

  const catCashQuery = useQuery({
    queryKey: ["cash_installments", "category-show", categoryId],
    queryFn: () =>
      listCashInstallmentIndex({ all_month_years: true, category_ids: [categoryId!] }),
    enabled: view === "show" && categoryId !== undefined,
  });
  const catCardQuery = useQuery({
    queryKey: ["card_installments", "category-show", categoryId],
    queryFn: () =>
      listCardInstallmentIndex({ all_month_years: true, category_ids: [categoryId!] }),
    enabled: view === "show" && categoryId !== undefined,
  });
  const catCashRows = catCashQuery.data?.rows ?? [];
  const catCardRows = catCardQuery.data?.rows ?? [];

  useEffect(() => {
    if (view === "edit" && detail) {
      setName(detail.category_name);
      setColour(detail.colour);
      setTextColourMode(detail.text_colour_mode === "manual" ? "manual" : "automatic");
      setManualTextColour(detail.text_colour ?? detail.resolved_text_colour);
      setParentId(detail.parent_category_id !== null ? String(detail.parent_category_id) : "");
      setActive(detail.active);
    }
  }, [view, detail]);

  const onErr = (err: unknown) => {
    const msg =
      err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic;
    setNotice(msg);
    notifyError(msg);
  };

  const createMutation = useMutation({
    mutationFn: async () => {
      const created = await createCategoryApi({
        category_name: name.trim(),
        colour,
        text_colour_mode: textColourMode,
        text_colour: textColourMode === "manual" ? manualTextColour : undefined,
        parent_category_id: parentId ? Number(parentId) : undefined,
      });
      if (!active) {
        return updateCategoryApi(created.id, { active: false });
      }
      return created;
    },
    onSuccess: () => {
      setName("");
      setNotice(null);
      notifySuccess(isPt ? "Categoria criada." : "Category created.");
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
      navigate("/categories");
    },
    onError: onErr,
  });

  const updateMutation = useMutation({
    mutationFn: () =>
      updateCategoryApi(categoryId!, {
        category_name: name.trim(),
        colour,
        text_colour_mode: textColourMode,
        text_colour: textColourMode === "manual" ? manualTextColour : null,
        parent_category_id: parentId ? Number(parentId) : null,
        active,
      }),
    onSuccess: () => {
      setNotice(null);
      notifySuccess(isPt ? "Categoria atualizada." : "Category updated.");
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
      navigate("/categories");
    },
    onError: onErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteCategoryApi(id),
    onSuccess: () => {
      setNotice(null);
      setDeleteTarget(null);
      notifySuccess(isPt ? "Categoria excluída." : "Category deleted.");
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
      if (view === "show" || view === "edit") navigate("/categories");
    },
    onError: (err) => {
      setDeleteTarget(null);
      onErr(err);
    },
  });

  const previewMergeMutation = useMutation({
    mutationFn: () =>
      previewCategoryMergeApi(Number(mergeSourceId), {
        destination_id: Number(mergeDestId),
      }),
    onSuccess: (plan) => {
      setMergePlan(plan);
      setMergeModalOpen(true);
      setNotice(null);
    },
    onError: onErr,
  });

  const applyMergeMutation = useMutation({
    mutationFn: () => {
      if (!mergePlan) throw new Error("missing plan");
      return applyCategoryMergeApi(mergePlan.source_id, {
        destination_id: mergePlan.destination_id,
        digest: mergePlan.digest,
        confirmed: true,
      });
    },
    onSuccess: () => {
      setMergePlan(null);
      setMergeModalOpen(false);
      setNotice(null);
      notifySuccess(isPt ? "Categorias mescladas com sucesso." : "Categories merged successfully.");
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
    },
    onError: onErr,
  });

  const openMergeModal = (sourceId?: number) => {
    setMergePlan(null);
    setMergeSourceId(sourceId ? String(sourceId) : "");
    setMergeDestId("");
    setMergeModalOpen(true);
  };

  const filteredCategories = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    const visible = categories.filter((cat) => {
      if (statusFilter === "active" && !cat.active) return false;
      if (statusFilter === "inactive" && cat.active) return false;
      if (q) {
        const displayName = translateCategoryName(cat.category_name, cat.built_in, locale);
        if (
          !cat.category_name.toLowerCase().includes(q) &&
          !displayName.toLowerCase().includes(q)
        ) {
          return false;
        }
      }
      return true;
    });

    const visibleIds = new Set(visible.map((c) => c.id));
    const childrenByParent = new Map<number, CategoryDto[]>();
    const topLevelAndOrphans: CategoryDto[] = [];

    for (const cat of visible) {
      if (cat.parent_category_id !== null && visibleIds.has(cat.parent_category_id)) {
        const list = childrenByParent.get(cat.parent_category_id) ?? [];
        list.push(cat);
        childrenByParent.set(cat.parent_category_id, list);
      } else {
        topLevelAndOrphans.push(cat);
      }
    }

    const grouped: CategoryDto[] = [];
    for (const root of topLevelAndOrphans) {
      grouped.push(root);
      const children = childrenByParent.get(root.id);
      if (children) {
        grouped.push(...children);
      }
    }
    return grouped;
  }, [categories, searchTerm, statusFilter, locale]);

  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const hasSubcategories = isEdit && (detail?.subcategories_count ?? 0) > 0;
    const isBuiltIn = isEdit && Boolean(detail?.built_in);
    const handleSubmit = (e: FormEvent) => {
      e.preventDefault();
      if (!name.trim()) return;
      if (isEdit) updateMutation.mutate();
      else createMutation.mutate();
    };

    return (
      <>
        <FormScreenShell
          mode={isEdit ? "edit" : "new"}
          backTo="/categories"
          errorText={notice}
        >
          <form className="space-y-6" onSubmit={handleSubmit}>
            <OutdoorInput
              id="cat-name"
              aria-label={isPt ? "Nome da categoria" : "Category Name"}
              placeholder={isPt ? "Nome da categoria" : "Category Name"}
              value={name}
              onChange={(e) => setName(e.target.value)}
              disabled={isBuiltIn}
              autoFocus
              autoComplete="off"
              required
            />

            <div className="space-y-1.5">
              <Label htmlFor="cat-parent">
                {isPt ? "Categoria pai (opcional)" : "Parent category (optional)"}
              </Label>
              <Select
                id="cat-parent"
                value={parentId}
                onValueChange={setParentId}
                disabled={hasSubcategories}
                searchable
                options={[
                  { value: "", label: isPt ? "Sem categoria pai" : "None (top-level)" },
                  ...topLevelParents.map((p) => ({
                    value: String(p.id),
                    label: translateCategoryName(p.category_name, p.built_in, locale),
                  })),
                ]}
              />
              {hasSubcategories && (
                <p className="text-xs font-medium text-amber-600 dark:text-amber-400">
                  {isPt
                    ? "Categorias que já possuem subcategorias não podem ser movidas para outro pai."
                    : "Categories with subcategories cannot be assigned a parent category."}
                </p>
              )}
            </div>

            <ColourPickerField
              id="cat-colour"
              previewName={name}
              colour={colour}
              onChangeColour={setColour}
              textColourMode={textColourMode}
              onChangeTextColourMode={setTextColourMode}
              manualTextColour={manualTextColour}
              onChangeManualTextColour={setManualTextColour}
            />

            <ActiveStatusCard
              id="cat-active"
              checked={active}
              onChange={setActive}
              disabled={isBuiltIn}
              label={isPt ? "Ativo" : "Active"}
              description={
                isPt
                  ? "Exibir esta categoria nos seletores e lançamentos ativos."
                  : "Show this category in active selectors and ledgers."
              }
            />

            <FormActionRow
              submitting={createMutation.isPending || updateMutation.isPending}
              deleting={deleteMutation.isPending}
              onDelete={
                isEdit && detail && !detail.built_in ? () => setDeleteTarget(detail) : undefined
              }
            />
          </form>
        </FormScreenShell>

        {isEdit && (
          <ConfirmDeleteDialog
            open={deleteTarget !== null}
            targetName={deleteTarget?.category_name ?? null}
            pending={deleteMutation.isPending}
            onClose={() => setDeleteTarget(null)}
            onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          />
        )}
      </>
    );
  }

  if (view === "show") {
    const detailDisplayName = detail
      ? translateCategoryName(detail.category_name, detail.built_in, locale)
      : undefined;
    const parentCat =
      detail?.parent_category_id !== null && detail?.parent_category_id !== undefined
        ? categories.find((c) => c.id === detail.parent_category_id)
        : undefined;
    const entityBreakdowns = detail
      ? aggregateEntityBreakdowns(
          [...catCashRows, ...catCardRows],
          (entId) => `/entities/${entId}`,
        )
      : [];
    const accountBreakdowns = detail
      ? aggregateAccountBreakdowns(
          catCashRows,
          (accId) => `/cash?user_bank_account_id=${accId}&category_id=${detail.id}`,
        )
      : [];
    const cardBreakdowns = detail
      ? aggregateCardBreakdowns(
          catCardRows,
          (cardId) => `/card-transactions?user_card_id=${cardId}&category_id=${detail.id}`,
        )
      : [];

    const canDestroyCategory =
      Boolean(detail) &&
      !detail!.built_in &&
      Number(detail!.rollup_cash_transactions_count) === 0 &&
      Number(detail!.rollup_card_transactions_count) === 0;

    return (
      <div className="w-full space-y-4">
        {detail ? (
          <ShowDashboardShell
            title={detailDisplayName ?? t.categoriesHierarchyTitle}
            badges={
              <>
                <StatusBadge active={detail.active} />
                <span
                  className="inline-flex items-center rounded-full px-3 py-1 text-xs font-bold uppercase tracking-[0.14em]"
                  style={{ backgroundColor: detail.colour, color: detail.resolved_text_colour }}
                >
                  {detailDisplayName}
                </span>
                {parentCat && (
                  <SafeLink
                    to={`/categories/${parentCat.id}`}
                    className="rounded-full border border-border bg-background px-3 py-1 text-xs font-semibold text-muted-foreground hover:text-foreground"
                  >
                    {translateCategoryName(parentCat.category_name, parentCat.built_in, locale)}
                  </SafeLink>
                )}
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/categories"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                {Number(detail.rollup_cash_transactions_count) > 0 && (
                  <SafeLink
                    to={`/cash?category_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver em Caixa" : "View cash transactions"}
                  </SafeLink>
                )}
                {Number(detail.rollup_card_transactions_count) > 0 && (
                  <SafeLink
                    to={`/card-transactions?category_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver em Cartão" : "View card transactions"}
                  </SafeLink>
                )}
                {!detail.built_in && (
                  <SafeLink
                    to={`/categories/${detail.id}/edit`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                    {t.editLabel}
                  </SafeLink>
                )}
                {detail.parent_category_id === null && (
                  <SafeLink
                    to={`/categories/new?parent_category_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <FolderPlus className="h-3.5 w-3.5" />
                    {isPt ? "Subcategoria" : "Add subcategory"}
                  </SafeLink>
                )}
                {canDestroyCategory && (
                  <button
                    type="button"
                    onClick={() => setDeleteTarget(detail)}
                    className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-md border border-red-500 bg-red-100 px-3 text-sm font-medium text-red-900 transition-colors hover:bg-red-500 hover:text-white dark:border-red-700/70 dark:bg-red-950/60 dark:text-red-200 dark:hover:bg-red-600 dark:hover:text-white"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.deleteItem}
                  </button>
                )}
              </>
            }
          >
            <ShowSectionCard title={isPt ? "Detalhes" : "Details"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <ShowStatCard label={isPt ? "Categoria" : "Category"} value={detailDisplayName} />
                <ShowStatCard
                  label="Status"
                  value={detail.active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
                />
                <ShowStatCard
                  label={isPt ? "Tipo" : "Type"}
                  value={detail.built_in ? (isPt ? "Interna" : "Built In") : isPt ? "Personalizada" : "Custom"}
                />
                <ShowStatCard
                  label={isPt ? "Subcategorias" : "Subcategories"}
                  value={detail.subcategories_count}
                />
                <ShowStatCard
                  label={isPt ? "Transações Caixa" : "Cash Transactions"}
                  value={Number(detail.rollup_cash_transactions_count)}
                />
                <ShowStatCard
                  label={isPt ? "Total Caixa" : "Cash Total"}
                  value={formatCents(Number(detail.rollup_cash_transactions_total), intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={isPt ? "Transações Cartão" : "Card Transactions"}
                  value={Number(detail.rollup_card_transactions_count)}
                />
                <ShowStatCard
                  label={isPt ? "Total Cartão" : "Card Total"}
                  value={formatCents(Number(detail.rollup_card_transactions_total), intlLocale)}
                  emphasis
                />
              </div>
            </ShowSectionCard>

            <ShowSectionCard title={isPt ? "Tendência de Alocação" : "Allocation Trend"}>
              <MonthlyTrendSection
                cashRows={catCashRows}
                cardRows={catCardRows}
                intlLocale={intlLocale}
                isPt={isPt}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.subEntities}>
              <PieBreakdownSection
                entries={entityBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.bankAccountsTitle}>
              <PieBreakdownSection
                entries={accountBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.userCardsTitle}>
              <PieBreakdownSection
                entries={cardBreakdowns}
                intlLocale={intlLocale}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>
          </ShowDashboardShell>
        ) : (
          <div className="rounded-2xl border border-border bg-card p-6 text-sm text-muted-foreground">
            Loading...
          </div>
        )}
        <ConfirmDeleteDialog
          open={deleteTarget !== null}
          targetName={
            deleteTarget
              ? translateCategoryName(deleteTarget.category_name, deleteTarget.built_in, locale)
              : null
          }
          pending={deleteMutation.isPending}
          onClose={() => setDeleteTarget(null)}
          onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
        />
      </div>
    );
  }

  return (
    <>
      <DataIndexShell
        title={t.categoriesHierarchyTitle}
        newTo="/categories/new"
        newLabel={t.newCategory}
        searchTerm={searchTerm}
        onSearchChange={setSearchTerm}
        searchPlaceholder={isPt ? "Filtrar por categoria..." : "Filter by category..."}
        statusFilter={statusFilter}
        onStatusFilterChange={setStatusFilter}
        empty={filteredCategories.length === 0}
        headers={[
          { key: "name", label: isPt ? "Categoria" : "Category", align: "center" },
          { key: "status", label: "Status", align: "center" },
          { key: "card_count", label: isPt ? "Qtd. Cartão" : "Card Count", align: "right" },
          { key: "card_spent", label: isPt ? "Gasto Cartão" : "Card Spent", align: "right" },
          { key: "cash_count", label: isPt ? "Qtd. Pix" : "Cash Count", align: "right" },
          { key: "cash_spent", label: isPt ? "Gasto Pix" : "Cash Spent", align: "right" },
          { key: "actions", label: "", align: "right" },
        ]}
        mobileCards={filteredCategories.map((cat) => {
          const displayName = translateCategoryName(cat.category_name, cat.built_in, locale);
          return (
            <div key={cat.id} className="rounded-xl border border-border bg-card p-3 shadow-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  <SafeLink to={`/categories/${cat.id}`}>
                    <span
                      className="rounded px-2 py-0.5 text-xs font-medium"
                      style={{ backgroundColor: cat.colour, color: cat.resolved_text_colour }}
                    >
                      {displayName}
                    </span>
                  </SafeLink>
                  {cat.parent_category_id !== null && (
                    <Badge variant="outline">#{cat.parent_category_id}</Badge>
                  )}
                </div>
                <StatusBadge active={cat.active} />
              </div>
              <div className="mt-2.5 grid grid-cols-2 gap-2 border-t border-border/60 pt-2 text-xs">
                <div>
                  <div className="text-[10px] uppercase text-muted-foreground">
                    {isPt ? "Cartão" : "Card"}
                  </div>
                  <div className="font-mono font-semibold">
                    {cat.rollup_card_transactions_count > 0 ? (
                      <SafeLink
                        to={`/card-transactions?category_id=${cat.id}`}
                        className="text-indigo-600 dark:text-sky-400"
                      >
                        {cat.rollup_card_transactions_count}
                      </SafeLink>
                    ) : (
                      "0"
                    )}{" "}
                    · {formatCents(Number(cat.rollup_card_transactions_total), intlLocale)}
                  </div>
                </div>
                <div className="text-right">
                  <div className="text-[10px] uppercase text-muted-foreground">
                    {isPt ? "Pix" : "Cash"}
                  </div>
                  <div className="font-mono font-semibold">
                    {cat.rollup_cash_transactions_count > 0 ? (
                      <SafeLink
                        to={`/cash?category_id=${cat.id}`}
                        className="text-indigo-600 dark:text-sky-400"
                      >
                        {cat.rollup_cash_transactions_count}
                      </SafeLink>
                    ) : (
                      "0"
                    )}{" "}
                    · {formatCents(Number(cat.rollup_cash_transactions_total), intlLocale)}
                  </div>
                </div>
              </div>
              <div className="mt-2 flex justify-end border-t border-border/60 pt-2">
                <TableRowActions
                  showTo={`/categories/${cat.id}`}
                  editTo={!cat.built_in ? `/categories/${cat.id}/edit` : undefined}
                  addSubcategoryTo={
                    cat.parent_category_id === null
                      ? `/categories/new?parent_category_id=${cat.id}`
                      : undefined
                  }
                  onMerge={!cat.built_in ? () => openMergeModal(cat.id) : undefined}
                  onDelete={!cat.built_in ? () => setDeleteTarget(cat) : undefined}
                  itemLabel={displayName}
                />
              </div>
            </div>
          );
        })}
      >
        {filteredCategories.map((cat) => {
          const displayName = translateCategoryName(cat.category_name, cat.built_in, locale);
          return (
          <tr key={cat.id} className="hover:bg-muted/30">
            <td className="px-3 py-2.5 text-center font-medium">
              <div className="flex flex-wrap items-center justify-center gap-2">
                <SafeLink to={`/categories/${cat.id}`} className="hover:opacity-90">
                  <span
                    className="rounded px-2 py-0.5 text-xs font-medium"
                    style={{ backgroundColor: cat.colour, color: cat.resolved_text_colour }}
                  >
                    {displayName}
                  </span>
                </SafeLink>
                {cat.parent_category_id !== null && (
                  <Badge variant="outline">Child #{cat.parent_category_id}</Badge>
                )}
              </div>
            </td>
            <td className="px-3 py-2.5 text-center">
              <StatusBadge active={cat.active} />
            </td>
            <td className="px-3 py-2.5 text-right font-mono">
              {cat.rollup_card_transactions_count > 0 ? (
                <SafeLink
                  to={`/card-transactions?category_id=${cat.id}`}
                  className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                >
                  {cat.rollup_card_transactions_count}
                </SafeLink>
              ) : (
                <span className="text-muted-foreground">0</span>
              )}
            </td>
            <td className="px-3 py-2.5 text-right font-mono">
              {formatCents(Number(cat.rollup_card_transactions_total), intlLocale)}
            </td>
            <td className="px-3 py-2.5 text-right font-mono">
              {cat.rollup_cash_transactions_count > 0 ? (
                <SafeLink
                  to={`/cash?category_id=${cat.id}`}
                  className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                >
                  {cat.rollup_cash_transactions_count}
                </SafeLink>
              ) : (
                <span className="text-muted-foreground">0</span>
              )}
            </td>
            <td className="px-3 py-2.5 text-right font-mono">
              {formatCents(Number(cat.rollup_cash_transactions_total), intlLocale)}
            </td>
            <td className="px-3 py-2.5 text-right">
              <TableRowActions
                showTo={`/categories/${cat.id}`}
                editTo={!cat.built_in ? `/categories/${cat.id}/edit` : undefined}
                addSubcategoryTo={
                  cat.parent_category_id === null
                    ? `/categories/new?parent_category_id=${cat.id}`
                    : undefined
                }
                onMerge={!cat.built_in ? () => openMergeModal(cat.id) : undefined}
                onDelete={!cat.built_in ? () => setDeleteTarget(cat) : undefined}
                itemLabel={displayName}
              />
            </td>
          </tr>
          );
        })}
      </DataIndexShell>

      <ModalDialog
        open={mergeModalOpen}
        title={t.categoryMergeTitle}
        onClose={() => setMergeModalOpen(false)}
      >
        {(() => {
          const categoryById = new Map(categories.map((c) => [c.id, c]));
          const formatMergeLabel = (c: CategoryDto) => {
            const ownName = translateCategoryName(c.category_name, c.built_in, locale);
            if (c.parent_category_id === null) return ownName;
            const parent = categoryById.get(c.parent_category_id);
            if (!parent) return ownName;
            const parentName = translateCategoryName(parent.category_name, parent.built_in, locale);
            return `${parentName} → ${ownName}`;
          };
          const mergeOptions = categories
            .filter((c) => !c.built_in)
            .map((c) => ({ value: String(c.id), label: formatMergeLabel(c) }))
            .sort((a, b) => a.label.localeCompare(b.label, intlLocale));
          return (
        <div className="space-y-4 text-sm">
          <div className="grid gap-3 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="merge-source">Source Category</Label>
              <Select
                id="merge-source"
                value={mergeSourceId}
                onValueChange={setMergeSourceId}
                placeholder="Select source..."
                options={[{ value: "", label: "Select source..." }, ...mergeOptions]}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="merge-dest">Destination Category</Label>
              <Select
                id="merge-dest"
                value={mergeDestId}
                onValueChange={setMergeDestId}
                placeholder="Select destination..."
                options={[{ value: "", label: "Select destination..." }, ...mergeOptions]}
              />
            </div>
          </div>

          {mergePlan && (
            <div className="space-y-3">
              <div className="grid grid-cols-2 gap-3 rounded-lg border border-border bg-muted/30 p-3 text-xs sm:grid-cols-4">
                <div>
                  <div className="text-muted-foreground">Outcome</div>
                  <div className="font-semibold">{mergePlan.outcome}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Transfers</div>
                  <div className="font-mono font-semibold">{mergePlan.transfer_count}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Collapses</div>
                  <div className="font-mono font-semibold">{mergePlan.collapse_count}</div>
                </div>
                <div>
                  <div className="text-muted-foreground">Conflicts</div>
                  <div className="font-mono font-semibold">{mergePlan.conflict_count}</div>
                </div>
              </div>
              {mergePlan.reason_code && (
                <div
                  role="alert"
                  className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs font-medium text-destructive"
                >
                  {translateErrorKey(locale, mergePlan.reason_code)}
                </div>
              )}
            </div>
          )}

          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="outline" onClick={() => setMergeModalOpen(false)}>
              {t.closeLabel}
            </Button>
            <Button
              variant="secondary"
              disabled={!mergeSourceId || !mergeDestId || previewMergeMutation.isPending}
              onClick={() => previewMergeMutation.mutate()}
            >
              Preview Merge
            </Button>
            {mergePlan?.outcome === "eligible" && (
              <Button disabled={applyMergeMutation.isPending} onClick={() => applyMergeMutation.mutate()}>
                Confirm Merge
              </Button>
            )}
          </div>
        </div>
          );
        })()}
      </ModalDialog>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.category_name ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
      />
    </>
  );
}
