import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, GitMerge, Pencil, Trash2 } from "lucide-react";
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
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  applyCategoryMergeApi,
  createCategoryApi,
  deleteCategoryApi,
  listCategories,
  previewCategoryMergeApi,
  updateCategoryApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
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

  useEffect(() => {
    if (view === "new") {
      const next = readParentQuery();
      if (next) setParentId(next);
    }
  }, [view, typeof window !== "undefined" ? window.location.search : ""]);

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
    setNotice(
      err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic,
    );
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createCategoryApi({
        category_name: name.trim(),
        colour,
        text_colour_mode: textColourMode,
        text_colour: textColourMode === "manual" ? manualTextColour : undefined,
        parent_category_id: parentId ? Number(parentId) : undefined,
      }),
    onSuccess: () => {
      setName("");
      setNotice(null);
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
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
      if (view === "show") navigate("/categories");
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
      setNotice(plan.reason_code ?? null);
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
    onSuccess: (res) => {
      setMergePlan(null);
      setMergeModalOpen(false);
      setNotice(`Merge ${res.status}`);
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
    return categories.filter((cat) => {
      if (statusFilter === "active" && !cat.active) return false;
      if (statusFilter === "inactive" && cat.active) return false;
      if (q && !cat.category_name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [categories, searchTerm, statusFilter]);

  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const handleSubmit = (e: FormEvent) => {
      e.preventDefault();
      if (!name.trim()) return;
      if (isEdit) updateMutation.mutate();
      else createMutation.mutate();
    };

    return (
      <FormScreenShell
        title={isEdit ? `${t.editLabel}: ${detail?.category_name ?? `#${categoryId}`}` : t.addCategory}
        backTo="/categories"
        errorText={notice}
      >
        <form className="space-y-4" onSubmit={handleSubmit}>
          <div className="grid gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="cat-name">Category Name</Label>
              <Input id="cat-name" value={name} onChange={(e) => setName(e.target.value)} required />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cat-parent">Parent (optional)</Label>
              <select
                id="cat-parent"
                className="w-full rounded-md border border-border bg-background px-3 py-2 text-sm"
                value={parentId}
                onChange={(e) => setParentId(e.target.value)}
              >
                <option value="">Top-level</option>
                {topLevelParents.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.category_name}
                  </option>
                ))}
              </select>
            </div>
            {isEdit && (
              <div className="flex items-end pb-2">
                <label className="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={active}
                    onChange={(e) => setActive(e.target.checked)}
                  />
                  <span>{isPt ? "Ativo" : "Active"}</span>
                </label>
              </div>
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

          <Button
            type="submit"
            disabled={!name.trim() || createMutation.isPending || updateMutation.isPending}
          >
            {isEdit ? t.saveChanges : t.addCategory}
          </Button>
        </form>
      </FormScreenShell>
    );
  }

  if (view === "show") {
    return (
      <FormScreenShell
        title={detail?.category_name ?? t.categoriesHierarchyTitle}
        backTo="/categories"
        errorText={notice}
      >
        {detail ? (
          <div className="space-y-5 text-sm">
            <div className="grid gap-4 sm:grid-cols-3">
              <div>
                <div className="text-xs text-muted-foreground">Category</div>
                <span
                  className="mt-1 inline-block rounded px-2.5 py-0.5 text-xs font-medium"
                  style={{ backgroundColor: detail.colour, color: detail.resolved_text_colour }}
                >
                  {detail.category_name}
                </span>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">Status</div>
                <div className="mt-1">
                  <StatusBadge active={detail.active} />
                </div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">WCAG Contrast</div>
                <div className="font-mono">{detail.colour_contrast_ratio.toFixed(1)}:1</div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">Card Count / Spent</div>
                <div className="flex items-center gap-2 font-mono">
                  {detail.rollup_card_transactions_count > 0 ? (
                    <SafeLink
                      to={`/card-transactions?category_id=${detail.id}`}
                      className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                    >
                      {detail.rollup_card_transactions_count}
                    </SafeLink>
                  ) : (
                    <span>0</span>
                  )}
                  <span className="text-muted-foreground">
                    ({formatCents(Number(detail.rollup_card_transactions_total), intlLocale)})
                  </span>
                </div>
              </div>
              <div>
                <div className="text-xs text-muted-foreground">Cash Count / Spent</div>
                <div className="flex items-center gap-2 font-mono">
                  {detail.rollup_cash_transactions_count > 0 ? (
                    <SafeLink
                      to={`/cash?category_id=${detail.id}`}
                      className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                    >
                      {detail.rollup_cash_transactions_count}
                    </SafeLink>
                  ) : (
                    <span>0</span>
                  )}
                  <span className="text-muted-foreground">
                    ({formatCents(Number(detail.rollup_cash_transactions_total), intlLocale)})
                  </span>
                </div>
              </div>
            </div>
            <div className="flex flex-wrap gap-2 border-t border-border pt-4">
              {!detail.built_in && (
                <SafeLink
                  to={`/categories/${detail.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-input bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
              )}
              {detail.parent_category_id === null && (
                <SafeLink
                  to={`/categories/new?parent_category_id=${detail.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-input bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <FolderPlus className="h-3.5 w-3.5" />
                  {isPt ? "Subcategoria" : "Add subcategory"}
                </SafeLink>
              )}
              {!detail.built_in && (
                <>
                  <Button type="button" variant="outline" size="sm" onClick={() => openMergeModal(detail.id)}>
                    <GitMerge className="h-3.5 w-3.5" />
                    {t.categoryMergeTitle}
                  </Button>
                  <Button type="button" variant="destructive" size="sm" onClick={() => setDeleteTarget(detail)}>
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.deleteItem}
                  </Button>
                </>
              )}
            </div>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">Loading...</p>
        )}
      </FormScreenShell>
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
        extraHeaderActions={
          <Button variant="outline" size="sm" onClick={() => openMergeModal()}>
            <GitMerge className="h-3.5 w-3.5" />
            {t.categoryMergeTitle}
          </Button>
        }
        errorText={notice}
        empty={filteredCategories.length === 0}
        headers={[
          { key: "name", label: isPt ? "Categoria" : "Category" },
          { key: "status", label: "Status", align: "center" },
          { key: "card_count", label: isPt ? "Qtd. Cartão" : "Card Count", align: "right" },
          { key: "card_spent", label: isPt ? "Gasto Cartão" : "Card Spent", align: "right" },
          { key: "cash_count", label: isPt ? "Qtd. Pix" : "Cash Count", align: "right" },
          { key: "cash_spent", label: isPt ? "Gasto Pix" : "Cash Spent", align: "right" },
          { key: "actions", label: "", align: "right" },
        ]}
      >
        {filteredCategories.map((cat) => (
          <tr key={cat.id} className="hover:bg-muted/30">
            <td className="px-3 py-2.5 font-medium">
              <div className="flex flex-wrap items-center gap-2">
                <SafeLink to={`/categories/${cat.id}`} className="hover:opacity-90">
                  <span
                    className="rounded px-2 py-0.5 text-xs font-medium"
                    style={{ backgroundColor: cat.colour, color: cat.resolved_text_colour }}
                  >
                    {cat.category_name}
                  </span>
                </SafeLink>
                {cat.parent_category_id !== null && (
                  <Badge variant="outline">Child #{cat.parent_category_id}</Badge>
                )}
                <span className="text-[11px] text-muted-foreground">
                  {cat.colour_contrast_ratio.toFixed(1)}:1
                </span>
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
                itemLabel={cat.category_name}
              />
            </td>
          </tr>
        ))}
      </DataIndexShell>

      <ModalDialog
        open={mergeModalOpen}
        title={t.categoryMergeTitle}
        onClose={() => setMergeModalOpen(false)}
      >
        <div className="space-y-4 text-sm">
          <div className="grid gap-3 md:grid-cols-2">
            <div className="space-y-1">
              <Label htmlFor="merge-source">Source Category</Label>
              <select
                id="merge-source"
                className="w-full rounded-md border border-border bg-background px-3 py-2 text-sm"
                value={mergeSourceId}
                onChange={(e) => setMergeSourceId(e.target.value)}
              >
                <option value="">Select source...</option>
                {categories
                  .filter((c) => !c.built_in)
                  .map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.category_name}
                    </option>
                  ))}
              </select>
            </div>
            <div className="space-y-1">
              <Label htmlFor="merge-dest">Destination Category</Label>
              <select
                id="merge-dest"
                className="w-full rounded-md border border-border bg-background px-3 py-2 text-sm"
                value={mergeDestId}
                onChange={(e) => setMergeDestId(e.target.value)}
              >
                <option value="">Select destination...</option>
                {categories
                  .filter((c) => !c.built_in)
                  .map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.category_name}
                    </option>
                  ))}
              </select>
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
              {mergePlan.reason_code && <Badge variant="destructive">{mergePlan.reason_code}</Badge>}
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
