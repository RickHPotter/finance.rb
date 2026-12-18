import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, History, ListFilter, Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import {
  ConfirmDeleteDialog,
  DataIndexShell,
  StatusBadge,
  TableRowActions,
  type ResourceStatusFilter,
} from "@/components/DataResourceTable";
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
  updateUserCardApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents, formatShorterDate } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { ReferenceMergeMode } from "@/types/generated/ReferenceMergeMode";
import type { UserCardDto } from "@/types/generated/UserCardDto";

export function UserCardsPage({
  view = "index",
  userCardId,
}: {
  view?: "index" | "new" | "show" | "edit";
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
  const [dueDay, setDueDay] = useState("10");
  const [closingDays, setClosingDays] = useState("7");
  const [creditLimitCents, setCreditLimitCents] = useState(500000);
  const [debitBankAccId, setDebitBankAccId] = useState("");
  const [active, setActive] = useState(true);

  // Billing References & Merge state (strictly inside #edit)
  const [srcMonthYear, setSrcMonthYear] = useState("2027-02");
  const [dstMonthYear, setDstMonthYear] = useState("2027-03");
  const [mergeMode, setMergeMode] = useState<ReferenceMergeMode>("combine_into_target");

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
    enabled: (view === "show" || view === "edit") && userCardId !== undefined,
  });

  const detail = detailQuery.data;
  const referencesQuery = useQuery({
    queryKey: ["card_references", userCardId],
    queryFn: () => listCardReferences(userCardId!),
    enabled:
      (view === "show" || view === "edit") &&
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

  useEffect(() => {
    if (view === "edit" && detail) {
      setCatalogCardId(String(detail.card_id));
      setCardName(detail.name);
      setCardKind(
        detail.card_kind === "prepaid" || detail.card_kind === "debit"
          ? detail.card_kind
          : "credit",
      );
      setDueDay(detail.due_date_day !== null ? String(detail.due_date_day) : "10");
      setClosingDays(detail.days_until_due_date !== null ? String(detail.days_until_due_date) : "7");
      setCreditLimitCents(detail.credit_limit ?? 0);
      setDebitBankAccId(detail.user_bank_account_id !== null ? String(detail.user_bank_account_id) : "");
      setActive(detail.active);
    }
  }, [view, detail]);

  const handleApiError = (err: unknown) => {
    const msg =
      err instanceof ApiClientError
        ? translateErrorKey(locale, err.body.error_key)
        : translateErrorKey(locale);
    setErrorText(msg);
    notifyError(msg);
  };

  const createMutation = useMutation({
    mutationFn: () =>
      createUserCardApi({
        card_id: Number(catalogCardId || cardsCatalog[0]?.id),
        name: cardName.trim() || undefined,
        card_kind: cardKind,
        due_date_day: cardKind === "credit" ? Number(dueDay) : undefined,
        days_until_due_date: cardKind === "credit" ? Number(closingDays) : undefined,
        min_spend: cardKind === "credit" ? 0 : undefined,
        credit_limit: cardKind === "credit" ? Math.abs(creditLimitCents) : undefined,
        user_bank_account_id:
          cardKind === "debit" && debitBankAccId ? Number(debitBankAccId) : undefined,
      }),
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
        due_date_day: cardKind === "credit" ? Number(dueDay) : undefined,
        days_until_due_date: cardKind === "credit" ? Number(closingDays) : undefined,
        min_spend: cardKind === "credit" ? detail?.min_spend ?? 0 : undefined,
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
      if (view === "show") navigate("/cards");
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
      await queryClient.invalidateQueries({ queryKey: ["card_references", userCardId] });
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
    const handleSubmit = (e: FormEvent) => {
      e.preventDefault();
      if (isEdit) updateMutation.mutate();
      else createMutation.mutate();
    };

    return (
      <div className="w-full space-y-6">
        <FormScreenShell
          title={isEdit ? `${t.editLabel}: ${detail?.name ?? `#${userCardId}`}` : t.createCard}
          backTo="/cards"
          errorText={errorText}
        >
          <form className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3" onSubmit={handleSubmit}>
            {!isEdit && (
              <div className="space-y-1">
                <Label htmlFor="card-catalog">{t.userCardsTitle}</Label>
                <Select
                  id="card-catalog"
                  value={String(catalogCardId || cardsCatalog[0]?.id || "")}
                  onValueChange={setCatalogCardId}
                  options={cardsCatalog.map((c) => ({
                    value: String(c.id),
                    label: c.card_name,
                  }))}
                />
              </div>
            )}
            <div className="space-y-1">
              <Label htmlFor="card-name">{t.cardLabel}</Label>
              <Input
                id="card-name"
                placeholder={t.cardLabel}
                value={cardName}
                onChange={(e) => setCardName(e.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="card-kind">{t.cardKindLabel}</Label>
              <Select
                id="card-kind"
                ariaLabel={t.cardKindLabel}
                searchable={false}
                value={cardKind}
                onValueChange={(val) => setCardKind(val as "credit" | "prepaid" | "debit")}
                options={[
                  { value: "credit", label: "credit" },
                  { value: "prepaid", label: "prepaid" },
                  { value: "debit", label: "debit" },
                ]}
              />
            </div>
            {cardKind === "credit" && (
              <>
                <div className="space-y-1">
                  <Label htmlFor="card-due-day">{t.dueDayLabel}</Label>
                  <Input
                    id="card-due-day"
                    type="number"
                    value={dueDay}
                    onChange={(e) => setDueDay(e.target.value)}
                  />
                </div>
                <div className="space-y-1">
                  <Label htmlFor="card-closing-days">{t.closingDaysLabel}</Label>
                  <Input
                    id="card-closing-days"
                    type="number"
                    value={closingDays}
                    onChange={(e) => setClosingDays(e.target.value)}
                  />
                </div>
                <CurrencyInput
                  id="card-credit-limit"
                  label={t.amountLabel}
                  valueCents={creditLimitCents}
                  onChangeCents={setCreditLimitCents}
                  forceIncome
                />
              </>
            )}
            {cardKind === "debit" && (
              <div className="space-y-1">
                <Label htmlFor="card-debit-acc">{t.bankAccountLabel}</Label>
                <Select
                  id="card-debit-acc"
                  value={debitBankAccId}
                  onValueChange={setDebitBankAccId}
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
            {isEdit && (
              <label className="flex items-center gap-2 text-sm sm:col-span-2 lg:col-span-3">
                <input
                  type="checkbox"
                  checked={active}
                  onChange={(e) => setActive(e.target.checked)}
                />
                <span>{isPt ? "Ativo" : "Active"}</span>
              </label>
            )}
            <div className="sm:col-span-2 lg:col-span-3">
              <Button
                type="submit"
                disabled={createMutation.isPending || updateMutation.isPending}
              >
                {isEdit ? t.saveChanges : t.createCard}
              </Button>
            </div>
          </form>
        </FormScreenShell>

        {isEdit && detail?.card_kind === "credit" && (
          <Card>
            <CardHeader>
              <CardTitle>{t.referencesTitle}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex flex-wrap items-end gap-2">
                <div className="space-y-1">
                  <Label htmlFor="ref-src">Source</Label>
                  <Input
                    id="ref-src"
                    value={srcMonthYear}
                    onChange={(e) => setSrcMonthYear(e.target.value)}
                  />
                </div>
                <div className="space-y-1">
                  <Label htmlFor="ref-dst">Target</Label>
                  <Input
                    id="ref-dst"
                    value={dstMonthYear}
                    onChange={(e) => setDstMonthYear(e.target.value)}
                  />
                </div>
                <Select
                  className="w-56"
                  searchable={false}
                  value={mergeMode}
                  onValueChange={(val) => setMergeMode(val as ReferenceMergeMode)}
                  options={[
                    { value: "combine_into_target", label: "combine_into_target" },
                    { value: "reallocate_installments", label: "reallocate_installments" },
                  ]}
                />
                <Button onClick={() => mergeMutation.mutate()}>{t.mergeReferences}</Button>
              </div>
              <ul className="divide-y divide-border rounded-md border border-border text-xs">
                {references.map((r) => (
                  <li key={r.id} className="flex items-center justify-between p-2">
                    <span>
                      {String(r.month).padStart(2, "0")}/{r.year}
                    </span>
                    <span>
                      Close: {r.reference_closing_date} · Due: {r.reference_date}
                    </span>
                  </li>
                ))}
              </ul>
            </CardContent>
          </Card>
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
                  <Button
                    type="button"
                    variant="destructive"
                    size="sm"
                    onClick={() => setDeleteTarget(detail)}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {t.deleteItem}
                  </Button>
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
            className="w-40"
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
