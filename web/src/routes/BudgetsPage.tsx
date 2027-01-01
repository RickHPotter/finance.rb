import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowLeft,
  Calculator,
  CalendarDays,
  Copy,
  History,
  ListFilter,
  Pencil,
  Plus,
  Tags,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { AllocationMutationModal } from "@/components/AllocationMutationModal";
import { BudgetPerformanceCard, BudgetTableRowPair, computeBudgetMetrics } from "@/components/BudgetPerformanceCard";
import { BulkSelectionControls } from "@/components/BulkActionBar";
import {
  buildAvailableYears,
  buildCategoryOptions,
  buildCountsByMonthForYear,
  FloatingTotalBookmark,
  resolveRowColorMode,
  useShiftKeyHeld,
} from "@/components/CardTransactionWidgets";
import { CurrencyInput } from "@/components/CurrencyInput";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { EntityAvatar } from "@/components/EntityAvatar";
import { ActiveStatusCard, FormActionRow, OutdoorInput } from "@/components/FormPrimitives";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { ModalDialog } from "@/components/ModalDialog";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { ShowDashboardShell, ShowSectionCard, ShowStatCard } from "@/components/ShowDashboard";
import { TransactionQuickJump, type QuickJumpField } from "@/components/transaction-form/TransactionQuickJump";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  bulkBudgetsApi,
  createBudgetsApi,
  deleteBudgetApi,
  fetchBudget,
  listBudgets,
  listCategories,
  listEntities,
  updateBudgetApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import { useIsMobile } from "@/lib/use-is-mobile";
import type { BudgetDto } from "@/types/generated/BudgetDto";

function readBudgetDuplicateId(): number | undefined {
  if (typeof window === "undefined") return undefined;
  const raw = new URLSearchParams(window.location.search).get("duplicate_from");
  return raw && Number.isFinite(Number(raw)) ? Number(raw) : undefined;
}

export function BudgetsPage({
  view = "index",
  budgetId,
}: {
  view?: "index" | "new" | "show" | "edit";
  budgetId?: number;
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
  const duplicateFrom = view === "new" ? readBudgetDuplicateId() : undefined;

  // #index filter & period state
  const [search, setSearch] = useState("");
  const [filterCategoryIds, setFilterCategoryIds] = useState<string[]>([]);
  const [filterEntityIds, setFilterEntityIds] = useState<string[]>([]);
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [periodMode, setPeriodMode] = useState<"default" | "custom" | "all">("default");
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[]>([]);
  const [showMonthGrid, setShowMonthGrid] = useState(true);

  const [checkedIds, setCheckedIds] = useState<number[]>([]);
  const lastAnchorIdRef = useRef<number | null>(null);
  const shiftPressedRef = useShiftKeyHeld();
  const [allocationsOpen, setAllocationsOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<BudgetDto | null>(null);
  const [showDeleteOpen, setShowDeleteOpen] = useState(false);

  // #new / #edit form state
  const [year, setYear] = useState(() => String(new Date().getFullYear()));
  const [month, setMonth] = useState(() => String(new Date().getMonth() + 1));
  const [selectedNewMonths, setSelectedNewMonths] = useState<string[]>(() => {
    const now = new Date();
    return [`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`];
  });
  const [valueCents, setValueCents] = useState(0);
  const [initialValueCents, setInitialValueCents] = useState<number | null>(null);
  const [inclusive, setInclusive] = useState(false);
  const [firstOnly, setFirstOnly] = useState(false);
  const [active, setActive] = useState(true);
  const [formCategoryIds, setFormCategoryIds] = useState<string[]>([]);
  const [formEntityIds, setFormEntityIds] = useState<string[]>([]);
  const [adjustModalOpen, setAdjustModalOpen] = useState(false);
  const [adjustDeltaCents, setAdjustDeltaCents] = useState(0);
  const [listModalOpen, setListModalOpen] = useState(false);
  const [listModalTab, setListModalTab] = useState<"all" | "card" | "cash" | "exchange">("all");
  const [valueFocusTrigger, setValueFocusTrigger] = useState(0);
  const [errorText, setErrorText] = useState<string | null>(null);
  const budgetFormRef = useRef<HTMLFormElement | null>(null);

  const categoriesQuery = useQuery({ queryKey: ["categories"], queryFn: listCategories });
  const entitiesQuery = useQuery({ queryKey: ["entities"], queryFn: listEntities });

  const detailTargetId = view === "show" || view === "edit" ? budgetId : duplicateFrom;
  const detailQuery = useQuery({
    queryKey: ["budget", detailTargetId],
    queryFn: () => fetchBudget(detailTargetId!),
    enabled: detailTargetId !== undefined,
  });

  useEffect(() => {
    const b = detailQuery.data;
    if (!b) return;
    if (view === "edit" || (view === "new" && duplicateFrom !== undefined)) {
      setYear(String(b.year));
      setMonth(String(b.month));
      setSelectedNewMonths([`${b.year}-${String(b.month).padStart(2, "0")}`]);
      setValueCents(b.value);
      setInitialValueCents(b.value);
      setInclusive(b.inclusive);
      setFirstOnly(b.first_installment_only);
      setActive(b.active);
      setFormCategoryIds(b.category_ids.map(String));
      setFormEntityIds(b.entity_ids.map(String));
    }
  }, [detailQuery.data, view, duplicateFrom]);

  const budgetsQuery = useQuery({
    queryKey: [
      "budgets",
      search,
      filterCategoryIds,
      filterEntityIds,
      periodMode,
      selectedMonthYears,
    ],
    enabled: view === "index",
    queryFn: () =>
      listBudgets({
        use_default_period: periodMode === "default",
        all_month_years: periodMode === "all",
        month_years: periodMode === "custom" ? selectedMonthYears : undefined,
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

  const indexData = budgetsQuery.data;
  const budgets = Array.isArray(indexData?.budgets) ? indexData.budgets : [];
  const totalFilteredCents = indexData?.total_filtered_cents ?? 0;

  const effectiveActiveMonthYears = useMemo(() => {
    if (periodMode === "custom") return selectedMonthYears;
    if (periodMode === "all") return [];
    return indexData?.active_month_years ?? [];
  }, [periodMode, selectedMonthYears, indexData?.active_month_years]);

  useEffect(() => {
    if (periodMode !== "default") return;
    const anchor = indexData?.active_month_years?.[0] ?? indexData?.default_month_years?.[0];
    if (anchor && anchor > 190000) {
      setFilterYear(Math.floor(anchor / 100));
    }
  }, [periodMode, indexData?.active_month_years, indexData?.default_month_years]);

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
      rows: BudgetDto[];
      totalCents: number;
    }> = [];
    const idxByPeriod = new Map<number, number>();
    for (const b of budgets) {
      const my = b.year * 100 + b.month;
      let idx = idxByPeriod.get(my);
      if (idx === undefined) {
        idx = groups.length;
        idxByPeriod.set(my, idx);
        groups.push({ monthYear: my, year: b.year, month: b.month, rows: [], totalCents: 0 });
      }
      groups[idx].rows.push(b);
      groups[idx].totalCents += b.value;
    }
    return groups;
  }, [budgets]);

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const invalidateBudgetQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["budgets"] });
    if (budgetId !== undefined) {
      await queryClient.invalidateQueries({ queryKey: ["budget", budgetId] });
    }
  };

  const saveMutation = useMutation({
    mutationFn: async () => {
      const parsedCats = formCategoryIds.map(Number).filter((n) => Number.isFinite(n));
      const parsedEnts = formEntityIds.map(Number).filter((n) => Number.isFinite(n));
      if (view === "edit" && budgetId !== undefined) {
        return updateBudgetApi(budgetId, {
          year: Number(year),
          month: Number(month),
          value: Number(valueCents),
          inclusive,
          first_installment_only: firstOnly,
          active,
          category_ids: parsedCats,
          entity_ids: parsedEnts,
        });
      }
      const parsedMonthYears = selectedNewMonths
        .map((item) => {
          const [yStr, mStr] = item.split("-");
          const yNum = Number(yStr);
          const mNum = Number(mStr);
          return Number.isFinite(yNum) && Number.isFinite(mNum) && mNum >= 1 && mNum <= 12
            ? { year: yNum, month: mNum }
            : null;
        })
        .filter((x): x is { year: number; month: number } => x !== null);
      const primary = parsedMonthYears[0] ?? { year: Number(year), month: Number(month) };
      return createBudgetsApi({
        year: primary.year,
        month: primary.month,
        month_years: parsedMonthYears.length > 0 ? parsedMonthYears : undefined,
        value: Number(valueCents),
        inclusive,
        first_installment_only: firstOnly,
        category_ids: parsedCats,
        entity_ids: parsedEnts,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(
        view === "edit"
          ? isPt
            ? "Orçamento atualizado."
            : "Budget updated."
          : isPt
            ? "Orçamento criado."
            : "Budget created.",
      );
      await invalidateBudgetQueries();
      navigate("/budgets");
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteBudgetApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      setShowDeleteOpen(false);
      notifySuccess(isPt ? "Orçamento excluído." : "Budget deleted.");
      await invalidateBudgetQueries();
      if (view === "show" || view === "edit") {
        navigate("/budgets");
      }
    },
    onError: handleApiError,
  });

  const bulkMutation = useMutation({
    mutationFn: (action: string) => bulkBudgetsApi({ ids: checkedIds, action }),
    onSuccess: async (_data, action) => {
      setErrorText(null);
      setCheckedIds([]);
      notifySuccess(
        action === "destroy"
          ? isPt
            ? "Orçamentos excluídos."
            : "Budgets deleted."
          : isPt
            ? "Orçamentos atualizados."
            : "Budgets updated.",
      );
      await invalidateBudgetQueries();
    },
    onError: handleApiError,
  });

  const toggleCheckedRow = (id: number, checked: boolean, shiftHeld: boolean) => {
    const visible = groupedByPeriod.flatMap((g) => g.rows);
    const currentIdx = visible.findIndex((r) => r.id === id);
    const anchorIdx =
      lastAnchorIdRef.current !== null
        ? visible.findIndex((r) => r.id === lastAnchorIdRef.current)
        : -1;

    if ((shiftHeld || shiftPressedRef.current) && currentIdx !== -1 && anchorIdx !== -1) {
      const start = Math.min(anchorIdx, currentIdx);
      const end = Math.max(anchorIdx, currentIdx);
      const rangeIds = visible.slice(start, end + 1).map((r) => r.id);
      setCheckedIds((prev) => {
        const next = new Set(prev);
        for (const item of rangeIds) {
          if (checked) next.add(item);
          else next.delete(item);
        }
        return Array.from(next);
      });
    } else {
      setCheckedIds((prev) =>
        checked ? (prev.includes(id) ? prev : [...prev, id]) : prev.filter((x) => x !== id),
      );
    }
    lastAnchorIdRef.current = id;
  };

  // --- Dedicated #new / #edit view ---
  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const selectedCategories = formCategoryIds
      .map((id) => categories.find((c) => String(c.id) === id))
      .filter((c): c is NonNullable<typeof c> => Boolean(c));
    const selectedEntities = formEntityIds
      .map((id) => entities.find((e) => String(e.id) === id))
      .filter((e): e is NonNullable<typeof e> => Boolean(e));

    const catPart =
      selectedCategories.length > 0
        ? `[ ${selectedCategories.map((c) => translateCategoryName(c.category_name, c.built_in, locale)).join(", ")} ]`
        : "";
    const entPart =
      selectedEntities.length > 0
        ? `( ${selectedEntities.map((e) => e.entity_name).join(", ")} )`
        : "";
    const autoDescription =
      catPart && entPart
        ? `${catPart} ${inclusive ? "&&" : "||"} ${entPart}`
        : catPart || entPart || detailQuery.data?.description || "";

    const monthYearOptions: SelectOption[] = (() => {
      const now = new Date();
      const baseYear = now.getFullYear();
      const baseMonth = now.getMonth() + 1;
      const items: SelectOption[] = [];
      for (const y of [baseYear, baseYear + 1]) {
        for (let m = 1; m <= 12; m += 1) {
          if (y === baseYear && m < baseMonth) continue;
          const key = `${y}-${String(m).padStart(2, "0")}`;
          const label = new Intl.DateTimeFormat(intlLocale, {
            month: "long",
            year: "numeric",
          }).format(new Date(y, m - 1, 1));
          items.push({ value: key, label: `${label} (${key})` });
        }
      }
      for (const chosen of selectedNewMonths) {
        if (!items.some((opt) => opt.value === chosen)) {
          const [yStr, mStr] = chosen.split("-");
          const yNum = Number(yStr);
          const mNum = Number(mStr);
          const label =
            Number.isFinite(yNum) && Number.isFinite(mNum) && mNum >= 1 && mNum <= 12
              ? new Intl.DateTimeFormat(intlLocale, {
                  month: "long",
                  year: "numeric",
                }).format(new Date(yNum, mNum - 1, 1))
              : chosen;
          items.unshift({ value: chosen, label: `${label} (${chosen})` });
        }
      }
      return items;
    })();

    const editMonthValue = `${year}-${String(Math.max(1, Math.min(12, Number(month) || 1))).padStart(2, "0")}`;
    const projectedRemainingCents = isEdit
      ? (detailQuery.data?.remaining_value ?? valueCents) + (valueCents - (initialValueCents ?? valueCents))
      : valueCents;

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
        label: isPt ? "Período" : "Period",
        targetId: isEdit ? "b-month-year" : "b-month-years",
        focus: () => {
          if (isEdit) document.getElementById("b-month-year")?.focus();
          else focusTriggerButton("b-month-years");
        },
      },
      {
        key: "2",
        label: t.amountLabel,
        targetId: "b-val",
        focus: () => setValueFocusTrigger((n) => n + 1),
      },
      {
        key: "3",
        label: t.subCategories,
        targetId: "b-categories",
        focus: () => focusTriggerButton("b-categories"),
      },
      {
        key: "4",
        label: t.subEntities,
        targetId: "b-entities",
        focus: () => focusTriggerButton("b-entities"),
      },
    ];

    return (
      <FormScreenShell
        mode={isEdit ? "edit" : duplicateFrom ? "duplicate" : "new"}
        backTo="/budgets"
        errorText={errorText}
      >
        <div className="space-y-4">
          <form
            ref={budgetFormRef}
            className="space-y-4"
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveMutation.mutate();
            }}
          >
            <OutdoorInput
              aria-label={t.descriptionLabel}
              value={autoDescription}
              readOnly
              tabIndex={-1}
              blinkPlaceholder={false}
              className="cursor-default select-none caret-transparent focus-visible:ring-0"
              onMouseDown={(e) => e.preventDefault()}
              placeholder={
                isPt
                  ? "Descrição gerada automaticamente por categorias e entidades..."
                  : "Auto-generated from selected categories and entities..."
              }
            />

            <div className="grid items-end gap-3 sm:grid-cols-12">
              <div className="space-y-1 sm:col-span-4">
                <Label htmlFor={isEdit ? "b-month-year" : "b-month-years"}>
                  {isPt ? "Mês / Ano" : "Month / Year"}
                </Label>
                {isEdit ? (
                  <Input
                    id="b-month-year"
                    type="month"
                    className="rounded-sm font-mono"
                    value={editMonthValue}
                    onChange={(e) => {
                      const [yStr, mStr] = e.target.value.split("-");
                      if (yStr && mStr) {
                        setYear(yStr);
                        setMonth(String(Number(mStr)));
                      }
                    }}
                  />
                ) : (
                  <MultiSelect
                    id="b-month-years"
                    ariaLabel={isPt ? "Meses" : "Month / Year"}
                    placeholder={isPt ? "Selecionar meses..." : "Select months..."}
                    values={selectedNewMonths}
                    onValuesChange={(next) => {
                      setSelectedNewMonths(next);
                      if (next[0]) {
                        const [yStr, mStr] = next[0].split("-");
                        if (yStr && mStr) {
                          setYear(yStr);
                          setMonth(String(Number(mStr)));
                        }
                      }
                    }}
                    options={monthYearOptions}
                    searchable
                    triggerClassName="rounded-sm"
                    selectAllLabel={t.allMonths}
                    searchPlaceholder={t.searchPlaceholder}
                    emptyText={isPt ? "Sem opções" : "No options"}
                    selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
                  />
                )}
              </div>

              <div className="sm:col-span-4">
                <CurrencyInput
                  id="b-val"
                  label={t.amountLabel}
                  valueCents={valueCents}
                  onChangeCents={setValueCents}
                  forceExpense
                  compactSign
                  focusTrigger={valueFocusTrigger}
                  inputClassName="rounded-sm"
                  endAdornment={
                    <Button
                      type="button"
                      variant="outline"
                      className="h-10 w-10 shrink-0 rounded-l-none rounded-r-sm border-l-0 px-0"
                      title={isPt ? "Ajustar valor" : "Adjust value"}
                      onClick={() => {
                        setAdjustDeltaCents(0);
                        setAdjustModalOpen(true);
                      }}
                    >
                      <Calculator className="h-4 w-4" />
                    </Button>
                  }
                />
              </div>

              <div className="sm:col-span-4">
                <CurrencyInput
                  id="b-remaining"
                  label={isPt ? "Valor Restante" : "Remaining Value"}
                  valueCents={projectedRemainingCents}
                  onChangeCents={() => {}}
                  disabled
                  forceExpense
                  compactSign
                  inputClassName="rounded-sm bg-muted/60 text-muted-foreground"
                />
              </div>
            </div>

            <div className="grid items-stretch gap-4 md:grid-cols-2">
              <div className="flex flex-col gap-2 rounded-sm border border-border bg-card p-3">
                <Label htmlFor="b-categories">{t.subCategories}</Label>
                <MultiSelect
                  id="b-categories"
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
                <div className="flex min-h-10 flex-wrap gap-1.5 pt-1">
                  {selectedCategories.length === 0 ? (
                    <span className="text-xs text-muted-foreground">
                      {isPt ? "Nenhuma categoria selecionada." : "No categories selected."}
                    </span>
                  ) : (
                    selectedCategories.map((cat) => (
                      <span
                        key={cat.id}
                        className="inline-flex h-7 items-center gap-1 rounded-sm px-2 text-xs font-semibold leading-none"
                        style={{
                          backgroundColor: cat.colour || "#e2e8f0",
                          color: cat.resolved_text_colour || "#0f172a",
                        }}
                      >
                        <Tags className="h-3 w-3" />
                        <span>{translateCategoryName(cat.category_name, cat.built_in, locale)}</span>
                        <button
                          type="button"
                          aria-label={`Remove ${cat.category_name}`}
                          className="ml-0.5 rounded-sm opacity-80 hover:opacity-100"
                          onClick={() =>
                            setFormCategoryIds((prev) => prev.filter((id) => id !== String(cat.id)))
                          }
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </span>
                    ))
                  )}
                </div>
              </div>

              <div className="flex flex-col gap-2 rounded-sm border border-border bg-card p-3">
                <Label htmlFor="b-entities">{t.subEntities}</Label>
                <MultiSelect
                  id="b-entities"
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
                <div className="flex min-h-10 flex-wrap gap-1.5 pt-1">
                  {selectedEntities.length === 0 ? (
                    <span className="text-xs text-muted-foreground">
                      {isPt ? "Nenhuma entidade selecionada." : "No entities selected."}
                    </span>
                  ) : (
                    selectedEntities.map((ent) => (
                      <span
                        key={ent.id}
                        className="inline-flex h-7 items-center gap-1.5 rounded-sm border border-border bg-muted/60 px-2 text-xs font-semibold leading-none text-foreground"
                      >
                        <EntityAvatar
                          name={ent.entity_name}
                          avatarName={ent.avatar_name}
                          avatarAttachmentId={ent.avatar_attachment_id}
                          sizeClass="h-4 w-4"
                          iconClass="h-2.5 w-2.5"
                          alt=""
                        />
                        <span>{ent.entity_name}</span>
                        <button
                          type="button"
                          aria-label={`Remove ${ent.entity_name}`}
                          className="ml-0.5 rounded-sm opacity-70 hover:opacity-100"
                          onClick={() =>
                            setFormEntityIds((prev) => prev.filter((id) => id !== String(ent.id)))
                          }
                        >
                          <X className="h-3 w-3" />
                        </button>
                      </span>
                    ))
                  )}
                </div>
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-3">
              <ActiveStatusCard
                id="b-inclusive"
                cardId="b-inclusive-card"
                label={t.inclusiveLabel}
                checked={inclusive}
                onChange={setInclusive}
                activeLabel={isPt ? "Inclusivo" : "Inclusive"}
                inactiveLabel={isPt ? "Exclusivo" : "Exclusive"}
              />
              <ActiveStatusCard
                id="b-first-only"
                cardId="b-first-only-card"
                label={t.firstInstallmentOnlyLabel}
                checked={firstOnly}
                onChange={setFirstOnly}
                activeLabel={isPt ? "Sim" : "Yes"}
                inactiveLabel={isPt ? "Não" : "No"}
              />
              <ActiveStatusCard
                id="b-active"
                cardId="b-active-card"
                label={isPt ? "Ativo" : "Active"}
                checked={isEdit ? active : true}
                onChange={setActive}
                disabled={!isEdit}
              />
            </div>

            <FormActionRow
              submitting={saveMutation.isPending}
              deleting={deleteMutation.isPending}
              submitLabel={isEdit ? t.saveChanges : t.createBudget}
              onDelete={isEdit ? () => setShowDeleteOpen(true) : undefined}
              extraActions={
                isEdit && budgetId !== undefined ? (
                  <>
                    <SafeLink
                      to={`/budgets/new?duplicate_from=${budgetId}`}
                      className="inline-flex h-10 items-center justify-center gap-1.5 rounded-sm border border-border bg-background px-4 text-sm font-semibold hover:bg-accent"
                    >
                      <Copy className="h-4 w-4" />
                      <span>{isPt ? "Duplicar" : "Duplicate"}</span>
                    </SafeLink>
                    <Button
                      type="button"
                      variant="outline"
                      className="h-10 gap-1.5 rounded-sm"
                      onClick={() => {
                        setListModalTab("all");
                        setListModalOpen(true);
                      }}
                    >
                      <ListFilter className="h-4 w-4" />
                      <span>{isPt ? "Listar" : "List"}</span>
                      <span className="rounded-full bg-muted px-1.5 py-0.5 font-mono text-[11px] font-semibold">
                        {Array.isArray(detailQuery.data?.matched_transactions)
                          ? detailQuery.data.matched_transactions.length
                          : 0}
                      </span>
                    </Button>
                  </>
                ) : undefined
              }
            />
          </form>

          <TransactionQuickJump
            formRef={budgetFormRef}
            fields={quickJumpFields}
            customActions={[
              {
                key: "e",
                label: t.inclusiveLabel,
                targetId: "b-inclusive-card",
                onTrigger: () => setInclusive((v) => !v),
              },
              {
                key: "n",
                label: t.firstInstallmentOnlyLabel,
                targetId: "b-first-only-card",
                onTrigger: () => setFirstOnly((v) => !v),
              },
              {
                key: "s",
                label: isPt ? "Ativo" : "Active",
                targetId: "b-active-card",
                disabled: !isEdit,
                onTrigger: () => setActive((v) => !v),
              },
            ]}
          />

          <ModalDialog
            open={isEdit && listModalOpen}
            title={isPt ? "Transações do Orçamento" : "Budget Transactions"}
            onClose={() => setListModalOpen(false)}
            maxWidthClass="max-w-4xl"
          >
            {(() => {
              const allMatched = Array.isArray(detailQuery.data?.matched_transactions)
                ? detailQuery.data.matched_transactions
                : [];
              const isExchangeReturn = (tx: (typeof allMatched)[number]) =>
                tx.transactable_type === "CashTransaction" &&
                tx.categories.some((c) => c.category_name.toUpperCase() === "EXCHANGE RETURN");
              const cardTxs = allMatched.filter((tx) => tx.transactable_type === "CardTransaction");
              const exchangeTxs = allMatched.filter(isExchangeReturn);
              const cashTxs = allMatched.filter(
                (tx) => tx.transactable_type === "CashTransaction" && !isExchangeReturn(tx),
              );
              const visibleTxs =
                listModalTab === "card"
                  ? cardTxs
                  : listModalTab === "cash"
                    ? cashTxs
                    : listModalTab === "exchange"
                      ? exchangeTxs
                      : allMatched;
              const visibleTotalCents = visibleTxs.reduce((acc, tx) => acc + tx.amount_cents, 0);
              const tabs: Array<{ key: typeof listModalTab; label: string; count: number }> = [
                { key: "all", label: isPt ? "Todas" : "All", count: allMatched.length },
                {
                  key: "card",
                  label: isPt ? "Cartão" : "Card Transactions",
                  count: cardTxs.length,
                },
                {
                  key: "cash",
                  label: isPt ? "Dinheiro" : "Cash Transactions",
                  count: cashTxs.length,
                },
                {
                  key: "exchange",
                  label: isPt ? "Empréstimos" : "Exchanges",
                  count: exchangeTxs.length,
                },
              ];

              return (
                <div className="space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap gap-1.5">
                      {tabs.map((tab) => (
                        <Button
                          key={tab.key}
                          type="button"
                          size="sm"
                          variant={listModalTab === tab.key ? "default" : "outline"}
                          className="gap-1.5 rounded-sm"
                          onClick={() => setListModalTab(tab.key)}
                        >
                          <span>{tab.label}</span>
                          <span className="rounded-full bg-background/20 px-1.5 py-0.5 font-mono text-[11px]">
                            {tab.count}
                          </span>
                        </Button>
                      ))}
                    </div>
                    <span className="rounded-sm border border-border bg-muted/40 px-2.5 py-1 font-mono text-xs font-bold tabular-nums">
                      {formatCents(visibleTotalCents, intlLocale)}
                    </span>
                  </div>

                  <div className="max-h-[60vh] overflow-y-auto rounded-sm border border-border">
                    {visibleTxs.length === 0 ? (
                      <p className="py-8 text-center text-sm text-muted-foreground">
                        {isPt
                          ? "Nenhuma transação encontrada para este filtro."
                          : "No transactions match the current filter."}
                      </p>
                    ) : (
                      <table className="w-full text-left text-xs">
                        <thead className="sticky top-0 border-b border-border bg-muted/80 backdrop-blur-sm">
                          <tr>
                            <th className="px-2.5 py-2 font-semibold">{isPt ? "Tipo" : "Type"}</th>
                            <th className="px-2.5 py-2 font-semibold">{isPt ? "Origem" : "Source"}</th>
                            <th className="px-2.5 py-2 font-semibold">#</th>
                            <th className="px-2.5 py-2 font-semibold">{t.descriptionLabel}</th>
                            <th className="px-2.5 py-2 font-semibold">{t.dateLabel}</th>
                            <th className="px-2.5 py-2 font-semibold">Status</th>
                            <th className="px-2.5 py-2 text-right font-semibold">{t.amountLabel}</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-border/60">
                          {visibleTxs.map((tx) => {
                            const isCard = tx.transactable_type === "CardTransaction";
                            const txHref = isCard
                              ? `/card-transactions/${tx.transactable_id}/edit`
                              : `/cash/${tx.transactable_id}/edit`;
                            return (
                              <tr
                                key={`${tx.transactable_type}-${tx.transactable_id}-${tx.installment_number}-${tx.date}`}
                                className="hover:bg-muted/30"
                              >
                                <td className="px-2.5 py-2 whitespace-nowrap">
                                  <span className="rounded-sm border border-border bg-muted/50 px-1.5 py-0.5 text-[10px] font-semibold uppercase">
                                    {isCard ? (isPt ? "Cartão" : "Card") : isPt ? "Dinheiro" : "Cash"}
                                  </span>
                                </td>
                                <td className="px-2.5 py-2 whitespace-nowrap text-muted-foreground">
                                  {tx.source_name || "-"}
                                </td>
                                <td className="px-2.5 py-2 whitespace-nowrap font-mono text-muted-foreground">
                                  {tx.installment_number}/{tx.installments_count}
                                </td>
                                <td
                                  className="max-w-[16rem] truncate px-2.5 py-2"
                                  title={tx.comment ?? undefined}
                                >
                                  <SafeLink
                                    to={txHref}
                                    className="font-semibold text-foreground hover:underline"
                                  >
                                    {tx.line_item_description
                                      ? `${tx.description} (${tx.line_item_description})`
                                      : tx.description}
                                  </SafeLink>
                                </td>
                                <td className="px-2.5 py-2 whitespace-nowrap font-mono text-muted-foreground">
                                  {formatShorterDate(tx.date, intlLocale)}
                                </td>
                                <td className="px-2.5 py-2 whitespace-nowrap">
                                  <span
                                    className={`rounded-sm px-1.5 py-0.5 text-[10px] font-semibold ${
                                      tx.paid
                                        ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300"
                                        : "bg-rose-100 text-rose-800 dark:bg-rose-950/60 dark:text-rose-300"
                                    }`}
                                  >
                                    {tx.paid
                                      ? isPt
                                        ? "Pago"
                                        : "Paid"
                                      : isPt
                                        ? "Pendente"
                                        : "Unpaid"}
                                  </span>
                                </td>
                                <td className="px-2.5 py-2 text-right whitespace-nowrap font-mono font-bold tabular-nums">
                                  {formatCents(tx.amount_cents, intlLocale)}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    )}
                  </div>
                </div>
              );
            })()}
          </ModalDialog>

          <ModalDialog
            open={adjustModalOpen}
            title={isPt ? "Ajustar Valor do Orçamento" : "Adjust Budget Value"}
            onClose={() => setAdjustModalOpen(false)}
            maxWidthClass="max-w-md"
          >
            <div className="space-y-3 py-1">
              <div className="flex items-center justify-between text-xs text-muted-foreground">
                <span>{isPt ? "Valor atual" : "Current value"}</span>
                <span className="font-mono font-semibold text-foreground">
                  {formatCents(valueCents, intlLocale)}
                </span>
              </div>
              <CurrencyInput
                id="b-adjust-delta"
                label={isPt ? "Ajuste (+/-)" : "Adjustment (+/-)"}
                valueCents={adjustDeltaCents}
                onChangeCents={setAdjustDeltaCents}
                compactSign
                autoFocus
                inputClassName="rounded-sm"
              />
              <div className="flex items-center justify-between rounded-sm border border-border bg-muted/30 px-3 py-2 text-sm">
                <span className="font-medium">{isPt ? "Novo valor" : "New value"}</span>
                <span className="font-mono font-bold text-foreground">
                  {formatCents(valueCents + adjustDeltaCents, intlLocale)}
                </span>
              </div>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                onClick={() => setAdjustModalOpen(false)}
              >
                {isPt ? "Cancelar" : "Cancel"}
              </Button>
              <Button
                type="button"
                onClick={() => {
                  setValueCents((prev) => prev + adjustDeltaCents);
                  setAdjustModalOpen(false);
                }}
              >
                {isPt ? "Aplicar Ajuste" : "Apply Adjustment"}
              </Button>
            </div>
          </ModalDialog>

          <ConfirmDeleteDialog
            open={isEdit && showDeleteOpen}
            targetName={detailQuery.data?.description ?? `#${budgetId}`}
            pending={deleteMutation.isPending}
            onClose={() => setShowDeleteOpen(false)}
            onConfirm={() => budgetId !== undefined && deleteMutation.mutate(budgetId)}
          />
        </div>
      </FormScreenShell>
    );
  }

  // --- Dedicated #show view ---
  if (view === "show" && budgetId !== undefined) {
    const b = detailQuery.data;
    const metrics = b ? computeBudgetMetrics(b) : null;
    const monthLabel = b
      ? new Intl.DateTimeFormat(intlLocale, { month: "long", year: "numeric" }).format(
          new Date(b.year, b.month - 1, 1),
        )
      : "-";
    const barColorClass =
      metrics && metrics.utilizationPct > 100
        ? "bg-rose-500"
        : metrics && metrics.utilizationPct >= 80
          ? "bg-amber-500"
          : "bg-emerald-500";
    const periodProgress = (() => {
      if (!b) return { elapsedDays: 0, daysInMonth: 30, pct: 0 };
      const daysInMonth = new Date(b.year, b.month, 0).getDate();
      const now = new Date();
      const curYm = now.getFullYear() * 100 + (now.getMonth() + 1);
      const targetYm = b.year * 100 + b.month;
      const elapsedDays =
        targetYm < curYm ? daysInMonth : targetYm > curYm ? 0 : Math.min(daysInMonth, now.getDate());
      const pct = daysInMonth > 0 ? Math.round((elapsedDays / daysInMonth) * 100) : 0;
      return { elapsedDays, daysInMonth, pct };
    })();
    const matchedTxs = b?.matched_transactions ?? [];
    const matchedTotalCents = matchedTxs.reduce((acc, item) => acc + item.amount_cents, 0);

    return (
      <div className="w-full space-y-4">
        {b && metrics ? (
          <ShowDashboardShell
            title={b.description}
            badges={
              <>
                <span
                  className={`rounded-full px-3 py-1 text-xs font-black uppercase tracking-[0.16em] ${
                    b.active
                      ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                      : "bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-200"
                  }`}
                >
                  {b.active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
                </span>
                <span
                  className={`rounded-full border px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] ${
                    b.inclusive
                      ? "border-sky-300 bg-sky-100 text-sky-900 dark:border-sky-800 dark:bg-sky-950/60 dark:text-sky-200"
                      : "border-amber-300 bg-amber-100 text-amber-900 dark:border-amber-800 dark:bg-amber-950/60 dark:text-amber-200"
                  }`}
                >
                  {b.inclusive ? (isPt ? "Inclusivo" : "Inclusive") : isPt ? "Exclusivo" : "Exclusive"}
                </span>
                <span className="rounded-full border border-amber-300 bg-amber-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-amber-900 dark:border-amber-800 dark:bg-amber-950/60 dark:text-amber-200">
                  {b.first_installment_only
                    ? isPt
                      ? "Somente 1ª Parcela"
                      : "First Installment Only"
                    : isPt
                      ? "Todas as Parcelas"
                      : "All Installments"}
                </span>
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/budgets"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=Budget&item_id=${b.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                <SafeLink
                  to="/budgets"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ListFilter className="h-3.5 w-3.5" />
                  {isPt ? "Ver na lista" : "View in list"}
                </SafeLink>
                <SafeLink
                  to={`/budgets/${b.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                <SafeLink
                  to={`/budgets/new?duplicate_from=${b.id}`}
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
            <ShowSectionCard title={isPt ? "Resumo" : "Summary"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <ShowStatCard
                  label={t.budgetDefinitionLabel}
                  value={formatCents(b.value, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={t.budgetActualLabel}
                  value={formatCents(-metrics.actualCents, intlLocale)}
                />
                <ShowStatCard
                  label={t.remainingLabel}
                  value={formatCents(metrics.remainingCents, intlLocale)}
                />
                <ShowStatCard
                  label={isPt ? "Mês/Ano" : "Month/Year"}
                  value={monthLabel.charAt(0).toUpperCase() + monthLabel.slice(1)}
                />
              </div>

              <div className="mt-4 grid gap-3 border-t border-border pt-4 xl:grid-cols-2">
                <div className="rounded-2xl border border-border bg-card px-4 py-3">
                  <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                    {t.subCategories}
                  </p>
                  {(b.categories?.length ?? 0) === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma categoria." : "No categories."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {b.categories.map((cat) => (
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
                  {(b.entities?.length ?? 0) === 0 ? (
                    <p className="mt-2 text-sm text-muted-foreground">
                      {isPt ? "Nenhuma entidade." : "No entities."}
                    </p>
                  ) : (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {b.entities.map((ent) => (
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

            <ShowSectionCard title={isPt ? "Definição" : "Definition"}>
              <div className="grid gap-3 sm:grid-cols-3">
                <ShowStatCard
                  label={isPt ? "Ativo" : "Active"}
                  value={b.active ? (isPt ? "Sim" : "Yes") : isPt ? "Não" : "No"}
                />
                <ShowStatCard
                  label={isPt ? "Inclusivo" : "Inclusive"}
                  value={b.inclusive ? (isPt ? "Sim" : "Yes") : isPt ? "Não" : "No"}
                />
                <ShowStatCard
                  label={isPt ? "Somente 1ª Parcela" : "First Installment Only"}
                  value={b.first_installment_only ? (isPt ? "Sim" : "Yes") : isPt ? "Não" : "No"}
                />
              </div>
            </ShowSectionCard>

            <ShowSectionCard title={isPt ? "Consumo" : "Consumption"}>
              <div className="space-y-3 rounded-2xl border border-border bg-card p-4">
                <div className="flex items-center justify-between text-xs font-semibold">
                  <span className="text-muted-foreground">{t.budgetUtilizationLabel}</span>
                  <span className="font-mono text-sm font-bold">{metrics.utilizationPct}%</span>
                </div>
                <div className="h-3 w-full overflow-hidden rounded-full bg-muted">
                  <div
                    className={`h-full rounded-full transition-all ${barColorClass}`}
                    style={{ width: `${Math.min(100, Math.max(0, metrics.utilizationPct))}%` }}
                  />
                </div>
                <div className="grid gap-2 pt-1 text-xs sm:grid-cols-3">
                  <div>
                    <span className="text-muted-foreground">{t.budgetDefinitionLabel}: </span>
                    <span className="font-mono font-bold">
                      {formatCents(b.value, intlLocale)}
                    </span>
                  </div>
                  <div>
                    <span className="text-muted-foreground">{t.budgetActualLabel}: </span>
                    <span className="font-mono font-bold">
                      {formatCents(-metrics.actualCents, intlLocale)}
                    </span>
                  </div>
                  <div>
                    <span className="text-muted-foreground">{t.remainingLabel}: </span>
                    <span className="font-mono font-bold">
                      {formatCents(metrics.remainingCents, intlLocale)}
                    </span>
                  </div>
                </div>

                <div className="space-y-2 border-t border-border pt-3">
                  <div className="flex items-center justify-between text-xs font-semibold">
                    <span className="text-muted-foreground">
                      {isPt ? "Progresso do Período" : "Period Progress"}
                    </span>
                    <span className="font-mono text-xs font-bold text-foreground">
                      {isPt
                        ? `Dia ${periodProgress.elapsedDays} de ${periodProgress.daysInMonth} · ${periodProgress.pct}%`
                        : `Day ${periodProgress.elapsedDays} of ${periodProgress.daysInMonth} · ${periodProgress.pct}%`}
                    </span>
                  </div>
                  <div className="h-2.5 w-full overflow-hidden rounded-full bg-muted">
                    <div
                      className="h-full rounded-full bg-sky-500 transition-all"
                      style={{ width: `${periodProgress.pct}%` }}
                    />
                  </div>
                </div>
              </div>
            </ShowSectionCard>

            <ShowSectionCard
              title={`${isPt ? "Transações" : "Transactions"} (${matchedTxs.length})`}
            >
              {matchedTxs.length === 0 ? (
                <p className="py-4 text-center text-sm text-muted-foreground">
                  {isPt ? "Nenhuma transação correspondente." : "No matching transactions."}
                </p>
              ) : (
                <div className="overflow-x-auto rounded-2xl border border-border bg-card">
                  <table className="w-full table-fixed border-collapse text-sm">
                    <thead>
                      <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                        <th className="w-20 px-3 py-2.5 text-left">{isPt ? "Tipo" : "Type"}</th>
                        <th className="w-28 px-3 py-2.5 text-left">{isPt ? "Origem" : "Source"}</th>
                        <th className="w-16 px-3 py-2.5 text-center">#</th>
                        <th className="px-3 py-2.5 text-left">{t.descriptionLabel}</th>
                        <th className="w-24 px-3 py-2.5 text-left">{t.dateLabel}</th>
                        <th className="w-24 px-3 py-2.5 text-center">Status</th>
                        <th className="w-36 px-3 py-2.5 text-center">
                          {isPt ? "Categoria" : "Category"}
                        </th>
                        <th className="w-36 px-3 py-2.5 text-center">
                          {isPt ? "Entidade" : "Entity"}
                        </th>
                        <th className="w-28 px-3 py-2.5 text-right">{t.amountLabel}</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border/70">
                      {matchedTxs.map((item, idx) => {
                        const href =
                          item.transactable_type === "CashTransaction"
                            ? `/cash/${item.transactable_id}`
                            : `/card-transactions/${item.transactable_id}`;
                        const firstCat = item.categories[0];
                        const extraCatsCount = item.categories.length - 1;
                        const allCatTitles = item.categories
                          .map((c) => translateCategoryName(c.category_name, c.built_in, locale))
                          .join(", ");
                        const firstEnt = item.entities[0];
                        const extraEntsCount = item.entities.length - 1;
                        const allEntTitles = item.entities.map((e) => e.entity_name).join(", ");
                        return (
                          <tr
                            key={`${item.transactable_type}-${item.transactable_id}-${item.installment_number}-${idx}`}
                            className="hover:bg-muted/30"
                          >
                            <td className="px-3 py-2 text-xs font-bold uppercase tracking-wider text-muted-foreground">
                              {item.transactable_type === "CashTransaction"
                                ? isPt
                                  ? "Caixa"
                                  : "Cash"
                                : isPt
                                  ? "Cartão"
                                  : "Card"}
                            </td>
                            <td className="truncate px-3 py-2 text-xs text-muted-foreground">
                              {item.source_name ?? "-"}
                            </td>
                            <td className="px-3 py-2 text-center font-mono text-xs font-semibold">
                              {String(item.installment_number).padStart(2, "0")}/
                              {String(item.installments_count).padStart(2, "0")}
                            </td>
                            <td className="px-3 py-2" title={item.comment ?? undefined}>
                              <SafeLink
                                to={href}
                                title={item.comment ?? undefined}
                                className="block truncate font-semibold text-sky-700 hover:underline dark:text-sky-400"
                              >
                                {item.description}
                              </SafeLink>
                              {item.line_item_description && (
                                <div className="truncate text-[11px] text-muted-foreground">
                                  {item.line_item_description}
                                </div>
                              )}
                            </td>
                            <td className="px-3 py-2 text-xs whitespace-nowrap">
                              {formatShorterDate(item.date, locale)}
                            </td>
                            <td className="px-3 py-2 text-center">
                              <span
                                className={`inline-flex items-center rounded-full px-2.5 py-0.5 text-[11px] font-bold ${
                                  item.paid
                                    ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                                    : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                                }`}
                              >
                                {item.paid ? t.paidBadge : t.unpaidBadge}
                              </span>
                            </td>
                            <td className="px-3 py-2 text-center text-xs">
                              {!firstCat ? (
                                <span className="text-muted-foreground">-</span>
                              ) : (
                                <div
                                  className="inline-flex max-w-full items-center justify-center gap-1"
                                  title={allCatTitles}
                                >
                                  <span
                                    className="inline-flex h-6 max-w-[6.5rem] items-center rounded-full border border-current/20 px-2.5 text-[11px] font-semibold leading-none tracking-wide"
                                    style={{
                                      backgroundColor: firstCat.colour,
                                      color: firstCat.resolved_text_colour,
                                    }}
                                  >
                                    <span className="truncate">
                                      {translateCategoryName(
                                        firstCat.category_name,
                                        firstCat.built_in,
                                        locale,
                                      )}
                                    </span>
                                  </span>
                                  {extraCatsCount > 0 && (
                                    <span className="inline-flex h-6 shrink-0 items-center rounded-full border border-border/70 bg-muted/60 px-2 text-[11px] font-semibold leading-none text-foreground">
                                      +{extraCatsCount}
                                    </span>
                                  )}
                                </div>
                              )}
                            </td>
                            <td className="px-3 py-2 text-center text-xs">
                              {!firstEnt ? (
                                <span className="text-muted-foreground">-</span>
                              ) : (
                                <div
                                  className="inline-flex max-w-full items-center justify-center gap-1"
                                  title={allEntTitles}
                                >
                                  <span className="inline-flex h-6 max-w-[6.5rem] items-center gap-1.5 rounded-full border border-border/60 bg-muted/50 px-2.5 text-[11px] font-medium leading-none text-foreground">
                                    <EntityAvatar
                                      name={firstEnt.entity_name}
                                      avatarName={firstEnt.avatar_name}
                                      avatarAttachmentId={firstEnt.avatar_attachment_id}
                                      sizeClass="h-4 w-4"
                                      iconClass="h-2.5 w-2.5"
                                      alt=""
                                    />
                                    <span className="truncate">{firstEnt.entity_name}</span>
                                  </span>
                                  {extraEntsCount > 0 && (
                                    <span className="inline-flex h-6 shrink-0 items-center rounded-full border border-border/70 bg-muted/60 px-2 text-[11px] font-semibold leading-none text-foreground">
                                      +{extraEntsCount}
                                    </span>
                                  )}
                                </div>
                              )}
                            </td>
                            <td className="px-3 py-2 text-right font-mono font-bold whitespace-nowrap">
                              {formatCents(item.amount_cents, intlLocale)}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                    <tfoot>
                      <tr className="border-t border-border bg-muted/40 font-semibold">
                        <td
                          colSpan={8}
                          className="px-3 py-2 text-right text-xs uppercase tracking-wider"
                        >
                          Total
                        </td>
                        <td className="px-3 py-2 text-right font-mono font-bold">
                          {formatCents(matchedTotalCents, intlLocale)}
                        </td>
                      </tr>
                    </tfoot>
                  </table>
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
          open={showDeleteOpen && Boolean(b)}
          targetName={b?.description ?? null}
          pending={deleteMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() => b && deleteMutation.mutate(b.id)}
        />
      </div>
    );
  }

  // --- #index view (C2 parity) ---
  const hasActiveFilters =
    Boolean(search.trim()) ||
    filterCategoryIds.length > 0 ||
    filterEntityIds.length > 0 ||
    periodMode !== "default";

  const clearAllFilters = () => {
    setSearch("");
    setFilterCategoryIds([]);
    setFilterEntityIds([]);
    setPeriodMode("default");
    setSelectedMonthYears([]);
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
      <SafeLink
        to="/budgets/new"
        className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
      >
        <Plus className="h-3.5 w-3.5" />
        <span>{t.newBudget}</span>
      </SafeLink>
    </>
  );

  const monthFmtHeader = new Intl.DateTimeFormat(intlLocale, {
    month: "long",
    year: "numeric",
  });

  const selectedBudgets = budgets.filter((b) => checkedIds.includes(b.id));
  const selectedSumCents = selectedBudgets.reduce((acc, b) => acc + b.value, 0);
  const allInclusive = selectedBudgets.length > 0 && selectedBudgets.every((b) => b.inclusive);
  const allExclusive = selectedBudgets.length > 0 && selectedBudgets.every((b) => !b.inclusive);
  const allFirstInstallmentOnly =
    selectedBudgets.length > 0 && selectedBudgets.every((b) => b.first_installment_only);
  const allAllInstallments =
    selectedBudgets.length > 0 && selectedBudgets.every((b) => !b.first_installment_only);

  return (
    <div className="w-full space-y-6">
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
              const next = base.includes(my) ? base.filter((x) => x !== my) : [...base, my];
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
            placeholder={isPt ? "Buscar orçamentos..." : "Search budgets..."}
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
        </div>
      </div>

      {checkedIds.length > 0 && (
        <div
          role="region"
          aria-label={t.selectedCountLabel}
          className="fixed inset-x-3 bottom-20 z-50 mx-auto max-w-4xl md:inset-x-auto md:bottom-6 md:left-1/2 md:-translate-x-1/2"
        >
          <div className="flex flex-col gap-2 rounded-2xl border border-border bg-card/95 px-5 py-3 text-xs shadow-2xl backdrop-blur">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="flex items-center gap-3">
                <span className="text-sm font-semibold text-foreground">
                  {checkedIds.length} {t.selectedCountLabel}
                </span>
                <span className="font-mono text-xs text-muted-foreground">
                  {formatCents(selectedSumCents, intlLocale)}
                </span>
              </div>
              <BulkSelectionControls
                selectedCount={checkedIds.length}
                totalRowCount={budgets.length}
                onSelectAll={() => setCheckedIds(budgets.map((b) => b.id))}
                onClearSelection={() => setCheckedIds([])}
              />
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkMutation.isPending || allInclusive}
                onClick={() => bulkMutation.mutate("make_inclusive")}
              >
                {isPt ? "Tornar inclusivo" : "Make inclusive"}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkMutation.isPending || allExclusive}
                onClick={() => bulkMutation.mutate("make_exclusive")}
              >
                {isPt ? "Tornar exclusivo" : "Make exclusive"}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkMutation.isPending || allFirstInstallmentOnly}
                onClick={() => bulkMutation.mutate("first_installment_only")}
              >
                {t.firstInstallmentOnlyLabel}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkMutation.isPending || allAllInstallments}
                onClick={() => bulkMutation.mutate("all_installments")}
              >
                {isPt ? "Todas as parcelas" : "All installments"}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={bulkMutation.isPending}
                onClick={() => setAllocationsOpen(true)}
              >
                <Tags className="h-3.5 w-3.5" />
                {t.allocationsLabel}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="destructive"
                disabled={bulkMutation.isPending}
                onClick={() => bulkMutation.mutate("destroy")}
              >
                <Trash2 className="h-3.5 w-3.5" />
                {t.deleteItem}
              </Button>
            </div>
          </div>
        </div>
      )}

      {groupedByPeriod.length === 0 ? (
        <div className="rounded-lg border border-border bg-card p-8 text-center text-sm text-muted-foreground">
          {t.noTransactions}
        </div>
      ) : (
        <div className="space-y-6">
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
                    {group.rows.map((b) => (
                      <BudgetPerformanceCard
                        key={b.id}
                        budget={b}
                        intlLocale={intlLocale}
                        rowColorMode={rowColorMode}
                        checked={checkedIds.includes(b.id)}
                        onToggleCheck={(nextChecked, shiftHeld) =>
                          toggleCheckedRow(b.id, nextChecked, shiftHeld)
                        }
                        onDelete={() => setDeleteTarget(b)}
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
                        {group.rows.map((b) => (
                          <BudgetTableRowPair
                            key={b.id}
                            budget={b}
                            intlLocale={intlLocale}
                            rowColorMode={rowColorMode}
                            checked={checkedIds.includes(b.id)}
                            onToggleCheck={(nextChecked, shiftHeld) =>
                              toggleCheckedRow(b.id, nextChecked, shiftHeld)
                            }
                            onDelete={() => setDeleteTarget(b)}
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

      <MobileFloatingNav onCreate={() => navigate("/budgets/new")} />

      <AllocationMutationModal
        open={allocationsOpen}
        ownerType="Budget"
        ownerIds={checkedIds}
        selectedRowCount={checkedIds.length}
        categories={categories}
        entities={entities}
        onClose={() => setAllocationsOpen(false)}
        onApplied={async () => {
          setCheckedIds([]);
          await invalidateBudgetQueries();
        }}
      />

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
