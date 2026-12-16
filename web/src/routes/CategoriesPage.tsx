import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { ColourPickerField } from "@/components/ColourPickerField";
import { ModalDialog } from "@/components/ModalDialog";
import { FormScreenShell, IndexActionLink, useSafeNavigate } from "@/components/ScreenChrome";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
import type { CategoryMergePlanDto } from "@/types/generated/CategoryMergePlanDto";
import type { TextColourMode } from "@/types/generated/TextColourMode";

export function CategoriesPage({ view = "index" }: { view?: "index" | "new" } = {}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();

  const [name, setName] = useState("");
  const [colour, setColour] = useState("#0f172a");
  const [textColourMode, setTextColourMode] = useState<TextColourMode>("automatic");
  const [manualTextColour, setManualTextColour] = useState("#ffffff");
  const [parentId, setParentId] = useState("");
  const [mergeSourceId, setMergeSourceId] = useState("");
  const [mergeDestId, setMergeDestId] = useState("");
  const [mergePlan, setMergePlan] = useState<CategoryMergePlanDto | null>(null);
  const [mergeModalOpen, setMergeModalOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const catQuery = useQuery({
    queryKey: ["categories"],
    queryFn: () => listCategories(),
  });

  const categories = Array.isArray(catQuery.data?.categories)
    ? catQuery.data.categories
    : [];
  const topLevelParents = categories.filter((c) => c.parent_category_id === null);

  const onErr = (err: unknown) => {
    setNotice(
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic,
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
      if (view === "new") navigate("/categories");
    },
    onError: onErr,
  });

  const toggleActiveMutation = useMutation({
    mutationFn: (item: { id: number; active: boolean }) =>
      updateCategoryApi(item.id, { active: !item.active }),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
    },
    onError: onErr,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteCategoryApi(id),
    onSuccess: () => {
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
    },
    onError: onErr,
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

  if (view === "new") {
    return (
      <FormScreenShell title={t.addCategory} backTo="/categories" errorText={notice}>
        <div className="space-y-4">
          <div className="grid gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="cat-name">Category Name</Label>
              <Input id="cat-name" value={name} onChange={(e) => setName(e.target.value)} />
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
            <div className="flex items-end">
              <Button
                disabled={!name.trim() || createMutation.isPending}
                onClick={() => createMutation.mutate()}
              >
                {t.addCategory}
              </Button>
            </div>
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
        </div>
      </FormScreenShell>
    );
  }

  return (
    <div className="w-full space-y-6">
      <Card>
        <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
          <CardTitle>{t.categoriesHierarchyTitle}</CardTitle>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                setMergePlan(null);
                setMergeModalOpen(true);
              }}
            >
              {t.categoryMergeTitle}
            </Button>
            <IndexActionLink to="/categories/new" label={t.newCategory} />
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          {notice && (
            <p className="text-sm text-destructive" role="status">
              {notice}
            </p>
          )}

          <div className="space-y-2">
            {categories.map((cat) => (
              <div
                key={cat.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
              >
                <div className="flex items-center gap-3">
                  <span
                    className="rounded px-2 py-0.5 text-xs font-medium"
                    style={{ backgroundColor: cat.colour, color: cat.resolved_text_colour }}
                  >
                    {cat.category_name}
                  </span>
                  {cat.parent_category_id && (
                    <Badge variant="secondary">Child #{cat.parent_category_id}</Badge>
                  )}
                  {!cat.active && <Badge variant="destructive">Inactive</Badge>}
                  <span className="text-xs text-muted-foreground">
                    Contrast {cat.colour_contrast_ratio.toFixed(1)}:1 | Cash rollup{" "}
                    {formatCents(Number(cat.rollup_cash_transactions_total))}
                  </span>
                </div>
                {!cat.built_in && (
                  <div className="flex gap-2">
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => toggleActiveMutation.mutate(cat)}
                    >
                      {cat.active ? "Deactivate" : "Activate"}
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => deleteMutation.mutate(cat.id)}
                    >
                      {t.deleteItem}
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </CardContent>
      </Card>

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
              {mergePlan.reason_code && (
                <Badge variant="destructive">{mergePlan.reason_code}</Badge>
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
              <Button
                disabled={applyMergeMutation.isPending}
                onClick={() => applyMergeMutation.mutate()}
              >
                Confirm Merge
              </Button>
            )}
          </div>
        </div>
      </ModalDialog>
    </div>
  );
}
