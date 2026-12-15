import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  ApiClientError,
  createBudgetsApi,
  createCategoryApi,
  createEntityApi,
  deleteBudgetApi,
  listBudgets,
  listCategories,
  listEntities,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function BudgetsPage() {
  const queryClient = useQueryClient();
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const [newCatName, setNewCatName] = useState("");
  const [newEntName, setNewEntName] = useState("");
  const [year, setYear] = useState(() => String(new Date().getFullYear()));
  const [month, setMonth] = useState(() => String(new Date().getMonth() + 1));
  const [valueCents, setValueCents] = useState(-50000);
  const [inclusive, setInclusive] = useState(true);
  const [firstOnly, setFirstOnly] = useState(false);
  const [categoryIds, setCategoryIds] = useState<number[]>([]);
  const [entityIds, setEntityIds] = useState<number[]>([]);
  const [errorText, setErrorText] = useState<string | null>(null);

  const budgetsQuery = useQuery({
    queryKey: ["budgets"],
    queryFn: () => listBudgets(),
  });
  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });

  const handleApiError = (err: unknown) => {
    if (err instanceof ApiClientError) {
      setErrorText(translateErrorKey(locale, err.body.error_key));
    } else {
      setErrorText(translateErrorKey(locale));
    }
  };

  const catMutation = useMutation({
    mutationFn: () => createCategoryApi({ category_name: newCatName.trim() }),
    onSuccess: async () => {
      setErrorText(null);
      setNewCatName("");
      await queryClient.invalidateQueries({ queryKey: ["categories"] });
    },
    onError: handleApiError,
  });

  const entMutation = useMutation({
    mutationFn: () => createEntityApi({ entity_name: newEntName.trim() }),
    onSuccess: async () => {
      setErrorText(null);
      setNewEntName("");
      await queryClient.invalidateQueries({ queryKey: ["entities"] });
    },
    onError: handleApiError,
  });

  const budgetMutation = useMutation({
    mutationFn: () =>
      createBudgetsApi({
        year: Number(year),
        month: Number(month),
        value: Number(valueCents),
        inclusive,
        first_installment_only: firstOnly,
        category_ids: categoryIds,
        entity_ids: entityIds,
      }),
    onSuccess: async () => {
      setErrorText(null);
      await queryClient.invalidateQueries({ queryKey: ["budgets"] });
    },
    onError: handleApiError,
  });

  const toggleNumber = (list: number[], setList: (next: number[]) => void, id: number) => {
    setList(list.includes(id) ? list.filter((item) => item !== id) : [...list, id]);
  };

  const handleCreateBudget = (e: FormEvent) => {
    e.preventDefault();
    budgetMutation.mutate();
  };

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-4 py-8">
      {errorText && (
        <Badge variant="destructive" className="w-full justify-start py-1.5">
          {errorText}
        </Badge>
      )}

      <Card>
        <CardHeader>
          <CardTitle>{t.categoriesTitle}</CardTitle>
        </CardHeader>
        <CardContent className="grid gap-3 sm:grid-cols-2">
          <div className="flex gap-2">
            <Input
              placeholder={t.addCategory}
              value={newCatName}
              onChange={(e) => setNewCatName(e.target.value)}
            />
            <Button
              type="button"
              variant="outline"
              onClick={() => newCatName.trim() && catMutation.mutate()}
            >
              {t.addCategory}
            </Button>
          </div>
          <div className="flex gap-2">
            <Input
              placeholder={t.addEntity}
              value={newEntName}
              onChange={(e) => setNewEntName(e.target.value)}
            />
            <Button
              type="button"
              variant="outline"
              onClick={() => newEntName.trim() && entMutation.mutate()}
            >
              {t.addEntity}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t.budgetsTitle}</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <form className="grid gap-3 sm:grid-cols-4" onSubmit={handleCreateBudget}>
            <div className="space-y-1">
              <Label htmlFor="b-year">Year</Label>
              <Input id="b-year" type="number" value={year} onChange={(e) => setYear(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label htmlFor="b-month">Month</Label>
              <Input
                id="b-month"
                type="number"
                min={1}
                max={12}
                value={month}
                onChange={(e) => setMonth(e.target.value)}
              />
            </div>
            <div className="space-y-1 sm:col-span-2">
              <CurrencyInput
                id="b-val"
                label={t.amountLabel}
                valueCents={valueCents}
                onChangeCents={setValueCents}
                forceExpense
              />
            </div>
            <div className="flex flex-wrap items-center gap-4 text-sm sm:col-span-4">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={inclusive}
                  onChange={(e) => setInclusive(e.target.checked)}
                />
                <span>{t.inclusiveLabel}</span>
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={firstOnly}
                  onChange={(e) => setFirstOnly(e.target.checked)}
                />
                <span>{t.firstInstallmentOnlyLabel}</span>
              </label>
            </div>
            <div className="flex flex-wrap gap-2 text-xs sm:col-span-4">
              {categoriesQuery.data?.categories.map((cat) => (
                <button
                  key={`bc-${cat.id}`}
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
              {entitiesQuery.data?.entities.map((ent) => (
                <button
                  key={`be-${ent.id}`}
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
            <div>
              <Button type="submit" disabled={budgetMutation.isPending}>
                {t.createBudget}
              </Button>
            </div>
          </form>

          <ul className="divide-y divide-border rounded-md border border-border text-sm">
            {budgetsQuery.data?.budgets.map((b) => (
              <li key={b.id} className="flex flex-wrap items-center justify-between gap-2 p-3">
                <div>
                  <div className="font-medium">
                    {b.description}{" "}
                    <Badge variant="outline">
                      {String(b.month).padStart(2, "0")}/{b.year}
                    </Badge>
                  </div>
                  <div className="text-xs text-muted-foreground">
                    Limit: {formatCents(b.value, intlLocale)} · {t.remainingLabel}:{" "}
                    {formatCents(b.remaining_value, intlLocale)}
                  </div>
                </div>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => {
                    void deleteBudgetApi(b.id)
                      .then(() => queryClient.invalidateQueries({ queryKey: ["budgets"] }))
                      .catch(handleApiError);
                  }}
                >
                  {t.deleteItem}
                </Button>
              </li>
            ))}
          </ul>
        </CardContent>
      </Card>
    </main>
  );
}
