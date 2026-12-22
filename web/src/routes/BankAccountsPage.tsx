import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, History, ListFilter, Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
  ConfirmDeleteDialog,
  DataIndexShell,
  StatusBadge,
  TableRowActions,
  type ResourceStatusFilter,
} from "@/components/DataResourceTable";
import {
  ActiveStatusCard,
  FormActionRow,
  OutdoorInput,
} from "@/components/FormPrimitives";
import { FormScreenShell, SafeLink, useSafeNavigate } from "@/components/ScreenChrome";
import {
  AllocationBreakdownGrid,
  MonthlyTrendSection,
  ShowDashboardShell,
  ShowSectionCard,
  ShowStatCard,
  aggregateCategoryBreakdowns,
  aggregateEntityBreakdowns,
} from "@/components/ShowDashboard";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select } from "@/components/ui/select";
import {
  ApiClientError,
  createUserBankAccountApi,
  deleteUserBankAccountApi,
  getUserBankAccount,
  listBanks,
  listCashInstallmentIndex,
  listUserBankAccounts,
  updateUserBankAccountApi,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, translateCategoryName, translateErrorKey } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import { useNotifications } from "@/lib/notifications";
import type { UserBankAccountDto } from "@/types/generated/UserBankAccountDto";

export function BankAccountsPage({
  view = "index",
  accountId,
}: {
  view?: "index" | "new" | "show" | "edit";
  accountId?: number;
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
  const [deleteTarget, setDeleteTarget] = useState<UserBankAccountDto | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  // Form states (for new & edit)
  const [bankId, setBankId] = useState("");
  const [name, setName] = useState("");
  const [agencyNumber, setAgencyNumber] = useState("");
  const [accountNumber, setAccountNumber] = useState("");
  const [active, setActive] = useState(true);

  const banksQuery = useQuery({ queryKey: ["banks"], queryFn: listBanks });
  const accountsQuery = useQuery({
    queryKey: ["user_bank_accounts"],
    queryFn: listUserBankAccounts,
    enabled: view === "index",
  });
  const detailQuery = useQuery({
    queryKey: ["user_bank_account", accountId],
    queryFn: () => getUserBankAccount(accountId!),
    enabled: (view === "show" || view === "edit") && accountId !== undefined,
  });

  const banks = Array.isArray(banksQuery.data) ? banksQuery.data : [];
  const accounts = Array.isArray(accountsQuery.data) ? accountsQuery.data : [];
  const detail = detailQuery.data;

  const accountInstallmentsQuery = useQuery({
    queryKey: ["cash_installments", "account-show", accountId],
    queryFn: () =>
      listCashInstallmentIndex({ all_month_years: true, user_bank_account_id: accountId! }),
    enabled: view === "show" && accountId !== undefined,
  });
  const accountRows = accountInstallmentsQuery.data?.rows ?? [];

  useEffect(() => {
    if (view === "new") {
      setBankId("");
      setName("");
      setAgencyNumber("");
      setAccountNumber("");
      setActive(true);
    } else if (view === "edit" && detail) {
      setBankId(String(detail.bank_id));
      setName(detail.name ?? "");
      setAgencyNumber(detail.agency_number !== null ? String(detail.agency_number) : "");
      setAccountNumber(detail.account_number !== null ? String(detail.account_number) : "");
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
    mutationFn: async () => {
      const created = await createUserBankAccountApi({
        bank_id: Number(bankId || banks[0]?.id),
        name: name.trim(),
        agency_number: agencyNumber.trim() ? Number(agencyNumber) : undefined,
        account_number: accountNumber.trim() ? Number(accountNumber) : undefined,
      });
      if (!active) {
        return updateUserBankAccountApi(created.id, { active: false });
      }
      return created;
    },
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Conta bancária criada." : "Bank account created.");
      await queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] });
      navigate("/accounts");
    },
    onError: handleApiError,
  });

  const updateMutation = useMutation({
    mutationFn: () =>
      updateUserBankAccountApi(accountId!, {
        bank_id: Number(bankId || detail?.bank_id),
        name: name.trim(),
        agency_number: agencyNumber.trim() ? Number(agencyNumber) : null,
        account_number: accountNumber.trim() ? Number(accountNumber) : null,
        active,
      }),
    onSuccess: async () => {
      setErrorText(null);
      notifySuccess(isPt ? "Conta bancária atualizada." : "Bank account updated.");
      await queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] });
      await queryClient.invalidateQueries({ queryKey: ["user_bank_account", accountId] });
      navigate("/accounts");
    },
    onError: handleApiError,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: number) => deleteUserBankAccountApi(id),
    onSuccess: async () => {
      setErrorText(null);
      setDeleteTarget(null);
      notifySuccess(isPt ? "Conta bancária excluída." : "Bank account deleted.");
      await queryClient.invalidateQueries({ queryKey: ["user_bank_accounts"] });
      if (view === "show" || view === "edit") navigate("/accounts");
    },
    onError: (err) => {
      setDeleteTarget(null);
      handleApiError(err);
    },
  });

  const filteredAccounts = useMemo(() => {
    const q = searchTerm.trim().toLowerCase();
    return accounts.filter((acc) => {
      if (statusFilter === "active" && !acc.active) return false;
      if (statusFilter === "inactive" && acc.active) return false;
      if (q) {
        const label = `${acc.bank_name ?? ""} ${acc.name ?? ""}`.toLowerCase();
        if (!label.includes(q)) return false;
      }
      return true;
    });
  }, [accounts, searchTerm, statusFilter]);

  if (view === "new" || view === "edit") {
    const isEdit = view === "edit";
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
          backTo="/accounts"
          errorText={errorText}
        >
          <form className="space-y-6" onSubmit={handleSubmit}>
            <OutdoorInput
              id="acc-name"
              aria-label={t.bankAccountLabel}
              placeholder={t.bankAccountLabel}
              value={name}
              onChange={(e) => setName(e.target.value)}
              autoFocus
              autoComplete="off"
              required
            />

            <div className="grid gap-4 md:grid-cols-3">
              <div className="space-y-1.5">
                <Label htmlFor="acc-bank">{t.bankAccountsTitle}</Label>
                <Select
                  id="acc-bank"
                  value={String(bankId || banks[0]?.id || "")}
                  onValueChange={setBankId}
                  searchable
                  options={banks.map((b) => ({
                    value: String(b.id),
                    label: b.bank_name,
                  }))}
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="acc-agency">{isPt ? "Agência" : "Agency"}</Label>
                <Input
                  id="acc-agency"
                  type="number"
                  min={1}
                  max={9999}
                  value={agencyNumber}
                  onChange={(e) => setAgencyNumber(e.target.value)}
                />
              </div>
              <div className="space-y-1.5">
                <Label htmlFor="acc-number">{isPt ? "Conta" : "Account number"}</Label>
                <Input
                  id="acc-number"
                  type="number"
                  min={1}
                  max={999_999_999}
                  value={accountNumber}
                  onChange={(e) => setAccountNumber(e.target.value)}
                />
              </div>
            </div>

            <ActiveStatusCard
              id="acc-active"
              checked={active}
              onChange={setActive}
              label={isPt ? "Ativo" : "Active"}
              description={
                isPt
                  ? "Exibir esta conta nos seletores e lançamentos ativos."
                  : "Show this bank account in active selectors and ledgers."
              }
            />

            <FormActionRow
              submitting={createMutation.isPending || updateMutation.isPending}
              deleting={deleteMutation.isPending}
              onDelete={isEdit && detail ? () => setDeleteTarget(detail) : undefined}
            />
          </form>
        </FormScreenShell>

        {isEdit && (
          <ConfirmDeleteDialog
            open={deleteTarget !== null}
            targetName={deleteTarget?.name ?? deleteTarget?.bank_name ?? null}
            pending={deleteMutation.isPending}
            onClose={() => setDeleteTarget(null)}
            onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          />
        )}
      </>
    );
  }

  if (view === "show") {
    const categoryBreakdowns = detail
      ? aggregateCategoryBreakdowns(
          accountRows,
          (catId) => `/cash?user_bank_account_id=${detail.id}&category_id=${catId}`,
          (catName, builtIn) => translateCategoryName(catName, builtIn, locale),
        )
      : [];
    const entityBreakdowns = detail
      ? aggregateEntityBreakdowns(
          accountRows,
          (entId) => `/cash?user_bank_account_id=${detail.id}&entity_id=${entId}`,
        )
      : [];

    return (
      <div className="w-full space-y-4">
        {detail ? (
          <ShowDashboardShell
            title={detail.name || detail.bank_name}
            badges={
              <>
                <StatusBadge active={detail.active} />
                <span className="rounded-full border border-border bg-background px-3 py-1 text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                  {detail.bank_name}
                </span>
              </>
            }
            actions={
              <>
                <SafeLink
                  to="/accounts"
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                  {t.backLabel}
                </SafeLink>
                <SafeLink
                  to={`/audits?item_type=UserBankAccount&item_id=${detail.id}`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                >
                  <History className="h-3.5 w-3.5" />
                  {isPt ? "Histórico" : "History"}
                </SafeLink>
                {detail.cash_transactions_count > 0 && (
                  <SafeLink
                    to={`/cash?user_bank_account_id=${detail.id}`}
                    className="inline-flex h-9 items-center gap-1.5 rounded-md border border-border bg-background px-3 text-sm font-medium hover:bg-accent"
                  >
                    <ListFilter className="h-3.5 w-3.5" />
                    {isPt ? "Ver transações" : "View transactions"}
                  </SafeLink>
                )}
                <SafeLink
                  to={`/accounts/${detail.id}/edit`}
                  className="inline-flex h-9 items-center gap-1.5 rounded-md border border-sky-500 bg-sky-100 px-3 text-sm font-medium text-sky-900 hover:bg-sky-500 hover:text-white dark:bg-sky-950/60 dark:text-sky-200"
                >
                  <Pencil className="h-3.5 w-3.5" />
                  {t.editLabel}
                </SafeLink>
                {detail.cash_transactions_count === 0 && (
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
                  label={isPt ? "Saldo" : "Balance"}
                  value={formatCents(detail.balance, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label={isPt ? "Transações" : "Transactions"}
                  value={detail.cash_transactions_count}
                />
                <ShowStatCard
                  label={isPt ? "Total movimentado" : "Total spent"}
                  value={formatCents(detail.cash_transactions_total, intlLocale)}
                  emphasis
                />
                <ShowStatCard
                  label="Status"
                  value={detail.active ? (isPt ? "Ativo" : "Active") : isPt ? "Inativo" : "Inactive"}
                />
                <ShowStatCard label={isPt ? "Banco" : "Bank"} value={detail.bank_name} />
                <ShowStatCard
                  label={isPt ? "Agência" : "Agency"}
                  value={detail.agency_number ?? "-"}
                />
                <ShowStatCard
                  label={isPt ? "Conta" : "Account"}
                  value={detail.account_number ?? "-"}
                />
                <ShowStatCard
                  label={`${t.incomeLabel} / ${t.outcomeLabel}`}
                  value={
                    <span className="font-mono text-sm">
                      <span className="text-emerald-600 dark:text-emerald-400">
                        {formatCents(detail.income_total, intlLocale)}
                      </span>
                      {" / "}
                      <span className="text-rose-600 dark:text-rose-400">
                        {formatCents(detail.outcome_total, intlLocale)}
                      </span>
                    </span>
                  }
                />
              </div>
            </ShowSectionCard>

            <ShowSectionCard title={isPt ? "Movimentação da Conta" : "Account Movement"}>
              <MonthlyTrendSection
                cashRows={accountRows}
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
          targetName={deleteTarget?.name ?? deleteTarget?.bank_name ?? null}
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
        title={t.bankAccountsTitle}
        newTo="/accounts/new"
        newLabel={t.newAccount}
        searchTerm={searchTerm}
        onSearchChange={setSearchTerm}
        searchPlaceholder={isPt ? "Filtrar por nome..." : "Filter by name..."}
        statusFilter={statusFilter}
        onStatusFilterChange={setStatusFilter}
        empty={filteredAccounts.length === 0}
        headers={[
          { key: "bank", label: isPt ? "Banco" : "Bank", align: "center" },
          { key: "status", label: "Status", align: "center" },
          { key: "count", label: isPt ? "Qtd." : "Count", align: "right" },
          { key: "spent", label: isPt ? "Movimentado" : "Spent", align: "right" },
          { key: "actions", label: "", align: "right" },
        ]}
        mobileCards={filteredAccounts.map((acc) => {
          const bankPrefix = acc.bank_name ?? "Bank";
          const displayLabel =
            acc.name && acc.name !== bankPrefix ? `${bankPrefix} - ${acc.name}` : acc.name ?? bankPrefix;
          return (
            <div key={acc.id} className="rounded-xl border border-border bg-card p-3 shadow-xs">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0 space-y-1">
                  <SafeLink to={`/accounts/${acc.id}`} className="block truncate font-semibold hover:underline">
                    {displayLabel}
                  </SafeLink>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <StatusBadge active={acc.active} />
                    <span className="font-mono text-xs font-semibold">
                      {formatCents(acc.cash_transactions_total, intlLocale)}
                    </span>
                  </div>
                </div>
                {acc.cash_transactions_count > 0 ? (
                  <SafeLink
                    to={`/cash?user_bank_account_id=${acc.id}`}
                    className="shrink-0 rounded-full bg-indigo-500/10 px-2.5 py-0.5 font-mono text-xs font-semibold text-indigo-600 dark:text-sky-400"
                  >
                    {acc.cash_transactions_count} tx
                  </SafeLink>
                ) : (
                  <span className="shrink-0 font-mono text-xs text-muted-foreground">0 tx</span>
                )}
              </div>
              <div className="mt-2.5 flex justify-end border-t border-border/60 pt-2">
                <TableRowActions
                  showTo={`/accounts/${acc.id}`}
                  editTo={`/accounts/${acc.id}/edit`}
                  onDelete={() => setDeleteTarget(acc)}
                  itemLabel={displayLabel}
                />
              </div>
            </div>
          );
        })}
      >
        {filteredAccounts.map((acc) => {
          const bankPrefix = acc.bank_name ?? "Bank";
          const displayLabel =
            acc.name && acc.name !== bankPrefix ? `${bankPrefix} - ${acc.name}` : acc.name ?? bankPrefix;
          const agencyHover = `${isPt ? "Agência" : "Agency"}: ${acc.agency_number ?? "-"} · ${isPt ? "Conta" : "Account"}: ${acc.account_number ?? "-"}`;
          const spentHover = `${t.incomeLabel}: ${formatCents(acc.income_total, intlLocale)} · ${t.outcomeLabel}: ${formatCents(acc.outcome_total, intlLocale)}`;

          return (
            <tr key={acc.id} className="hover:bg-muted/30">
              <td className="px-3 py-2.5 text-center font-medium" title={agencyHover}>
                <SafeLink to={`/accounts/${acc.id}`} className="hover:underline">
                  {displayLabel}
                </SafeLink>
              </td>
              <td className="px-3 py-2.5 text-center">
                <StatusBadge active={acc.active} />
              </td>
              <td className="px-3 py-2.5 text-right font-mono">
                {acc.cash_transactions_count > 0 ? (
                  <SafeLink
                    to={`/cash?user_bank_account_id=${acc.id}`}
                    className="font-semibold text-indigo-600 hover:underline dark:text-sky-400"
                  >
                    {acc.cash_transactions_count}
                  </SafeLink>
                ) : (
                  <span className="text-muted-foreground">0</span>
                )}
              </td>
              <td className="px-3 py-2.5 text-right font-mono" title={spentHover}>
                {formatCents(acc.cash_transactions_total, intlLocale)}
              </td>
              <td className="px-3 py-2.5 text-right">
                <TableRowActions
                  showTo={`/accounts/${acc.id}`}
                  editTo={`/accounts/${acc.id}/edit`}
                  onDelete={() => setDeleteTarget(acc)}
                  itemLabel={displayLabel}
                />
              </td>
            </tr>
          );
        })}
      </DataIndexShell>

      <ConfirmDeleteDialog
        open={deleteTarget !== null}
        targetName={deleteTarget?.name ?? deleteTarget?.bank_name ?? null}
        pending={deleteMutation.isPending}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
      />
    </>
  );
}
