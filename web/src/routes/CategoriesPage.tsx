import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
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

export function CategoriesPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const queryClient = useQueryClient();

  const [name, setName] = useState("");
  const [colour, setColour] = useState("#0f172a");
  const [parentId, setParentId] = useState("");
  const [mergeSourceId, setMergeSourceId] = useState("");
  const [mergeDestId, setMergeDestId] = useState("");
  const [mergePlan, setMergePlan] = useState<CategoryMergePlanDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const catQuery = useQuery({
    queryKey: ["categories"],
    queryFn: () => listCategories(),
  });

  const categories = catQuery.data?.categories ?? [];
  const topLevelParents = categories.filter((c) => c.parent_category_id === null);

  const onErr = (err: unknown) => {
    setNotice(err instanceof ApiClientError ? translateErrorKey(locale, err.body.error_key) : t.errors.generic);
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createCategoryApi({
        category_name: name.trim(),
        colour,
        parent_category_id: parentId ? Number(parentId) : undefined,
      }),
    onSuccess: () => {
      setName("");
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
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
      previewCategoryMergeApi(Number(mergeSourceId), { destination_id: Number(mergeDestId) }),
    onSuccess: (plan) => {
      setMergePlan(plan);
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
      setNotice(`Merge ${res.status}`);
      void queryClient.invalidateQueries({ queryKey: ["categories"] });
    },
    onError: onErr,
  });

  return (
    <div className="space-y-6">
      <Card>
        <CardHeader>
          <CardTitle>{t.categoriesHierarchyTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          {notice && (
            <p className="text-sm text-destructive" role="status">
              {notice}
            </p>
          )}
          <div className="grid gap-3 md:grid-cols-4">
            <div className="space-y-1">
              <Label htmlFor="cat-name">Category Name</Label>
              <Input id="cat-name" value={name} onChange={(e) => setName(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cat-colour">Hex Colour</Label>
              <Input id="cat-colour" value={colour} onChange={(e) => setColour(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label htmlFor="cat-parent">Parent (optional)</Label>
              <select
                id="cat-parent"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
              <Button disabled={!name.trim() || createMutation.isPending} onClick={() => createMutation.mutate()}>
                {t.addCategory}
              </Button>
            </div>
          </div>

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
                  {cat.parent_category_id && <Badge variant="secondary">Child #{cat.parent_category_id}</Badge>}
                  {!cat.active && <Badge variant="destructive">Inactive</Badge>}
                  <span className="text-xs text-muted-foreground">
                    Contrast {cat.colour_contrast_ratio.toFixed(1)}:1 | Cash rollup{" "}
                    {formatCents(Number(cat.rollup_cash_transactions_total))}
                  </span>
                </div>
                {!cat.built_in && (
                  <div className="flex gap-2">
                    <Button variant="secondary" size="sm" onClick={() => toggleActiveMutation.mutate(cat)}>
                      {cat.active ? "Deactivate" : "Activate"}
                    </Button>
                    <Button variant="outline" size="sm" onClick={() => deleteMutation.mutate(cat.id)}>
                      {t.deleteItem}
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t.categoryMergeTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-3 md:grid-cols-3">
            <div className="space-y-1">
              <Label htmlFor="merge-source">Source Category</Label>
              <select
                id="merge-source"
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
                className="w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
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
            <div className="flex items-end gap-2">
              <Button
                variant="secondary"
                disabled={!mergeSourceId || !mergeDestId}
                onClick={() => previewMergeMutation.mutate()}
              >
                Preview Merge
              </Button>
              {mergePlan?.outcome === "eligible" && (
                <Button onClick={() => applyMergeMutation.mutate()}>Confirm Merge</Button>
              )}
            </div>
          </div>
          {mergePlan && (
            <div className="rounded bg-muted/50 p-3 text-xs">
              Outcome: <strong>{mergePlan.outcome}</strong> | Transfers: {mergePlan.transfer_count} |
              Collapses: {mergePlan.collapse_count} | Conflicts: {mergePlan.conflict_count}
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
