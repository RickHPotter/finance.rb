import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, GitMerge, History, ListFilter, Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import {
  ConfirmDeleteDialog,
  DataIndexShell,
  StatusBadge,
  TableRowActions,
  type ResourceStatusFilter,
} from "@/components/DataResourceTable";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import {
  ActiveStatusCard,
  FormActionRow,
  OutdoorInput,
} from "@/components/FormPrimitives";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import {
  AllocationBreakdownGrid,
  MonthlyTrendSection,
  ReferencesYearCarousel,
  ShowDashboardShell,
  ShowSectionCard,
  ShowStatCard,
  aggregateCategoryBreakdowns,
  aggregateEntityBreakdowns,
} from "@/components/ShowDashboard";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  createUserCardApi,
  deleteUserCardApi,
  getUserCard,
  listCardInstallmentIndex,
  listCardReferences,
  listCards,
  listUserBankAccounts,
  listUserCards,
  mergeCardReferencesApi,
  updateCardReferenceApi,
  updateUserCardApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate, todayIsoDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { ReferenceDto } from "@/types/generated/ReferenceDto";
import type { ReferenceMergeMode } from "@/types/generated/ReferenceMergeMode";
import type { UserCardDto } from "@/types/generated/UserCardDto";

function addDaysIso(isoDate: string, days: number): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  if (!y || !m || !d) return todayIsoDate();
  const dt = new Date(Date.UTC(y, m - 1, d + days));
  return dt.toISOString().slice(0, 10);
}

function diffDaysBetween(startIso: string, endIso: string): number {
  const [sy, sm, sd] = startIso.split("-").map(Number);
  const [ey, em, ed] = endIso.split("-").map(Number);
  if (!sy || !sm || !sd || !ey || !em || !ed) return 7;
  const start = Date.UTC(sy, sm - 1, sd);
  const end = Date.UTC(ey, em - 1, ed);
  return Math.max(1, Math.round((end - start) / 86_400_000));
}

function dayOfMonthFromIso(isoDate: string): number {
  const day = Number(isoDate.split("-")[2]);
  return Number.isFinite(day) && day >= 1 && day <= 31 ? day : 10;
}

function nextMonthYear(monthYear: string): string {
  const [y, m] = monthYear.split("-").map(Number);
  if (!y || !m) return monthYear;
  const nextM = m === 12 ? 1 : m + 1;
  const nextY = m === 12 ? y + 1 : y;
  return `${nextY}-${String(nextM).padStart(2, "0")}`;
}

export function UserCardsPage({
  view = "index",
  userCardId,
}: {
  view?: "index" | "new" | "show" | "edit" | "references";
  userCardId?: number;
} = {}) {
  const queryClient = useQueryClient();
  const navigate = useSafeNavigate();
  const { locale } = useAuth();
  const { notifyError, notifySuccess } = useNotifications();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";
  const isPt = locale === "pt-BR";

  const [searchTerm, setSearchTerm] = useState("");
  const [statusFilter, setStatusFilter] = useState<ResourceStatusFilter>("all");
  const [kindFilter, setKindFilter] = useState<"all" | "credit" | "prepaid" | "debit">("all");
  const [deleteTarget, setDeleteTarget] = useState<UserCardDto | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  // Create / Edit state
  const [catalogCardId, setCatalogCardId] = useState("");
  const [cardName, setCardName] = useState("");
  const [cardKind, setCardKind] = useState<"credit" | "prepaid" | "debit">("credit");
  const [closingDate, setClosingDate] = useState(() => todayIsoDate());
  const [dueDate, setDueDate] = useState(() => addDaysIso(todayIsoDate(), 7));
  const [minSpendCents, setMinSpendCents] = useState(0);
  const [creditLimitCents, setCreditLimitCents] = useState(0);
  const [debitBankAccId, setDebitBankAccId] = useState("");
  const [active, setActive] = useState(true);

  // Billing References & Merge state (dedicated /cards/:id/references screen)
  const [srcMonthYear, setSrcMonthYear] = useState("2027-02");
  const [dstMonthYear, setDstMonthYear] = useState("2027-03");
  const [mergeMode, setMergeMode] = useState<ReferenceMergeMode>("combine_into_target");
  const [editingRef, setEditingRef] = useState<ReferenceDto | null>(null);
  const [editRefClosingDate, setEditRefClosingDate] = useState("");
  const [editRefDueDate, setEditRefDueDate] = useState("");

  const cardsCatalogQuery = useQuery({ queryKey: ["cards"], queryFn: listCards });
  const accountsQuery = useQuery({ queryKey: ["user_bank_accounts"], queryFn: listUserBankAccounts });
  const userCardsQuery = useQuery({
    queryKey: ["user_cards"],
    queryFn: listUserCards,
    enabled: view === "index",
  });
  const detailQuery = useQuery({
    queryKey: ["user_card", userCardId],
    queryFn: () => getUserCard(userCardId!),
    enabled:
      (view === "show" || view === "edit" || view === "references") && userCardId !== undefined,
  });

  const detail = detailQuery.data;
  const referencesQuery = useQuery({
    queryKey: ["card_references", userCardId],
    queryFn: () => listCardReferences(userCardId!),
    enabled:
      (view === "show" || view === "edit" || view === "references") &&
      userCardId !== undefined &&
      detail?.card_kind === "credit",
  });
  const cardInstallmentsQuery = useQuery({
    queryKey: ["card_installments", "card-show", userCardId],
    queryFn: () => listCardInstallmentIndex({ all_month_years: true, user_card_id: userCardId! }),
    enabled: view === "show" && userCardId !== undefined,
  });
  const cardRows = cardInstallmentsQuery.data?.rows ?? [];

  const cardsCatalog = Array.isArray(cardsCatalogQuery.data) ? cardsCatalogQuery.data : [];
  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const userCards = Array.isArray(userCardsQuery.data) ? userCardsQuery.data : [];
  const references = Array.isArray(referencesQuery.data) ? referencesQuery.data : [];
  const unpaidReferences = references
    .filter((r) => r.has_unpaid_invoice)
    .sort((a, b) => a.year - b.year || a.month - b.month);

  useEffect(() => {
    if (view === "new") {
      const today = todayIsoDate();
      setCatalogCardId("");
      setCardName("");
      setCardKind("credit");
      setClosingDate(today);
      setDueDate(addDaysIso(today, 7));
      setMinSpendCents(0);
      setCreditLimitCents(0);
      setDebitBankAccId("");
      setActive(true);
    } else if (view === "edit" && detail) {
      const today = todayIsoDate();
      const nextDue =
        detail.current_due_date ??
        `${today.slice(0, 8)}${String(detail.due_date_day ?? 10).padStart(2, "0")}`;
      const nextClosing =
        detail.current_closing_date ??
        addDaysIso(nextDue, -(detail.days_until_due_date ?? 7));
      setCatalogCardId(String(detail.card_id));
      setCardName(detail.name);
      setCardKind(
        detail.card_kind === "prepaid" || detail.card_kind === "debit"
          ? detail.card_kind
          : "credit",
      );
      setClosingDate(nextClosing);
      setDueDate(nextDue);
      setMinSpendCents(detail.min_spend ?? 0);
      setCreditLimitCents(detail.credit_limit ?? 0);
      setDebitBankAccId(detail.user_bank_account_id !== null ? String(detail.user_bank_account_id) : "");
      setActive(detail.active);
    }
  }, [view, detail]);

  useEffect(() => {
    if (view === "references" && unpaidReferences.length > 0) {
      const first = unpaidReferences[0];
      const second = unpaidReferences[1];
      const src = `${first.year}-${String(first.month).padStart(2, "0")}`;
      const dst = second
        ? `${second.year}-${String(second.month).padStart(2, "0")}`
        : nextMonthYear(src);
      setSrcMonthYear(src);
      setDstMonthYear(dst);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, referencesQuery.data]);

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const createMutation = useMutation({
    mutationFn: async () => {
      const created = await createUserCardApi({
        card_id: Number(catalogCardId || cardsCatalog[0]?.id),
        name: cardName.trim() || undefined,
        card_kind: cardKind,
        due_date_day: cardKind === "credit" ? dayOfMonthFromIso(dueDate) : undefined,
        days_until_due_date:
          cardKind === "credit" ? diffDaysBetween(closingDate, dueDate) : undefined,
        min_spend: cardKind === "credit" ? Math.abs(minSpendCents) : undefined,
        credit_limit: cardKind === "credit" ? Math.abs(creditLimitCents) : undefined,
        user_bank_account_id:
          cardKind === "debit" && debitBankAccId ? Number(debitBankAccId) : undefined,
      });
      if (!active) {
        return updateUserCardApi(created.id, { active: false });
      }
      return created;
    },
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Cartão criado." : "Card created.");
      await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
      navigate("/cards");
    },
    onError: handleApiError,
  });

  const updateMutation = useMutation({
    mutationFn: () =>
      updateUserCardApi(userCardId!, {
        name: cardName.trim() || undefined,
        card_kind: cardKind,
        due_date_day: cardKind === "credit" ? dayOfMonthFromIso(dueDate) : undefined,
        days_until_due_date:
          cardKind === "credit" ? diffDaysBetween(closingDate, dueDate) : undefined,
        min_spend: cardKind === "credit" ? Math.abs(minSpendCents) : undefined,
        credit_limit: cardKind === "credit" ? Math.abs(creditLimitCents) : undefined,
        user_bank_account_id:
          cardKind === "debit" ? (debitBankAccId ? Number(debitBankAccId) : null) : null,
        active,
      }),
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Cartão atualizado." : "Card updated.");
      await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
      await queryClient.invalidateQueries({ queryKey: ["user_card", userCardId] });
      navigate("/cards");
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteUserCardApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      notifySuccess(isPt ? "Cartão excluído." : "Card deleted.");
      await queryClient.invalidateQueries({ queryKey: ["user_cards"] });
      if (view === "show" || view === "edit") navigate("/cards");
    },
    onError: (err) => {
      setDeleteTarget(null);
      handleApiError(err);
    },
  });

  const mergeMutation = useMutation({
    mutationFn: () => {
      const [sy, sm] = srcMonthYear.split("-").map(Number);
      const [dy, dm] = dstMonthYear.split("-").map(Number);
      return mergeCardReferencesApi(userCardId!, {
        source_month: sm,
        source_year: sy,
        target_month: dm,
        target_year: dy,
        merge_mode: mergeMode,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Referências mescladas." : "References merged.");
      await queryClient.invalidateQueries({ queryKey: ["card_references", userCardId] });
      await queryClient.invalidateQueries({ queryKey: ["user_card", userCardId] });
      if (userCardId !== undefined) {
        navigate(`/cards/${userCardId}/edit`);
      }
    },
    onError: handleApiError,
  });

  const updateReferenceMutation = useMutation({
    mutationFn: () => {
      if (!editingRef || userCardId === undefined) {
        throw new Error("Missing reference to update");
      }
      return updateCardReferenceApi(userCardId, editingRef.id, {
        reference_closing_date: editRefClosingDate,
        reference_date: editRefDueDate,
      });
    },
    onSuccess: async () => {
      setErrorText(null);
      setEditingRef(null);
      notifySuccess(isPt ? "Referência atualizada." : "Reference updated.");
      await queryClient.invalidateQueries({ queryKey: ["card_references", userCardId] });
      await queryClient.invalidateQueries({ queryKey: ["user_card", userCardId] });
    },
    onError: handleApiError,
  });

  const filteredCards = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    return userCards.filter((card) => {
      if (statusFilter === "active" && !card.active) return false;
      if (statusFilter === "inactive" && card.active) return false;
      if (kindFilter !== "all" && card.card_kind !== kindFilter) return false;
      if (q) {
        const label = `${card.card_brand_name ?? ""} ${card.name}`.toLowerCase();
        if (!label.includes(q)) return false;
      }
      return true;
    });
  }, [userCards, searchTerm, statusFilter, kindFilter]);

  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
    const kindLocked =
      isEdit &&
      ((detail?.card_transactions_count ?? 0) > 0 || references.length > 0);
    const handleSubmit = (e: FormEvent) => {
      e.preventDefault();
      if (isEdit) updateMutation.mutate();
      else createMutation.mutate();
    };

    return (
      <>
        <FormScreenShell
          mode={isEdit ? "edit" : "new"}
          backTo="/cards"
          errorText={errorText}
        >
          <form className="space-y-6" onSubmit={handleSubmit}>
            <OutdoorInput
              id="card-name"
              aria-label={t.cardLabel}
              placeholder={t.cardLabel}
              value={cardName}
              onChange={(e) => setCardName(e.target.value)}
              autoFocus
              autoComplete="off"
              required
            />

            <div className="grid gap-4 sm:grid-cols-2">
              <div className="space-y-1.5">
                <Label htmlFor="card-catalog">
                  {isPt ? "Bandeira do cartão" : "Card brand"}
                </Label>
                <Select
                  id="card-catalog"
                  value={String(catalogCardId || cardsCatalog[0]?.id || "")}
                  onValueChange={setCatalogCardId}
                  disabled={isEdit}
                  searchable
                  options={cardsCatalog.map((c) => ({
                    value: String(c.id),
                    label: c.card_name,
                  }))}
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="card-kind">{t.cardKindLabel}</Label>
                <Select
                  id="card-kind"
                  ariaLabel={t.cardKindLabel}
                  searchable={false}
                  disabled={kindLocked}
                  value={cardKind}
                  onValueChange={(val) => setCardKind(val as "credit" | "prepaid" | "debit")}
                  options={[
                    { value: "credit", label: "credit" },
                    { value: "prepaid", label: "prepaid" },
                    { value: "debit", label: "debit" },
                  ]}
                />
              </div>
            </div>

            {cardKind === "credit" && (
              <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                <DatetimePickerInput
                  id="card-closing-date"
                  label={isPt ? "Data de fechamento" : "Closing date"}
                  value={closingDate}
                  onChange={setClosingDate}
                />
                <DatetimePickerInput
                  id="card-due-date"
                  label={isPt ? "Data de vencimento" : "Due date"}
                  value={dueDate}
                  onChange={setDueDate}
                />
                <CurrencyInput
                  id="card-min-spend"
                  label={isPt ? "Gasto mínimo" : "Minimum spend"}
                  valueCents={minSpendCents}
                  onChangeCents={setMinSpendCents}
                  forceIncome
                />
                <CurrencyInput
                  id="card-credit-limit"
                  label={isPt ? "Limite de crédito" : "Credit limit"}
                  valueCents={creditLimitCents}
                  onChangeCents={setCreditLimitCents}
                  forceIncome
                />
              </div>
            )}

            {cardKind === "debit" && (
              <div className="space-y-1.5">
                <Label htmlFor="card-debit-acc">{t.bankAccountLabel}</Label>
                <Select
                  id="card-debit-acc"
                  value={debitBankAccId}
                  onValueChange={setDebitBankAccId}
                  searchable
                  options={[
                    { value: "", label: t.bankAccountLabel },
                    ...accounts.map((a) => ({
                      value: String(a.id),
                      label: a.name ?? `#${a.id}`,
                    })),
                  ]}
                />
              </div>
            )}

            <ActiveStatusCard
              id="card-active"
              checked={active}
              onChange={setActive}
              label={isPt ? "Ativo" : "Active"}
              description={
                isPt
                  ? "Exibir este cartão nos seletores e lançamentos ativos."
                  : "Show this card in active selectors and ledgers."
              }
            />

            <FormActionRow
              submitting={createMutation.isPending || updateMutation.isPending}
              deleting={deleteMutation.isPending}
              extraActions={
                isEdit && detail?.card_kind === "credit" ? (
                  <SafeLink
                    to={`/cards/${detail.id}/references`}
                    className="inline-flex h-10 min-w-44 items-center justify-center gap-2 rounded-lg border border-slate-300/90 bg-white px-4 py-2 text-sm font-medium text-foreground shadow-xs transition-colors hover:bg-accent hover:text-accent-foreground sm:min-w-56 dark:border-slate-700/90 dark:bg-slate-900/60 dark:shadow-none dark:hover:border-slate-600 dark:hover:bg-slate-800"
                  >
                    <GitMerge className="h-4 w-4" />
                    <span>{isPt ? "Editar Referências" : "Edit References"}</span>
                  </SafeLink>
                ) : undefined
              }
              onDelete={isEdit && detail ? () => setDeleteTarget(detail) : undefined}
            />
          </form>
        </FormScreenShell>

        {isEdit && (
          <ConfirmDeleteDialog
            open={deleteTarget !== null}
            targetName={deleteTarget?.name ?? null}
            pending={deleteMutation.isPending}
            onClose={() => setDeleteTarget(null)}
            onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          />
        )}
      </>
    );
  }

  if (view === "references" && userCardId !== undefined) {
    const handleMergeSubmit = (e: FormEvent) => {
      e.preventDefault();
      mergeMutation.mutate();
    };

    const mergeOptions: Array<{
      mode: ReferenceMergeMode;
      label: string;
      hint: string;
    }> = [
      {
        mode: "combine_into_target",
        label: isPt ? "Combinar na referência destino" : "Combine into target reference",
        hint: isPt
          ? "Move faturas e parcelas da origem para a fatura de destino."
          : "Moves invoices and installments from source into the target reference.",
      },
      {
        mode: "reallocate_installments",
        label: isPt ? "Realocar parcelas" : "Reallocate installments",
        hint: isPt
          ? "Desloca a referência de origem e empurra parcelas em cadeia."
          : "Shifts the source reference and cascades future installments.",
      },
    ];

    return (
      <div className="w-full space-y-6">
        <FormScreenShell
          mode="edit"
          backTo={`/cards/${userCardId}/edit`}
          errorText={errorText}
        >
          <form className="space-y-6" onSubmit={handleMergeSubmit}>
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border/60 pb-3">
              <div>
                <h2 className="text-lg font-bold text-foreground">
                  {t.mergeReferences}
                </h2>
                {detail && (
                  <p className="text-xs text-muted-foreground">
                    {detail.card_brand_name ? `${detail.card_brand_name} — ` : ""}
                    {detail.name}
                  </p>
                )}
              </div>
              <Badge variant="outline" className="font-mono text-xs uppercase">
                {detail?.card_kind ?? "credit"}
              </Badge>
            </div>

            <div className="grid gap-4 sm:grid-cols-2">
              <div className="space-y-1.5">
                <Label htmlFor="ref-src">
                  {isPt ? "Referência de origem" : "Source reference"}
                </Label>
                <Input
                  id="ref-src"
                  type="month"
                  value={srcMonthYear}
                  onChange={(e) => setSrcMonthYear(e.target.value)}
                  required
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="ref-dst">
                  {isPt ? "Referência de destino" : "Target reference"}
                </Label>
                <Input
                  id="ref-dst"
                  type="month"
                  value={dstMonthYear}
                  onChange={(e) => setDstMonthYear(e.target.value)}
                  required
                />
              </div>
            </div>

            <fieldset className="space-y-3 rounded-lg border border-border/80 bg-muted/20 p-4 dark:border-slate-800 dark:bg-slate-950/40">
              <legend className="px-1.5 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                {isPt ? "Modo de mesclagem" : "Merge mode"}
              </legend>
              <div className="grid gap-3 md:grid-cols-2">
                {mergeOptions.map((opt) => {
                  const selected = mergeMode === opt.mode;
                  return (
                    <label
                      key={opt.mode}
                      className={`flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm transition-colors ${
                        selected
                          ? "border-sky-500 bg-sky-500/10 text-foreground dark:border-sky-400 dark:bg-sky-500/15"
                          : "border-border bg-background/70 hover:bg-accent/50 dark:border-slate-800 dark:bg-slate-900/50"
                      }`}
                    >
                      <input
                        type="radio"
                        name="merge_mode"
                        value={opt.mode}
                        checked={selected}
                        onChange={() => setMergeMode(opt.mode)}
                        className="mt-0.5 accent-sky-600"
                      />
                      <span>
                        <strong className="block font-semibold">{opt.label}</strong>
                        <small className="mt-0.5 block text-xs text-muted-foreground">
                          {opt.hint}
                        </small>
                      </span>
                    </label>
                  );
                })}
              </div>
            </fieldset>

            <div className="flex flex-wrap items-center justify-center gap-3 pt-1">
              <Button
                type="submit"
                className="min-w-44 sm:min-w-56"
                disabled={mergeMutation.isPending}
              >
                <GitMerge className="h-4 w-4" />
                <span>{t.mergeReferences}</span>
              </Button>
              <SafeLink
                to={`/cards/${userCardId}/edit`}
                className="inline-flex h-10 min-w-36 items-center justify-center rounded-lg border border-slate-300/90 bg-white px-4 py-2 text-sm font-medium text-foreground shadow-xs transition-colors hover:bg-accent hover:text-accent-foreground dark:border-slate-700/90 dark:bg-slate-900/60 dark:shadow-none dark:hover:border-slate-600 dark:hover:bg-slate-800"
              >
                {isPt ? "Cancelar" : "Cancel"}
              </SafeLink>
            </div>
          </form>
        </FormScreenShell>

        <Card>
          <CardHeader className="py-3">
            <CardTitle className="text-base">{t.referencesTitle}</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            {unpaidReferences.length === 0 ? (
              <p className="px-6 py-4 text-sm text-muted-foreground">
                {isPt ? "Nenhuma referência em aberto encontrada." : "No unpaid billing references found."}
              </p>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-y border-border/70 bg-muted/40 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      <th className="px-4 py-2.5 text-left">
                        {isPt ? "Mês / Ano" : "Month / Year"}
                      </th>
                      <th className="px-4 py-2.5 text-center">
                        {isPt ? "Fechamento" : "Closing"}
                      </th>
                      <th className="px-4 py-2.5 text-center">
                        {isPt ? "Vencimento" : "Due"}
                      </th>
                      <th className="px-4 py-2.5 text-right">
                        {isPt ? "Ação" : "Action"}
                      </th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border/60">
                    {unpaidReferences.map((r) => {
                      const monthYear = `${r.year}-${String(r.month).padStart(2, "0")}`;
                      return (
                        <tr key={r.id} className="hover:bg-muted/30">
                          <td className="px-4 py-2.5 font-mono font-semibold">
                            {String(r.month).padStart(2, "0")}/{r.year}
                          </td>
                          <td className="px-4 py-2.5 text-center font-mono text-xs text-muted-foreground">
                            {formatShorterDate(r.reference_closing_date, locale)}
                          </td>
                          <td className="px-4 py-2.5 text-center font-mono text-xs text-muted-foreground">
                            {formatShorterDate(r.reference_date, locale)}
                          </td>
                          <td className="px-4 py-2.5 text-right">
                            <div className="inline-flex items-center justify-end gap-2">
                              <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                aria-label={
                                  isPt
                                    ? `Editar referência ${String(r.month).padStart(2, "0")}/${r.year}`
                                    : `Edit reference ${String(r.month).padStart(2, "0")}/${r.year}`
                                }
                                onClick={() => {
                                  setEditingRef(r);
                                  setEditRefClosingDate(r.reference_closing_date);
                                  setEditRefDueDate(r.reference_date);
                                }}
                              >
                                <Pencil className="h-3.5 w-3.5" />
                                <span>{isPt ? "Editar" : "Edit"}</span>
                              </Button>
                              <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => {
                                  setSrcMonthYear(monthYear);
                                  setDstMonthYear(nextMonthYear(monthYear));
                                }}
                              >
                                {isPt ? "Usar como origem" : "Use as source"}
                              </Button>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </CardContent>
        </Card>

        {editingRef && (
          <div
            role="dialog"
            aria-modal="true"
            aria-label={isPt ? "Editar referência" : "Edit reference"}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
            onClick={() => setEditingRef(null)}
          >
            <div
              className="w-full max-w-md rounded-xl border border-border bg-card p-5 shadow-xl"
              onClick={(e) => e.stopPropagation()}
            >
              <form
                className="space-y-4"
                onSubmit={(e: FormEvent) => {
                  e.preventDefault();
                  updateReferenceMutation.mutate();
                }}
              >
                <div className="flex items-center justify-between border-b border-border/60 pb-2.5">
                  <h3 className="text-base font-bold text-foreground">
                    {isPt ? "Editar referência" : "Edit reference"} —{" "}
                    <span className="font-mono">
                      {String(editingRef.month).padStart(2, "0")}/{editingRef.year}
                    </span>
                  </h3>
                </div>

                <div className="grid gap-4 sm:grid-cols-2">
                  <div className="space-y-1.5">
                    <Label htmlFor="edit-ref-closing">
                      {isPt ? "Data de fechamento" : "Closing date"}
                    </Label>
                    <Input
                      id="edit-ref-closing"
                      type="date"
                      value={editRefClosingDate}
                      onChange={(e) => setEditRefClosingDate(e.target.value)}
                      required
                    />
                  </div>
                  <div className="space-y-1.5">
                    <Label htmlFor="edit-ref-due">
                      {isPt ? "Data de vencimento" : "Due date"}
                    </Label>
                    <Input
                      id="edit-ref-due"
                      type="date"
                      value={editRefDueDate}
                      onChange={(e) => setEditRefDueDate(e.target.value)}
                      required
                    />
                  </div>
                </div>

                <div className="flex items-center justify-end gap-2 pt-2">
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => setEditingRef(null)}
                  >
                    {isPt ? "Cancelar" : "Cancel"}
                  </Button>
                  <Button
                    type="submit"
                    disabled={updateReferenceMutation.isPending}
                  >
                    {isPt ? "Salvar" : "Save"}
                  </Button>
                </div>
              </form>
            </div>
          </div>
        )}
      </div>
    );
  }

  if (view === "show") {
    const linkedBankAcc =
      detail?.user_bank_account_id !== null && detail?.user_bank_account_id !== undefined
        ? accounts.find((a) => a.id === detail.user_bank_account_id)
        : undefined;
    const categoryBreakdowns = detail
      ? aggregateCategoryBreakdowns(
          cardRows,
          (catId) => `/card-transactions?user_card_id=${detail.id}&category_id=${catId}`,
          (catName, builtIn) => translateCategoryName(catName, builtIn, locale),
        )
      : [];
    const entityBreakdowns = detail
      ? aggregateEntityBreakdowns(
          cardRows,
          (entId) => `/card-transactions?user_card_id=${detail.id}&entity_id=${entId}`,
        )
      : [];

    return (
      <div className="w-full space-y-4">
        {detail ? (
          <ShowDashboardShell
            title={detail.name}
            badges={
              <>
                <StatusBadge active={detail.active} />
                <span className="rounded-full bg-sky-100 px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-sky-900 dark:bg-sky-950/60 dark:text-sky-200">
                  {detail.card_kind}
                </span>
                <span className="rounded-full border border-border bg-background px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                  {detail.card_brand_name}
                </span>
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/cards"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=UserCard&item_id=${detail.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                {detail.card_transactions_count > 0 && (
                  <SafeLink
                    to={`/card-transactions?user_card_id=${detail.id}&all_months=1`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver transações" : "View transactions"}
                  </SafeLink>
                )}
                <SafeLink
                  to={`/cards/${detail.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                {detail.card_transactions_count === 0 && (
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
            <ShowSectionCard title={isPt ? "Resumo" : "Summary"}>
              <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <ShowStatCard
                  label={isPt ? "Transações" : "Transactions"}
                  value={detail.card_transactions_count}
                />
                <ShowStatCard
                  label={isPt ? "Gasto" : "Spent"}
                  value={formatCents(detail.card_transactions_total, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label="Status"
                  value={detail.active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
                />
                <ShowStatCard label={isPt ? "Cartão" : "Card"} value={detail.card_brand_name} />
                {detail.card_kind === "credit" ? (
                  <>
                    <ShowStatCard
                      label={isPt ? "Fechamento" : "Closing date"}
                      value={formatShorterDate(detail.current_closing_date, locale)}
                    />
                    <ShowStatCard
                      label={isPt ? "Vencimento" : "Due date"}
                      value={formatShorterDate(detail.current_due_date, locale)}
                    />
                    <ShowStatCard
                      label={isPt ? "Gasto mínimo" : "Min spend"}
                      value={
                        detail.min_spend !== null ? formatCents(detail.min_spend, intlLocale) : "-"
                      }
                      emphasis
                    />
                    <ShowStatCard
                      label={isPt ? "Limite" : "Credit limit"}
                      value={
                        detail.credit_limit !== null
                          ? formatCents(detail.credit_limit, intlLocale)
                          : "-"
                      }
                      emphasis
                    />
                  </>
                ) : detail.card_kind === "debit" ? (
                  <ShowStatCard
                    label={t.bankAccountLabel}
                    value={linkedBankAcc?.name ?? linkedBankAcc?.bank_name ?? "-"}
                  />
                ) : (
                  <ShowStatCard
                    label={t.cardKindLabel}
                    value={isPt ? "Pré-pago" : "Prepaid spending only"}
                  />
                )}
              </div>
            </ShowSectionCard>

            {detail.card_kind === "credit" && (
              <ShowSectionCard title={isPt ? "Referências" : "References"}>
                <ReferencesYearCarousel
                  references={references}
                  locale={locale}
                  isPt={isPt}
                  emptyLabel={t.noTransactions}
                />
              </ShowSectionCard>
            )}

            <ShowSectionCard title={isPt ? "Movimentação do Cartão" : "Card Movement"}>
              <MonthlyTrendSection
                cardRows={cardRows}
                intlLocale={intlLocale}
                isPt={isPt}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.subCategories} defaultOpen={false}>
              <AllocationBreakdownGrid
                entries={categoryBreakdowns}
                intlLocale={intlLocale}
                isPt={isPt}
                emptyLabel={t.noTransactions}
              />
            </ShowSectionCard>

            <ShowSectionCard title={t.subEntities} defaultOpen={false}>
              <AllocationBreakdownGrid
                entries={entityBreakdowns}
                intlLocale={intlLocale}
                isPt={isPt}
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
          targetName={deleteTarget?.name ?? null}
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
        title={t.userCardsTitle}
        newTo="/cards/new"
        newLabel={t.newCard}
        searchTerm={searchTerm}
        onSearchChange={setSearchTerm}
        searchPlaceholder={isPt ? "Filtrar por nome..." : "Filter by name..."}
        statusFilter={statusFilter}
        onStatusFilterChange={setStatusFilter}
        extraFilters={
          <Select
            ariaLabel={t.cardKindLabel}
            className="w-full sm:w-40"
            searchable={false}
            value={kindFilter}
            onValueChange={(val) =>
              setKindFilter(val as "all" | "credit" | "prepaid" | "debit")
            }
            options={[
              { value: "all", label: isPt ? "Todos os tipos" : "All kinds" },
              { value: "credit", label: "credit" },
              { value: "prepaid", label: "prepaid" },
              { value: "debit", label: "debit" },
            ]}
          />
        }
        empty={filteredCards.length === 0}
        headers={[
          { key: "kind", label: isPt ? "Tipo" : "Type", align: "center" },
          { key: "name", label: isPt ? "Cartão" : "Card", align: "center" },
          { key: "status", label: "Status", align: "center" },
          { key: "count", label: isPt ? "Qtd." : "Count", align: "right" },
          { key: "spent", label: isPt ? "Gasto" : "Spent", align: "right" },
          { key: "closing", label: isPt ? "Fechamento" : "Closing", align: "center" },
          { key: "due", label: isPt ? "Vencimento" : "Due", align: "center" },
          { key: "actions", label: "", align: "right" },
        ]}
        mobileCards={filteredCards.map((card) => {
          const brand = card.card_brand_name;
          const displayLabel =
            brand && brand !== card.name ? `${brand} - ${card.name}` : card.name;
          return (
            <div key={card.id} className="rounded-xl border border-border bg-card p-3 shadow-xs">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0 space-y-1">
                  <SafeLink to={`/cards/${card.id}`} className="block truncate font-semibold hover:underline">
                    {displayLabel}
                  </SafeLink>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Badge variant="outline">{card.card_kind}</Badge>
                    <StatusBadge active={card.active} />
                  </div>
                </div>
                <span className="shrink-0 font-mono text-sm font-bold">
                  {formatCents(card.card_transactions_total, intlLocale)}
                </span>
              </div>
              <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2">
                <div className="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground">
                  {card.card_transactions_count > 0 ? (
                    <SafeLink
                      to={`/card-transactions?user_card_id=${card.id}&all_months=1`}
                      className="font-mono font-semibold text-indigo-600 dark:text-sky-400"
                    >
                      {card.card_transactions_count} tx
                    </SafeLink>
                  ) : (
                    <span className="font-mono">0 tx</span>
                  )}
                  <span className="font-mono">
                    {isPt ? "Fecha" : "Close"} {formatShorterDate(card.current_closing_date, locale)}
                  </span>
                  <span className="font-mono">
                    {isPt ? "Vence" : "Due"} {formatShorterDate(card.current_due_date, locale)}
                  </span>
                </div>
                <div className="ml-auto shrink-0">
                  <TableRowActions
                    showTo={`/cards/${card.id}`}
                    editTo={`/cards/${card.id}/edit`}
                    referencesTo={
                      card.card_kind === "credit" ? `/cards/${card.id}/references` : undefined
                    }
                    onDelete={() => setDeleteTarget(card)}
                    itemLabel={displayLabel}
                  />
                </div>
              </div>
            </div>
          );
        })}
      >
        {filteredCards.map((card) => {
          const brand = card.card_brand_name;
          const displayLabel =
            brand && brand !== card.name ? `${brand} - ${card.name}` : card.name;
          return (
            <tr key={card.id} className="hover:bg-muted/30">
              <td className="px-3 py-2.5 text-center">
                <Badge variant="outline">{card.card_kind}</Badge>
              </td>
              <td className="px-3 py-2.5 text-center font-medium">
                <SafeLink to={`/cards/${card.id}`} className="hover:underline">
                  {displayLabel}
                </SafeLink>
              </td>
              <td className="px-3 py-2.5 text-center">
                <StatusBadge active={card.active} />
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {card.card_transactions_count > 0 ? (
                  <SafeLink
                    to={`/card-transactions?user_card_id=${card.id}&all_months=1`}
                    className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                  >
                    {card.card_transactions_count}
                  </SafeLink>
                ) : (
                  <span className="text-muted-foreground">0</span>
                )}
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {formatCents(card.card_transactions_total, intlLocale)}
              </td>
              <td className="px-3 py-2.5 text-center font-mono text-xs text-muted-foreground">
                {formatShorterDate(card.current_closing_date, locale)}
              </td>
              <td className="px-3 py-2.5 text-center font-mono text-xs text-muted-foreground">
                {formatShorterDate(card.current_due_date, locale)}
              </td>
              <td className="px-3 py-2.5 text-right">
                <TableRowActions
                  showTo={`/cards/${card.id}`}
                  editTo={`/cards/${card.id}/edit`}
                  referencesTo={
                    card.card_kind === "credit" ? `/cards/${card.id}/references` : undefined
                  }
                  onDelete={() => setDeleteTarget(card)}
                  itemLabel={displayLabel}
                />
              </td>
            </tr>
          );
        })}
      </DataIndexShell>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.name ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
      />
    </>
  );
}
