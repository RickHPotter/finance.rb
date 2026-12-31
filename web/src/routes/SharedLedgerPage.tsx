import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { BookOpen, CreditCard, Search, Wallet } from "lucide-react";
import { EntityAvatar } from "@/components/EntityAvatar";
import {
  fetchExternalSharedLedger,
  fetchInternalEntityLedger,
  fetchPublicAliasLedger,
  type SharedLedgerBookResponse,
} from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { formatCents } from "@/lib/money";

export type SharedLedgerSource =
  | { mode: "alias"; alias: string }
  | { mode: "shared"; shareToken: string }
  | { mode: "internal"; entityPublicId: string };

function formatMonthYear(monthYear: number, intlLocale: string): string {
  const year = Math.floor(monthYear / 100);
  const month = (monthYear % 100) - 1;
  const date = new Date(year, Math.max(0, month), 1);
  return new Intl.DateTimeFormat(intlLocale, {
    month: "short",
    year: "numeric",
  }).format(date);
}

function formatDate(raw: string, intlLocale: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(raw);
  if (!match) return raw;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return new Intl.DateTimeFormat(intlLocale, {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  }).format(date);
}

export function SharedLedgerPage({
  source,
  initialKind = "cash",
}: {
  source: SharedLedgerSource;
  initialKind?: "cash" | "card";
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";

  const [kind, setKind] = useState<"cash" | "card">(initialKind);
  const [selectedMonth, setSelectedMonth] = useState<number | undefined>(undefined);
  const [searchInput, setSearchInput] = useState("");
  const [searchTerm, setSearchTerm] = useState("");
  const [statusFilter, setStatusFilter] = useState<"all" | "paid" | "pending">("all");

  const queryKey = [
    "shared-ledger",
    source.mode,
    source.mode === "alias"
      ? source.alias
      : source.mode === "shared"
        ? source.shareToken
        : source.entityPublicId,
    kind,
    selectedMonth ?? "auto",
    searchTerm,
    statusFilter,
  ];

  const bookQuery = useQuery<SharedLedgerBookResponse>({
    queryKey,
    retry: false,
    queryFn: () => {
      const params = {
        kind,
        month_year: selectedMonth,
        search: searchTerm || undefined,
        paid: kind === "cash" && statusFilter === "paid" ? true : undefined,
        pending: kind === "cash" && statusFilter === "pending" ? true : undefined,
      };
      if (source.mode === "alias") {
        return fetchPublicAliasLedger(source.alias, params);
      }
      if (source.mode === "shared") {
        return fetchExternalSharedLedger(source.shareToken, params);
      }
      return fetchInternalEntityLedger(source.entityPublicId, params);
    },
  });

  if (bookQuery.isLoading) {
    return (
      <div className="mx-auto w-full max-w-5xl rounded-2xl border border-border bg-card p-8 text-center text-sm text-muted-foreground shadow-sm">
        {isPt ? "Carregando livro compartilhado..." : "Loading shared book..."}
      </div>
    );
  }

  if (bookQuery.isError || !bookQuery.data) {
    return (
      <div className="mx-auto w-full max-w-2xl rounded-2xl border border-border bg-card p-8 text-center shadow-sm">
        <BookOpen className="mx-auto mb-3 h-8 w-8 text-muted-foreground" aria-hidden="true" />
        <h1 className="text-lg font-bold text-foreground">
          {isPt ? "Livro compartilhado indisponível" : "Shared book unavailable"}
        </h1>
        <p className="mt-2 text-sm text-muted-foreground">
          {isPt
            ? "Este link não existe, expirou ou foi revogado."
            : "This shared link does not exist, has expired, or has been revoked."}
        </p>
      </div>
    );
  }

  const book = bookQuery.data;
  const activeMonth = book.selected_month_year;

  return (
    <div className="mx-auto w-full max-w-5xl space-y-4">
      <div className="rounded-2xl border border-border bg-card p-5 shadow-sm">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <EntityAvatar
              name={book.entity_name}
              avatarName={book.entity_avatar_name}
              sizeClass="size-12"
              iconClass="h-5 w-5"
            />
            <div>
              <h1 className="text-xl font-bold text-foreground">{book.entity_name}</h1>
              <p className="text-xs text-muted-foreground">
                {book.is_external_share
                  ? isPt
                    ? "Livro compartilhado (somente leitura)"
                    : "Shared ledger book (read-only)"
                  : isPt
                    ? "Livro interno da entidade"
                    : "Internal entity ledger book"}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2 rounded-full border border-border bg-background p-1">
            <button
              type="button"
              onClick={() => {
                setKind("cash");
                setSelectedMonth(undefined);
              }}
              className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold transition-colors ${
                kind === "cash"
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground hover:text-foreground"
              }`}
            >
              <Wallet className="h-3.5 w-3.5" aria-hidden="true" />
              {isPt ? "Caixa" : "Cash"}
            </button>
            <button
              type="button"
              onClick={() => {
                setKind("card");
                setSelectedMonth(undefined);
              }}
              className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold transition-colors ${
                kind === "card"
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground hover:text-foreground"
              }`}
            >
              <CreditCard className="h-3.5 w-3.5" aria-hidden="true" />
              {isPt ? "Cartão" : "Card"}
            </button>
          </div>
        </div>

        <form
          className="mt-4 flex flex-wrap items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            setSearchTerm(searchInput);
            setSelectedMonth(undefined);
          }}
        >
          <div className="relative flex-1 min-w-[200px]">
            <Search
              className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-muted-foreground"
              aria-hidden="true"
            />
            <input
              type="search"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder={isPt ? "Buscar descrição..." : "Search description..."}
              className="h-9 w-full rounded-md border border-border bg-background pl-8 pr-3 text-sm text-foreground focus:outline-none focus:ring-2 focus:ring-primary/40"
            />
          </div>

          {kind === "cash" && (
            <select
              aria-label={isPt ? "Status" : "Status"}
              value={statusFilter}
              onChange={(e) => {
                setStatusFilter(e.target.value as "all" | "paid" | "pending");
                setSelectedMonth(undefined);
              }}
              className="h-9 rounded-md border border-border bg-background px-2.5 text-sm text-foreground"
            >
              <option value="all">{isPt ? "Todos" : "All"}</option>
              <option value="paid">{isPt ? "Pagos" : "Paid"}</option>
              <option value="pending">{isPt ? "Pendentes" : "Pending"}</option>
            </select>
          )}

          <button
            type="submit"
            className="h-9 rounded-md bg-primary px-3 text-xs font-semibold text-primary-foreground hover:opacity-90"
          >
            {isPt ? "Filtrar" : "Filter"}
          </button>
        </form>

        {book.months.length > 0 && (
          <div className="mt-4 flex flex-wrap gap-1.5">
            {book.months.map((m) => {
              const isSelected = m.month_year === activeMonth;
              return (
                <button
                  key={m.month_year}
                  type="button"
                  onClick={() => setSelectedMonth(m.month_year)}
                  className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
                    isSelected
                      ? "border-primary bg-primary/10 text-primary font-semibold"
                      : "border-border bg-background text-muted-foreground hover:text-foreground"
                  }`}
                >
                  <span>{formatMonthYear(m.month_year, intlLocale)}</span>
                  <span className="rounded-full bg-muted px-1.5 py-0.5 text-[10px]">
                    {m.count}
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <div className="rounded-2xl border border-border bg-card shadow-sm">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border px-5 py-3">
          <div className="text-sm font-semibold text-foreground">
            {activeMonth
              ? formatMonthYear(activeMonth, intlLocale)
              : isPt
                ? "Sem lançamentos"
                : "No entries"}
          </div>
          <div className="text-sm font-bold text-foreground">
            {isPt ? "Total" : "Total"}: {formatCents(book.total_cents, intlLocale)} ({book.total_count})
          </div>
        </div>

        {book.rows.length === 0 ? (
          <div className="p-8 text-center text-sm text-muted-foreground">
            {isPt
              ? "Nenhum lançamento encontrado para os filtros selecionados."
              : "No entries found for the selected filters."}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="border-b border-border bg-muted/40 text-xs uppercase text-muted-foreground">
                <tr>
                  <th className="px-4 py-2.5">{isPt ? "Data" : "Date"}</th>
                  <th className="px-4 py-2.5">{isPt ? "Descrição" : "Description"}</th>
                  <th className="px-4 py-2.5">{isPt ? "Parcela" : "Inst."}</th>
                  <th className="px-4 py-2.5">{isPt ? "Origem" : "Account / Card"}</th>
                  <th className="px-4 py-2.5 text-right">{isPt ? "Valor" : "Amount"}</th>
                  <th className="px-4 py-2.5 text-center">{isPt ? "Status" : "Status"}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                {book.rows.map((row) => (
                  <tr key={row.installment_id} className="hover:bg-muted/30">
                    <td className="whitespace-nowrap px-4 py-2.5 text-xs text-muted-foreground">
                      {formatDate(row.date, intlLocale)}
                    </td>
                    <td className="px-4 py-2.5">
                      <div className="font-medium text-foreground">{row.description}</div>
                      {row.comment ? (
                        <div className="text-xs text-muted-foreground">{row.comment}</div>
                      ) : null}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-xs text-muted-foreground">
                      {row.number}/{row.total_installments}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-xs text-muted-foreground">
                      {row.owner_label ?? "-"}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-right font-mono font-semibold text-foreground">
                      {formatCents(row.price_cents, intlLocale)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-center">
                      <span
                        className={`inline-flex rounded-full px-2 py-0.5 text-[11px] font-semibold ${
                          row.paid
                            ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                            : "bg-amber-500/15 text-amber-700 dark:text-amber-300"
                        }`}
                      >
                        {row.paid
                          ? isPt
                            ? "Pago"
                            : "Paid"
                          : isPt
                            ? "Pendente"
                            : "Pending"}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
