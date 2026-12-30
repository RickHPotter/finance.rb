import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, CalendarDays, Copy, Eye, History, Pencil, Plus, Scale, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import {
  buildAvailableYears,
  buildCountsByMonthForYear,
  FloatingTotalBookmark,
  resolveRowColorMode,
} from "@/components/CardTransactionWidgets";
import { CurrencyInput } from "@/components/CurrencyInput";
import { ConfirmDeleteDialog } from "@/components/DataResourceTable";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { EntityAvatar } from "@/components/EntityAvatar";
import { FormActionRow, OutdoorInput } from "@/components/FormPrimitives";
import { MobileFloatingNav } from "@/components/MobileFloatingNav";
import { ModalDialog } from "@/components/ModalDialog";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import { ShowDashboardShell, ShowSectionCard, ShowStatCard } from "@/components/ShowDashboard";
import { TransactionQuickJump, type QuickJumpField } from "@/components/transaction-form/TransactionQuickJump";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MultiSelect, Select, type SelectOption } from "@/components/ui/select";
import {
  ApiClientError,
  applyReconciliationApi,
  createInvestmentApi,
  createPiggyBankApi,
  deleteInvestmentApi,
  deletePiggyBankApi,
  fetchCashTransaction,
  fetchInvestment,
  listCashTransactions,
  listInvestments,
  listInvestmentTypes,
  listPiggyBanks,
  listUserBankAccounts,
  previewReconciliationApi,
  updateInvestmentApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import { useIsMobile } from "@/lib/use-is-mobile";
import type { InvestmentDto } from "@/types/generated/InvestmentDto";
import type { ReconciliationPlanDto } from "@/types/generated/ReconciliationPlanDto";

function addDaysIso(isoDate: string, days: number): string {
  const parts = isoDate.split("-").map(Number);
  if (parts.length !== 3 || parts.some((n) => !Number.isFinite(n))) return isoDate;
  const [year, month, day] = parts;
  const dt = new Date(Date.UTC(year, month - 1, day + days));
  const y = dt.getUTCFullYear();
  const m = String(dt.getUTCMonth() + 1).padStart(2, "0");
  const d = String(dt.getUTCDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

interface NewInvestmentQueryParams {
  duplicateFrom?: number;
  nextDay: boolean;
  chainMode?: string;
  continueChain: boolean;
  userBankAccountId?: number;
  investmentTypeId?: number;
}

function readPositiveIntParam(params: URLSearchParams, key: string): number | undefined {
  const raw = params.get(key);
  if (!raw) return undefined;
  const parsed = Number(raw);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : undefined;
}

function readNewInvestmentParams(): NewInvestmentQueryParams {
  if (typeof window === "undefined") {
    return { nextDay: false, continueChain: false };
  }
  const params = new URLSearchParams(window.location.search);
  const nextDayRaw = params.get("next_day");
  const continueRaw = params.get("continue_chain");
  return {
    duplicateFrom: readPositiveIntParam(params, "duplicate_from"),
    nextDay: nextDayRaw === "1" || nextDayRaw === "true",
    chainMode: params.get("chain_mode") || undefined,
    continueChain: continueRaw === "1" || continueRaw === "true",
    userBankAccountId: readPositiveIntParam(params, "user_bank_account_id"),
    investmentTypeId: readPositiveIntParam(params, "investment_type_id"),
  };
}

const ACTION_ICON_BTN =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

export function PiggyBanksPage({
  view = "index",
  investmentId,
}: {
  view?: "index" | "new" | "show" | "edit";
  investmentId?: number;
} = {}) {
  const { locale, me } = useAuth();
  const isMobile = useIsMobile();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const rowColorMode = resolveRowColorMode(me?.preference?.row_color_mode);
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { notifyError, notifySuccess } = useNotifications();
  const newParams = useMemo<NewInvestmentQueryParams>(
    () =>
      view === "new" ? readNewInvestmentParams() : { nextDay: false, continueChain: false },
    [view],
  );
  const duplicateFrom = newParams.duplicateFrom;

  // #index filters & period grid
  const [search, setSearch] = useState("");
  const [filterBankIds, setFilterBankIds] = useState<string[]>([]);
  const [filterTypeIds, setFilterTypeIds] = useState<string[]>([]);
  const [filterYear, setFilterYear] = useState(() => new Date().getFullYear());
  const [periodMode, setPeriodMode] = useState<"default" | "custom" | "all">("default");
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[]>([]);
  const [showMonthGrid, setShowMonthGrid] = useState(true);
  const [deleteTarget, setDeleteTarget] = useState<InvestmentDto | null>(null);
  const [showDeleteOpen, setShowDeleteOpen] = useState(false);
  const invFormRef = useRef<HTMLFormElement | null>(null);

  // Piggy Banks & Reconciliation modal state (moved out of inline #index)
  const [pbModalOpen, setPbModalOpen] = useState(false);
  const [sourceCashId, setSourceCashId] = useState("");
  const [returnDate, setReturnDate] = useState(() => todayIsoDate());
  const [returnPrice, setReturnPrice] = useState(10000);
  const [iofExemptOn, setIofExemptOn] = useState("");
  const [reconcileReturnId, setReconcileReturnId] = useState<number>(0);
  const [observedNet, setObservedNet] = useState(10500);
  const [observedOn, setObservedOn] = useState(() => todayIsoDate());
  const [installmentDate, setInstallmentDate] = useState("");
  const [plan, setPlan] = useState<ReconciliationPlanDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Investment #new / #edit form state
  const [description, setDescription] = useState(() =>
    view === "new" && !newParams.duplicateFrom ? (isPt ? "RENDIMENTO" : "INVESTMENT") : "",
  );
  useEffect(() => {
    if (view !== "new" || duplicateFrom !== undefined) return;
    const defaultLabel = isPt ? "RENDIMENTO" : "INVESTMENT";
    setDescription((prev) =>
      prev === "" || prev === "INVESTMENT" || prev === "RENDIMENTO" ? defaultLabel : prev,
    );
  }, [view, duplicateFrom, isPt]);
  const [date, setDate] = useState(() => todayIsoDate());
  const [priceCents, setPriceCents] = useState(0);
  const [formBankId, setFormBankId] = useState(() =>
    view === "new" && newParams.userBankAccountId ? String(newParams.userBankAccountId) : "",
  );
  const [formTypeId, setFormTypeId] = useState(() =>
    view === "new" && newParams.investmentTypeId ? String(newParams.investmentTypeId) : "",
  );
  const [continueChain, setContinueChain] = useState(() =>
    view === "new" ? newParams.continueChain : false,
  );
  const [focusTrigger, setFocusTrigger] = useState(0);
  const [errorText, setErrorText] = useState<string | null>(null);
  const latestAppliedRef = useRef(false);

  const accountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
  });
  const typesQuery = useQuery({
    queryKey: ["investment_types"],
    queryFn: listInvestmentTypes,
  });

  const detailTargetId = view === "show" || view === "edit" ? investmentId : duplicateFrom;
  const detailQuery = useQuery({
    queryKey: ["investment", detailTargetId],
    queryFn: () => fetchInvestment(detailTargetId!),
    enabled: detailTargetId !== undefined,
  });
  const linkedCashId =
    view === "show"
      ? (detailQuery.data?.piggy_bank_return_cash_transaction_id ??
          detailQuery.data?.cash_transaction_id ??
          undefined)
      : undefined;
  const linkedCashQuery = useQuery({
    queryKey: ["cash_transaction", linkedCashId],
    queryFn: () => fetchCashTransaction(linkedCashId!),
    enabled: linkedCashId !== undefined,
  });
  const siblingInvestmentsQuery = useQuery({
    queryKey: [
      "investments",
      "show-siblings",
      detailQuery.data?.user_bank_account_id,
      detailQuery.data?.investment_type_id,
    ],
    queryFn: () =>
      listInvestments({
        all_month_years: true,
        user_bank_account_ids: [detailQuery.data!.user_bank_account_id],
        investment_type_ids: [detailQuery.data!.investment_type_id],
      }),
    enabled:
      view === "show" &&
      Boolean(detailQuery.data) &&
      !detailQuery.data?.piggy_bank_return_cash_transaction_id,
  });

  const latestForPairQuery = useQuery({
    queryKey: [
      "investments",
      "latest-pair",
      newParams.userBankAccountId,
      newParams.investmentTypeId,
    ],
    queryFn: () =>
      listInvestments({
        all_month_years: true,
        user_bank_account_ids: [newParams.userBankAccountId!],
        investment_type_ids: [newParams.investmentTypeId!],
      }),
    enabled:
      view === "new" &&
      newParams.userBankAccountId !== undefined &&
      newParams.investmentTypeId !== undefined,
  });

  useEffect(() => {
    if (latestAppliedRef.current) return;
    const rows = latestForPairQuery.data?.investments;
    if (!rows) return;
    latestAppliedRef.current = true;
    const maxDate = rows.reduce(
      (max, row) => (row.date > max ? row.date : max),
      rows[0]?.date ?? todayIsoDate(),
    );
    setDate(newParams.nextDay ? addDaysIso(maxDate, 1) : maxDate);
  }, [latestForPairQuery.data, newParams.nextDay]);

  useEffect(() => {
    const inv = detailQuery.data;
    if (!inv) return;
    if (view === "edit" || (view === "new" && duplicateFrom !== undefined)) {
      setDescription(inv.description ?? "");
      setDate(inv.date);
      setPriceCents(view === "new" ? 0 : inv.price);
      setFormBankId(String(inv.user_bank_account_id));
      setFormTypeId(String(inv.investment_type_id));
    }
  }, [detailQuery.data, view, duplicateFrom]);

  const investmentsQuery = useQuery({
    queryKey: [
      "investments",
      search,
      filterBankIds,
      filterTypeIds,
      periodMode,
      selectedMonthYears,
    ],
    enabled: view === "index",
    queryFn: () =>
      listInvestments({
        use_default_period: periodMode === "default",
        all_month_years: periodMode === "all",
        month_years: periodMode === "custom" ? selectedMonthYears : undefined,
        search: search.trim() || undefined,
        user_bank_account_ids: filterBankIds.map(Number).filter((n) => Number.isFinite(n)),
        investment_type_ids: filterTypeIds.map(Number).filter((n) => Number.isFinite(n)),
      }),
  });

  const pbQuery = useQuery({
    queryKey: ["piggy-banks"],
    queryFn: () => listPiggyBanks(),
    enabled: view === "index" && pbModalOpen,
  });
  const cashQuery = useQuery({
    queryKey: ["cash-transactions"],
    queryFn: () => listCashTransactions(),
    enabled: view === "index" && pbModalOpen,
  });

  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const investmentTypes = Array.isArray(typesQuery.data) ? typesQuery.data : [];
  const piggyBanks = Array.isArray(pbQuery.data?.piggy_banks)
    ? pbQuery.data.piggy_banks
    : [];
  const cashTransactions = Array.isArray(cashQuery.data?.transactions)
    ? cashQuery.data.transactions
    : [];

  const bankOptions = useMemo<SelectOption[]>(
    () =>
      accounts.map((acc) => ({
        value: String(acc.id),
        label: acc.name ?? `#${acc.id}`,
      })),
    [accounts],
  );
  const typeOptions = useMemo<SelectOption[]>(
    () =>
      investmentTypes.map((it) => ({
        value: String(it.id),
        label: it.name,
      })),
    [investmentTypes],
  );

  const activeFormBankId = Number(formBankId) || accounts[0]?.id || 0;
  const activeFormTypeId = Number(formTypeId) || investmentTypes[0]?.id || 0;
  const activeSourceId = Number(sourceCashId) || cashTransactions[0]?.id || 0;
  const activeReturnId =
    reconcileReturnId || piggyBanks[0]?.return_cash_transaction_id || 0;

  const indexData = investmentsQuery.data;
  const investments = Array.isArray(indexData?.investments) ? indexData.investments : [];
  const totalFilteredCents = indexData?.total_filtered_cents ?? 0;
  const invColour = indexData?.investment_colour ?? "#0ea5e9";
  const invTextColour = indexData?.investment_text_colour ?? "#ffffff";
  const invRowStyle =
    rowColorMode === "row_coloured"
      ? { backgroundColor: invColour, color: invTextColour }
      : undefined;
  const isInvColoured = Boolean(invRowStyle);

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

  const groupedByPeriod = useMemo(() => {
    const groups: Array<{
      monthYear: number;
      year: number;
      month: number;
      rows: InvestmentDto[];
      totalCents: number;
    }> = [];
    const idxByPeriod = new Map<number, number>();
    for (const inv of investments) {
      const my = inv.year * 100 + inv.month;
      let idx = idxByPeriod.get(my);
      if (idx === undefined) {
        idx = groups.length;
        idxByPeriod.set(my, idx);
        groups.push({ monthYear: my, year: inv.year, month: inv.month, rows: [], totalCents: 0 });
      }
      groups[idx].rows.push(inv);
      groups[idx].totalCents += inv.price;
    }
    groups.sort((a, b) => a.monthYear - b.monthYear);
    return groups;
  }, [investments]);

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : t.errors.generic;
    setErrorText(msg);
    setNotice(msg);
    notifyError(msg);
  };

  const invalidateInvestmentQueries = async () => {
    await queryClient.invalidateQueries({ queryKey: ["investments"] });
    await queryClient.invalidateQueries({ queryKey: ["piggy-banks"] });
    if (investmentId !== undefined) {
      await queryClient.invalidateQueries({ queryKey: ["investment", investmentId] });
    }
  };

  const saveInvestmentMutation = useMutation({
    mutationFn: async (_vars?: { finishChain?: boolean }) => {
      const normalizedDate = date.split("T")[0] || date;
      if (view === "edit" && investmentId !== undefined) {
        return updateInvestmentApi(investmentId, {
          description: description.trim(),
          date: normalizedDate,
          price: priceCents,
          user_bank_account_id: activeFormBankId,
          investment_type_id: activeFormTypeId,
        });
      }
      return createInvestmentApi({
        description: description.trim(),
        date: normalizedDate,
        price: priceCents,
        user_bank_account_id: activeFormBankId,
        investment_type_id: activeFormTypeId,
      });
    },
    onSuccess: async (_created, vars) => {
      setErrorText(null);
      notifySuccess(isPt ? "Investimento salvo." : "Investment saved.");
      await invalidateInvestmentQueries();
      if (view === "new" && continueChain && !vars?.finishChain) {
        if (newParams.nextDay) {
          setDate((prev) => addDaysIso(prev, 1));
        }
        setPriceCents(0);
        setFocusTrigger((n) => n + 1);
        return;
      }
      navigate("/piggy-banks");
    },
    onError: handleApiError,
  });

  const deleteInvestmentMutation = useMutation({
    mutationFn: (id: number) => deleteInvestmentApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      setShowDeleteOpen(false);
      notifySuccess(isPt ? "Investimento excluído." : "Investment deleted.");
      await invalidateInvestmentQueries();
      if (view === "show" || view === "edit") {
        navigate("/piggy-banks");
      }
    },
    onError: handleApiError,
  });

  const createPbMutation = useMutation({
    mutationFn: () =>
      createPiggyBankApi({
        source_cash_transaction_id: activeSourceId,
        return_date: returnDate,
        return_price: Math.abs(returnPrice),
        iof_exempt_on: iofExemptOn || undefined,
      }),
    onSuccess: () => {
      setNotice(null);
      void invalidateInvestmentQueries();
    },
    onError: handleApiError,
  });

  const deletePbMutation = useMutation({
    mutationFn: (id: number) => deletePiggyBankApi(id),
    onSuccess: () => {
      setNotice(null);
      notifySuccess(isPt ? "Caixinha excluída." : "Piggy bank deleted.");
      void invalidateInvestmentQueries();
    },
    onError: handleApiError,
  });

  const previewMutation = useMutation({
    mutationFn: (overrideReturnId?: number) =>
      previewReconciliationApi({
        return_cash_transaction_id: overrideReturnId || activeReturnId,
        observed_net_cents: Math.abs(observedNet),
        observed_on: observedOn,
        installment_date: installmentDate || undefined,
      }),
    onSuccess: (data) => {
      setPlan(data);
      setNotice(data.reason_code ? `Preview: ${data.reason_code}` : null);
    },
    onError: handleApiError,
  });

  const applyMutation = useMutation({
    mutationFn: () => {
      if (!plan?.digest) throw new Error("missing digest");
      return applyReconciliationApi({
        return_cash_transaction_id: plan.return_cash_transaction_id,
        observed_net_cents: plan.observed_net_cents,
        observed_on: plan.observed_on,
        installment_date: plan.installment_date ?? undefined,
        digest: plan.digest,
      });
    },
    onSuccess: (res) => {
      setPlan(null);
      setNotice(`Applied: ${res.status}`);
      notifySuccess(isPt ? "Conciliação aplicada." : "Reconciliation applied.");
      void invalidateInvestmentQueries();
    },
    onError: handleApiError,
  });

  // --- Dedicated #new / #edit view ---
  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const isChainMode =
      !isEdit && (continueChain || newParams.chainMode === "duplicate" || newParams.nextDay);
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
        targetId: "inv-desc",
        focus: () => document.getElementById("inv-desc")?.focus(),
      },
      {
        key: "2",
        label: t.bankAccountLabel,
        targetId: "inv-bank",
        focus: () => focusTriggerButton("inv-bank"),
      },
      {
        key: "3",
        label: isPt ? "Tipo de Investimento" : "Investment Type",
        targetId: "inv-type",
        focus: () => focusTriggerButton("inv-type"),
      },
      {
        key: "4",
        label: t.dateLabel,
        targetId: "inv-date",
        focus: () => document.getElementById("inv-date")?.focus(),
      },
      {
        key: "5",
        label: t.amountLabel,
        targetId: "inv-price",
        focus: () => setFocusTrigger((n) => n + 1),
      },
    ];
    const isDuplicateInv =
      duplicateFrom !== undefined || newParams.nextDay || newParams.chainMode === "duplicate";
    const invChainLabel = isDuplicateInv
      ? isPt
        ? "Duplicar mais"
        : "Duplicate more"
      : isPt
        ? "Criar mais"
        : "Create more";
    return (
      <FormScreenShell
        mode={isEdit ? "edit" : duplicateFrom || newParams.nextDay ? "duplicate" : "new"}
        backTo="/piggy-banks"
        errorText={errorText}
      >
        <form
          ref={invFormRef}
          className="space-y-4"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            if (!activeFormBankId || !activeFormTypeId) return;
            saveInvestmentMutation.mutate();
          }}
        >
          <OutdoorInput
            id="inv-desc"
            aria-label={t.descriptionLabel}
            placeholder={t.descriptionLabel}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            required
          />

          <div className="grid items-end gap-3 sm:grid-cols-12">
            <div className="space-y-1 sm:col-span-3">
              <Label htmlFor="inv-bank">{t.bankAccountLabel}</Label>
              <Select
                id="inv-bank"
                ariaLabel={t.bankAccountLabel}
                value={String(activeFormBankId || "")}
                onValueChange={setFormBankId}
                options={bankOptions}
                searchable
                portal
                triggerClassName="rounded-sm"
              />
            </div>

            <div className="space-y-1 sm:col-span-3">
              <Label htmlFor="inv-type">
                {isPt ? "Tipo de Investimento" : "Investment Type"}
              </Label>
              <Select
                id="inv-type"
                ariaLabel={isPt ? "Tipo de Investimento" : "Investment Type"}
                value={String(activeFormTypeId || "")}
                onValueChange={setFormTypeId}
                options={typeOptions}
                searchable
                portal
                triggerClassName="rounded-sm"
              />
            </div>

            <div className="sm:col-span-3">
              <DatetimePickerInput
                id="inv-date"
                label={t.dateLabel}
                showTime={false}
                value={date}
                onChange={setDate}
                required
              />
            </div>

            <div className="sm:col-span-3">
              <CurrencyInput
                id="inv-price"
                label={t.amountLabel}
                compactSign
                forceIncome
                valueCents={priceCents}
                onChangeCents={setPriceCents}
                autoFocus={!isEdit && (newParams.nextDay || duplicateFrom !== undefined)}
                focusTrigger={focusTrigger}
                inputClassName="rounded-sm"
              />
            </div>
          </div>

          {!isEdit && (
            <label className="flex cursor-pointer items-center justify-center gap-2 text-sm font-medium text-foreground">
              <input
                id="inv-continue-chain"
                type="checkbox"
                checked={continueChain}
                onChange={(e) => setContinueChain(e.target.checked)}
                className="h-4 w-4 rounded-sm border-border accent-primary"
              />
              <span>{invChainLabel}</span>
            </label>
          )}

          <FormActionRow
            submitting={saveInvestmentMutation.isPending}
            deleting={deleteInvestmentMutation.isPending}
            submitLabel={isEdit ? t.saveChanges : isPt ? "Salvar" : "Save"}
            onDelete={isEdit ? () => setShowDeleteOpen(true) : undefined}
            extraActions={
              <>
                {isChainMode && (
                  <>
                    <Button
                      type="button"
                      variant="outline"
                      className="rounded-sm"
                      disabled={
                        !activeFormBankId || !activeFormTypeId || saveInvestmentMutation.isPending
                      }
                      onClick={() => saveInvestmentMutation.mutate({ finishChain: true })}
                    >
                      {isPt ? "Salvar e finalizar" : "Finish"}
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      className="rounded-sm"
                      disabled={saveInvestmentMutation.isPending}
                      onClick={() => navigate("/piggy-banks")}
                    >
                      {isPt ? "Finalizar sem salvar" : "Finish without saving"}
                    </Button>
                  </>
                )}
                {isEdit && investmentId !== undefined && (
                  <SafeLink
                    to={`/piggy-banks/new?duplicate_from=${investmentId}`}
                    className="inline-flex h-10 items-center justify-center gap-1.5 rounded-sm border border-border bg-background px-4 text-sm font-semibold hover:bg-accent"
                  >
                    <Copy className="h-4 w-4" />
                    <span>{isPt ? "Duplicar" : "Duplicate"}</span>
                  </SafeLink>
                )}
              </>
            }
          />
        </form>

        <TransactionQuickJump
          formRef={invFormRef}
          fields={quickJumpFields}
          onToggleChain={!isEdit ? () => setContinueChain((c) => !c) : undefined}
          chainLabel={!isEdit ? invChainLabel : undefined}
        />

        <ConfirmDeleteDialog
          open={isEdit && showDeleteOpen}
          targetName={detailQuery.data?.description ?? `#${investmentId}`}
          pending={deleteInvestmentMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() => investmentId !== undefined && deleteInvestmentMutation.mutate(investmentId)}
        />
      </FormScreenShell>
    );
  }

  // --- Dedicated #show view ---
  if (view === "show" && investmentId !== undefined) {
    const inv = detailQuery.data;
    const isValuation = Boolean(inv?.piggy_bank_return_cash_transaction_id);
    const monthLabel = inv
      ? new Intl.DateTimeFormat(intlLocale, { month: "long", year: "numeric" }).format(
          new Date(inv.year, inv.month - 1, 1),
        )
      : "-";
    const linkedCash = linkedCashQuery.data;
    const siblingGroups = (() => {
      const entries = siblingInvestmentsQuery.data?.investments ?? [];
      const byMonth = new Map<
        number,
        { monthYear: number; year: number; month: number; items: InvestmentDto[] }
      >();
      for (const entry of entries) {
        const key = entry.year * 100 + entry.month;
        let group = byMonth.get(key);
        if (!group) {
          group = { monthYear: key, year: entry.year, month: entry.month, items: [] };
          byMonth.set(key, group);
        }
        group.items.push(entry);
      }
      return Array.from(byMonth.values())
        .sort((a, b) => b.monthYear - a.monthYear)
        .map((g) => ({
          ...g,
          items: g.items.sort((a, b) => a.date.localeCompare(b.date) || a.id - b.id),
          totalCents: g.items.reduce((acc, item) => acc + item.price, 0),
        }));
    })();

    return (
      <div className="w-full space-y-4">
        {inv ? (
          <ShowDashboardShell
            title={inv.description || `#${investmentId}`}
            badges={
              <>
                <span
                  className={`rounded-full border px-3 py-1 text-xs font-black uppercase tracking-[0.16em] ${
                    isValuation
                      ? "border-amber-300 bg-amber-100 text-amber-900 dark:border-amber-700 dark:bg-amber-950/60 dark:text-amber-200"
                      : "border-emerald-300 bg-emerald-100 text-emerald-900 dark:border-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-200"
                  }`}
                >
                  {isValuation
                    ? isPt
                      ? "Avaliação de Cofrinho"
                      : "Piggy Bank Valuation"
                    : isPt
                      ? "Investimento Comum"
                      : "Ordinary Investment"}
                </span>
                <span className="rounded-full border border-sky-300 bg-sky-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-sky-900 dark:border-sky-800 dark:bg-sky-950/60 dark:text-sky-200">
                  {inv.investment_type_name}
                </span>
                <span className="rounded-full border border-border bg-muted px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-foreground">
                  {monthLabel.charAt(0).toUpperCase() + monthLabel.slice(1)}
                </span>
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/piggy-banks"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=Investment&item_id=${inv.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                {linkedCashId !== undefined && (
                  <SafeLink
                    to={`/cash/${linkedCashId}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <Eye className="h-3.5 w-3.5" />
                    {isValuation
                      ? isPt
                        ? "Ver Retorno do Cofrinho"
                        : "View Piggy Bank Return"
                      : isPt
                        ? "Ver Projeção"
                        : "View Projection"}
                  </SafeLink>
                )}
                <SafeLink
                  to={`/piggy-banks/${inv.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                <SafeLink
                  to={`/piggy-banks/new?duplicate_from=${inv.id}`}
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
                  label={isValuation ? (isPt ? "Ajuste" : "Adjustment") : t.amountLabel}
                  value={
                    <span
                      className={
                        inv.price >= 0
                          ? "text-emerald-700 dark:text-emerald-300"
                          : "text-rose-700 dark:text-rose-300"
                      }
                    >
                      {formatCents(inv.price, intlLocale)}
                    </span>
                  }
                  emphasis
                />
                <ShowStatCard
                  label={isPt ? "Tipo de Investimento" : "Investment Type"}
                  value={inv.investment_type_name}
                />
                <ShowStatCard
                  label={t.bankAccountLabel}
                  value={
                    <SafeLink
                      to={`/accounts/${inv.user_bank_account_id}`}
                      className="text-sky-700 hover:underline dark:text-sky-400"
                    >
                      {inv.user_bank_account_name}
                    </SafeLink>
                  }
                />
                <ShowStatCard label={t.dateLabel} value={formatShorterDate(inv.date, locale)} />
              </div>
            </ShowSectionCard>

            <ShowSectionCard
              title={
                isValuation
                  ? isPt
                    ? "Retorno de Cofrinho Vinculado"
                    : "Linked Piggy Bank Return"
                  : isPt
                    ? "Projeção em Caixa Vinculada"
                    : "Linked Cash Projection"
              }
            >
              {!linkedCash ? (
                <p className="py-4 text-center text-sm text-muted-foreground">
                  {isPt ? "Nenhuma projeção vinculada." : "No linked projection."}
                </p>
              ) : (
                <div className="space-y-4">
                  <div className="flex flex-col gap-3 rounded-2xl border border-border bg-card px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                    <div className="min-w-0 space-y-1">
                      <SafeLink
                        to={`/cash/${linkedCash.transaction.id}`}
                        className="block truncate text-sm font-bold text-sky-700 hover:underline dark:text-sky-400"
                      >
                        {linkedCash.transaction.description}
                      </SafeLink>
                      <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                        <span>{formatShorterDate(linkedCash.transaction.date, locale)}</span>
                        <span>·</span>
                        <span
                          className={`inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-bold ${
                            linkedCash.transaction.paid
                              ? "bg-emerald-100 text-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-200"
                              : "bg-rose-100 text-rose-900 dark:bg-rose-950/60 dark:text-rose-200"
                          }`}
                        >
                          {linkedCash.transaction.paid ? t.paidBadge : t.unpaidBadge}
                        </span>
                      </div>
                    </div>
                    <div className="shrink-0 font-mono text-base font-black text-foreground">
                      {formatCents(linkedCash.transaction.price, intlLocale)}
                    </div>
                  </div>

                  {isValuation && linkedCash.piggy_bank_return_summary && (
                    <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                      <ShowStatCard
                        label={isPt ? "Principal" : "Baseline"}
                        value={formatCents(
                          linkedCash.piggy_bank_return_summary.baseline_cents,
                          intlLocale,
                        )}
                      />
                      <ShowStatCard
                        label={
                          isPt
                            ? `Ajustes (${linkedCash.piggy_bank_return_summary.valuations.length})`
                            : `Adjustments (${linkedCash.piggy_bank_return_summary.valuations.length})`
                        }
                        value={formatCents(
                          linkedCash.piggy_bank_return_summary.adjustments_cents,
                          intlLocale,
                        )}
                      />
                      <ShowStatCard
                        label={isPt ? "Retorno Pago" : "Paid Return"}
                        value={formatCents(
                          linkedCash.installments
                            .filter((i) => i.paid)
                            .reduce((acc, i) => acc + i.price, 0),
                          intlLocale,
                        )}
                      />
                      <ShowStatCard
                        label={t.remainingLabel}
                        value={formatCents(
                          linkedCash.transaction.price -
                            linkedCash.installments
                              .filter((i) => i.paid)
                              .reduce((acc, i) => acc + i.price, 0),
                          intlLocale,
                        )}
                        emphasis
                      />
                    </div>
                  )}

                  <div className="grid gap-3 border-t border-border pt-4 xl:grid-cols-2">
                    <div className="rounded-2xl border border-border bg-card px-4 py-3">
                      <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
                        {t.subCategories}
                      </p>
                      {linkedCash.categories.length === 0 ? (
                        <p className="mt-2 text-sm text-muted-foreground">
                          {isPt ? "Nenhuma categoria." : "No categories."}
                        </p>
                      ) : (
                        <div className="mt-3 flex flex-wrap gap-2">
                          {linkedCash.categories.map((cat) => (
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
                      {linkedCash.entities.length === 0 ? (
                        <p className="mt-2 text-sm text-muted-foreground">
                          {isPt ? "Nenhuma entidade." : "No entities."}
                        </p>
                      ) : (
                        <div className="mt-3 flex flex-wrap gap-2">
                          {linkedCash.entities.map((ent) => (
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
                </div>
              )}
            </ShowSectionCard>

            {!isValuation &&
              siblingGroups.map((group, idx) => {
                const groupLabelRaw = new Intl.DateTimeFormat(intlLocale, {
                  month: "long",
                  year: "numeric",
                }).format(new Date(group.year, group.month - 1, 1));
                const groupLabel =
                  groupLabelRaw.charAt(0).toUpperCase() + groupLabelRaw.slice(1);
                return (
                  <ShowSectionCard
                    key={group.monthYear}
                    title={`${groupLabel} (${group.items.length})`}
                    defaultOpen={idx === 0}
                  >
                    <div className="overflow-x-auto rounded-2xl border border-border bg-card">
                      <table className="w-full border-collapse text-sm">
                        <thead>
                          <tr className="bg-zinc-950 text-[11px] font-bold uppercase tracking-[0.16em] text-white dark:bg-zinc-900">
                            <th className="w-28 px-3 py-2.5 text-left">{t.dateLabel}</th>
                            <th className="px-3 py-2.5 text-left">{t.descriptionLabel}</th>
                            <th className="w-32 px-3 py-2.5 text-right">{t.amountLabel}</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-border/70">
                          {group.items.map((entry) => {
                            const isViewed = entry.id === inv.id;
                            return (
                              <tr
                                key={entry.id}
                                className={isViewed ? "bg-muted/40" : "hover:bg-muted/30"}
                              >
                                <td className="px-3 py-2 text-xs whitespace-nowrap">
                                  {formatShorterDate(entry.date, locale)}
                                </td>
                                <td className="px-3 py-2">
                                  <div className="flex flex-wrap items-center gap-2">
                                    <SafeLink
                                      to={`/piggy-banks/${entry.id}`}
                                      className="font-semibold text-sky-700 hover:underline dark:text-sky-400"
                                    >
                                      {entry.description || `#${entry.id}`}
                                    </SafeLink>
                                    {isViewed && (
                                      <span className="inline-flex items-center rounded-full border border-emerald-300 bg-emerald-100 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider text-emerald-900 dark:border-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-200">
                                        {isPt ? "Este lançamento" : "This entry"}
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="px-3 py-2 text-right font-mono font-bold whitespace-nowrap">
                                  {formatCents(entry.price, intlLocale)}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                        <tfoot>
                          <tr className="border-t border-border bg-muted/40 font-semibold">
                            <td
                              colSpan={2}
                              className="px-3 py-2 text-right text-xs uppercase tracking-wider"
                            >
                              Total
                            </td>
                            <td className="px-3 py-2 text-right font-mono font-bold">
                              {formatCents(group.totalCents, intlLocale)}
                            </td>
                          </tr>
                        </tfoot>
                      </table>
                    </div>
                  </ShowSectionCard>
                );
              })}
          </ShowDashboardShell>
        ) : (
          <div className="rounded-2xl border border-border bg-card p-6 text-sm text-muted-foreground">
            Loading...
          </div>
        )}
        <ConfirmDeleteDialog
          open={showDeleteOpen && Boolean(inv)}
          targetName={inv?.description ?? null}
          pending={deleteInvestmentMutation.isPending}
          onClose={() => setShowDeleteOpen(false)}
          onConfirm={() => inv && deleteInvestmentMutation.mutate(inv.id)}
        />
      </div>
    );
  }

  // --- #index view (C3 parity) ---
  const hasActiveFilters =
    Boolean(search.trim()) ||
    filterBankIds.length > 0 ||
    filterTypeIds.length > 0 ||
    periodMode !== "default";

  const clearAllFilters = () => {
    setSearch("");
    setFilterBankIds([]);
    setFilterTypeIds([]);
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
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-8"
        onClick={() => setPbModalOpen(true)}
      >
        <Scale className="h-3.5 w-3.5" />
        <span>{isPt ? "Cofrinhos & Conciliar" : "Piggy Banks & Reconcile"}</span>
      </Button>
      <SafeLink
        to="/piggy-banks/new"
        className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground shadow-xs hover:bg-primary/90"
      >
        <Plus className="h-3.5 w-3.5" />
        <span>{isPt ? "Novo Investimento" : "New Investment"}</span>
      </SafeLink>
    </>
  );

  const monthFmtHeader = new Intl.DateTimeFormat(intlLocale, {
    month: "long",
    year: "numeric",
  });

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
            placeholder={isPt ? "Buscar investimentos..." : "Search investments..."}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />

          <MultiSelect
            ariaLabel={t.bankAccountLabel}
            className="w-full sm:w-52"
            placeholder={isPt ? "Contas Bancárias" : "Bank Accounts"}
            values={filterBankIds}
            onValuesChange={setFilterBankIds}
            options={bankOptions}
            selectAllLabel={t.allMonths}
            searchPlaceholder={t.searchPlaceholder}
            emptyText={isPt ? "Sem opções" : "No options"}
            selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
          />

          <MultiSelect
            ariaLabel={isPt ? "Tipos de Investimento" : "Investment Types"}
            className="w-full sm:w-52"
            placeholder={isPt ? "Tipos" : "Investment Types"}
            values={filterTypeIds}
            onValuesChange={setFilterTypeIds}
            options={typeOptions}
            selectAllLabel={t.allMonths}
            searchPlaceholder={t.searchPlaceholder}
            emptyText={isPt ? "Sem opções" : "No options"}
            selectedCountLabel={(n) => (isPt ? `${n} selecionados` : `${n} selected`)}
          />

          {isMobile && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="h-9"
              onClick={() => setPbModalOpen(true)}
            >
              <Scale className="h-3.5 w-3.5" />
              <span>{isPt ? "Cofrinhos & Conciliar" : "Piggy Banks & Reconcile"}</span>
            </Button>
          )}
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
                  <div className="space-y-3">
                    {group.rows.map((inv) => {
                      const desc = inv.description || inv.investment_type_name;
                      return (
                        <div
                          key={inv.id}
                          data-tx-row
                          style={invRowStyle}
                          className={`overflow-hidden rounded-xl border border-border p-4 shadow-sm ${
                            isInvColoured ? "" : "bg-card"
                          }`}
                        >
                          <div className="flex items-start justify-between gap-2.5">
                            <div className="min-w-0 flex-1 space-y-1.5">
                              <SafeLink
                                to={`/piggy-banks/${inv.id}/edit`}
                                title={desc}
                                className="block min-w-0 truncate text-[15px] leading-snug font-semibold underline underline-offset-2"
                              >
                                {desc}
                              </SafeLink>
                              <div className="flex flex-wrap items-center gap-1.5 text-xs opacity-85">
                                <span className="font-mono">{formatShorterDate(inv.date, locale)}</span>
                              </div>
                            </div>
                            <span className="shrink-0 font-mono text-[15px] font-bold whitespace-nowrap">
                              {formatCents(inv.price, intlLocale)}
                            </span>
                          </div>
                          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                            <SafeLink
                              to={`/piggy-banks/new?next_day=1&chain_mode=duplicate&user_bank_account_id=${inv.user_bank_account_id}&investment_type_id=${inv.investment_type_id}`}
                              title={
                                isPt ? "Duplicar para o próximo dia" : "Next-day duplicate"
                              }
                              className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-semibold ${
                                isInvColoured
                                  ? "border-black/25 bg-white/85 text-black"
                                  : "border-emerald-700/40 bg-emerald-700 text-white"
                              }`}
                            >
                              {inv.user_bank_account_name}
                            </SafeLink>
                            <span className="inline-flex items-center rounded-sm bg-zinc-800 px-2 py-0.5 text-[11px] font-semibold uppercase text-white">
                              {inv.investment_type_name}
                            </span>
                          </div>
                          <div className="mt-3 flex items-center justify-end gap-1 border-t border-current/10 pt-2.5">
                            <SafeLink
                              to={`/piggy-banks/${inv.id}`}
                              className={ACTION_ICON_BTN}
                              aria-label={`Show ${desc}`}
                            >
                              <Eye className="h-3.5 w-3.5" />
                            </SafeLink>
                            <SafeLink
                              to={`/piggy-banks/new?duplicate_from=${inv.id}`}
                              className={ACTION_ICON_BTN}
                              aria-label={`Duplicate ${desc}`}
                            >
                              <Copy className="h-3.5 w-3.5" />
                            </SafeLink>
                            {inv.piggy_bank_return_cash_transaction_id && (
                              <button
                                type="button"
                                className={ACTION_ICON_BTN}
                                aria-label={`Reconcile ${desc}`}
                                onClick={() => {
                                  const retId = inv.piggy_bank_return_cash_transaction_id!;
                                  setReconcileReturnId(retId);
                                  setObservedNet(
                                    inv.piggy_bank_return_price ?? Math.abs(inv.price),
                                  );
                                  setPbModalOpen(true);
                                  previewMutation.mutate(retId);
                                }}
                              >
                                <Scale className="h-3.5 w-3.5" />
                              </button>
                            )}
                            <button
                              type="button"
                              onClick={() => setDeleteTarget(inv)}
                              aria-label={`Delete ${desc}`}
                              className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background/90 text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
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
                        <th className="px-3 py-2 text-center">{t.bankAccountLabel}</th>
                        <th className="px-3 py-2 text-center">
                          {isPt ? "Tipo de Investimento" : "Investment Type"}
                        </th>
                        <th className="px-3 py-2 text-right">{t.amountLabel}</th>
                        <th className="w-28 px-3 py-2 text-right" aria-label="Actions" />
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-border/70">
                      {group.rows.map((inv) => {
                        const desc = inv.description || inv.investment_type_name;

                        return (
                          <tr
                            key={inv.id}
                            data-tx-row
                            style={invRowStyle}
                            className={
                              isInvColoured
                                ? "transition-all hover:brightness-95"
                                : "hover:bg-muted/30"
                            }
                          >
                            <td className="px-3 py-2.5 font-mono text-xs whitespace-nowrap">
                              {formatShorterDate(inv.date, locale)}
                            </td>

                            <td className="px-3 py-2.5 text-center">
                              <SafeLink
                                to={`/piggy-banks/${inv.id}/edit`}
                                className="font-medium underline underline-offset-3 hover:opacity-80"
                              >
                                {desc}
                              </SafeLink>
                            </td>

                            <td className="px-3 py-2.5 text-center">
                              <SafeLink
                                to={`/piggy-banks/new?next_day=1&chain_mode=duplicate&user_bank_account_id=${inv.user_bank_account_id}&investment_type_id=${inv.investment_type_id}`}
                                title={
                                  isPt ? "Duplicar para o próximo dia" : "Next-day duplicate"
                                }
                                className={`inline-flex items-center rounded border px-2 py-0.5 text-xs font-semibold ${
                                  isInvColoured
                                    ? "border-black/25 bg-white/85 text-black hover:bg-white"
                                    : "border-emerald-700/40 bg-emerald-700 text-white hover:bg-emerald-800"
                                }`}
                              >
                                {inv.user_bank_account_name}
                              </SafeLink>
                            </td>

                            <td className="px-3 py-2.5 text-center">
                              <span className="inline-flex items-center rounded-sm bg-zinc-800 px-2.5 py-1 text-xs font-semibold uppercase text-white">
                                {inv.investment_type_name}
                              </span>
                            </td>

                            <td className="px-3 py-2.5 text-right font-mono font-bold whitespace-nowrap">
                              {formatCents(inv.price, intlLocale)}
                            </td>

                            <td className="px-3 py-2.5 text-right">
                              <div className="flex items-center justify-end gap-1">
                                <SafeLink
                                  to={`/piggy-banks/${inv.id}`}
                                  className={ACTION_ICON_BTN}
                                  aria-label={`Show ${desc}`}
                                  title={`Show ${desc}`}
                                >
                                  <Eye className="h-3.5 w-3.5" />
                                </SafeLink>
                                <SafeLink
                                  to={`/piggy-banks/new?duplicate_from=${inv.id}`}
                                  className={ACTION_ICON_BTN}
                                  aria-label={`Duplicate ${desc}`}
                                  title={`Duplicate ${desc}`}
                                >
                                  <Copy className="h-3.5 w-3.5" />
                                </SafeLink>
                                {inv.piggy_bank_return_cash_transaction_id && (
                                  <button
                                    type="button"
                                    className={ACTION_ICON_BTN}
                                    aria-label={`Reconcile ${desc}`}
                                    title={`Reconcile ${desc}`}
                                    onClick={() => {
                                      const retId = inv.piggy_bank_return_cash_transaction_id!;
                                      setReconcileReturnId(retId);
                                      setObservedNet(
                                        inv.piggy_bank_return_price ?? Math.abs(inv.price),
                                      );
                                      setPbModalOpen(true);
                                      previewMutation.mutate(retId);
                                    }}
                                  >
                                    <Scale className="h-3.5 w-3.5" />
                                  </button>
                                )}
                                <button
                                  type="button"
                                  onClick={() => setDeleteTarget(inv)}
                                  aria-label={`Delete ${desc}`}
                                  title={`Delete ${desc}`}
                                  className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background/90 text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
                                >
                                  <Trash2 className="h-3.5 w-3.5" />
                                </button>
                              </div>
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

      <MobileFloatingNav onCreate={() => navigate("/piggy-banks/new")} />

      <ModalDialog
        open={pbModalOpen}
        title={isPt ? "Cofrinhos & Conciliação" : "Piggy Banks & Reconciliation"}
        onClose={() => {
          setPbModalOpen(false);
          setPlan(null);
        }}
      >
        <div className="max-h-[75vh] space-y-5 overflow-y-auto pr-1 text-sm">
          {notice && (
            <p className="rounded-md border border-border bg-muted/30 px-3 py-2 text-xs" role="status">
              {notice}
            </p>
          )}

          <div className="space-y-2">
            <h4 className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {t.piggyBanksTitle} ({piggyBanks.length})
            </h4>
            {piggyBanks.length === 0 ? (
              <p className="text-xs text-muted-foreground">{t.noTransactions}</p>
            ) : (
              <div className="space-y-2">
                {piggyBanks.map((pb) => (
                  <div
                    key={pb.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-2.5"
                  >
                    <div className="space-y-0.5">
                      <div className="flex items-center gap-2 font-medium">
                        <span>{pb.source_description}</span>
                        <Badge variant={pb.iof_status === "available" ? "default" : "secondary"}>
                          IOF: {pb.iof_status}
                          {pb.days_until_iof_exempt !== null && pb.iof_status === "waiting"
                            ? ` (${pb.days_until_iof_exempt}d)`
                            : ""}
                        </Badge>
                      </div>
                      <p className="text-xs text-muted-foreground">
                        Return {formatCents(pb.return_price, intlLocale)} on {pb.return_date} —{" "}
                        Remaining {formatCents(pb.return_remaining_cents, intlLocale)}
                      </p>
                    </div>
                    <div className="flex items-center gap-1.5">
                      {pb.return_cash_transaction_id && (
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() => {
                            const retId = pb.return_cash_transaction_id ?? 0;
                            setReconcileReturnId(retId);
                            setObservedNet(pb.return_price);
                            previewMutation.mutate(retId);
                          }}
                        >
                          Reconcile
                        </Button>
                      )}
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => deletePbMutation.mutate(pb.id)}
                      >
                        {t.deleteItem}
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="space-y-3 border-t border-border pt-4">
            <h4 className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {t.newPiggyBank}
            </h4>
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-1">
                <Label htmlFor="pb-source">Source Cash Transaction</Label>
                <Select
                  id="pb-source"
                  ariaLabel="Source Cash Transaction"
                  value={String(activeSourceId || "")}
                  onValueChange={setSourceCashId}
                  options={cashTransactions.map((tx) => ({
                    value: String(tx.id),
                    label: `${tx.description} (${formatCents(tx.price, intlLocale)})`,
                  }))}
                />
              </div>
              <DatetimePickerInput
                id="pb-ret-date"
                label="Return Date"
                value={returnDate}
                onChange={setReturnDate}
                required
              />
              <CurrencyInput
                id="pb-ret-price"
                label="Return Price"
                valueCents={returnPrice}
                onChangeCents={setReturnPrice}
                forceIncome
              />
              <DatetimePickerInput
                id="pb-iof"
                label="IOF Exempt On"
                value={iofExemptOn}
                onChange={setIofExemptOn}
              />
            </div>
            <Button
              type="button"
              size="sm"
              disabled={!activeSourceId || createPbMutation.isPending}
              onClick={() => createPbMutation.mutate()}
            >
              Link Piggy Bank
            </Button>
          </div>

          <div className="space-y-3 border-t border-border pt-4">
            <h4 className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {t.reconcileTitle}
            </h4>
            <div className="grid gap-3 sm:grid-cols-3">
              <CurrencyInput
                id="rec-observed-net"
                label="Observed Net"
                valueCents={observedNet}
                onChangeCents={setObservedNet}
                forceIncome
              />
              <DatetimePickerInput
                id="rec-observed-on"
                label="Observed On"
                value={observedOn}
                onChange={setObservedOn}
              />
              <DatetimePickerInput
                id="rec-inst-date"
                label="Installment Date"
                value={installmentDate}
                onChange={setInstallmentDate}
              />
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!activeReturnId || previewMutation.isPending}
                onClick={() => previewMutation.mutate(undefined)}
              >
                Preview Reconciliation
              </Button>
              {plan && (
                <Button
                  type="button"
                  size="sm"
                  disabled={!plan.digest || applyMutation.isPending}
                  onClick={() => applyMutation.mutate()}
                >
                  Apply Reconciliation
                </Button>
              )}
            </div>
            {plan && (
              <div className="rounded-md border border-border bg-muted/30 p-2.5 text-xs">
                <p className="font-medium">Status: {plan.status}</p>
                <p>Delta: {formatCents(plan.delta_cents, intlLocale)}</p>
              </div>
            )}
          </div>
        </div>
      </ModalDialog>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.description ?? deleteTarget?.investment_type_name ?? null}
        pending={deleteInvestmentMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteInvestmentMutation.mutate(deleteTarget.id)}
      />
    </div>
  );
}
