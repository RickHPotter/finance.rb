import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { BookOpen, CreditCard, Search, Wallet } from "lucide-react";
import { EntityAvatar } from "@/components/EntityAvatar";
import { MonthYearHeader, MonthYearSelector } from "@/components/MonthYearSelector";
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
  const nowYear = new Date().getFullYear();

  const [kind, setKind] = useState<"cash" | "card">(initialKind);
  const [viewYear, setViewYear] = useState<number>(nowYear);
  const [selectedMonthYears, setSelectedMonthYears] = useState<number[] | undefined>(undefined);
  const [allMonths, setAllMonths] = useState<boolean>(false);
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
    allMonths ? "all" : (selectedMonthYears?.join(",") ?? "auto"),
    searchTerm,
    statusFilter,
  ];

  const bookQuery = useQuery<SharedLedgerBookResponse>({
    queryKey,
    retry: false,
    placeholderData: (prev) => prev,
    queryFn: () => {
      const params = {
        kind,
        all_months: allMonths || undefined,
        month_years:
          !allMonths && selectedMonthYears && selectedMonthYears.length > 0
            ? selectedMonthYears
            : undefined,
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

  const months = bookQuery.data?.months ?? [];
  const activeMonth = bookQuery.data?.selected_month_year ?? null;

  const availableYears = useMemo(() => {
    const years = new Set<number>([viewYear]);
    for (const m of months) {
      years.add(Math.floor(m.month_year / 100));
    }
    if (years.size === 0) years.add(nowYear);
    return Array.from(years).sort((a, b) => a - b);
  }, [months, viewYear, nowYear]);

  const countsByMonth = useMemo(() => {
    const map: Record<number, number> = {};
    for (const m of months) {
      if (Math.floor(m.month_year / 100) === viewYear) {
        map[m.month_year % 100] = m.count;
      }
    }
    return map;
  }, [months, viewYear]);

  const selectorSelectedMonths = useMemo(() => {
    if (allMonths) return [];
    if (selectedMonthYears !== undefined) return selectedMonthYears;
    return activeMonth ? [activeMonth] : [];
  }, [allMonths, selectedMonthYears, activeMonth]);

  const resetPeriod = () => {
    setAllMonths(false);
    setSelectedMonthYears(undefined);
  };

  const toggleMonthYear = (my: number) => {
    setAllMonths(false);
    setSelectedMonthYears((prev) => {
      const current = prev ?? (activeMonth ? [activeMonth] : []);
      if (current.includes(my)) {
        const next = current.filter((item) => item !== my);
        if (next.length === 0) {
          setAllMonths(true);
          return [];
        }
        return next;
      }
      return [...current, my].sort((a, b) => a - b);
    });
  };

  const toggleMonthYearRange = (fromMy: number, toMy: number) => {
    setAllMonths(false);
    const range: number[] = [];
    let y = Math.floor(fromMy / 100);
    let m = fromMy % 100;
    const endY = Math.floor(toMy / 100);
    const endM = toMy % 100;
    while (y < endY || (y === endY && m <= endM)) {
      range.push(y * 100 + m);
      m += 1;
      if (m > 12) {
        m = 1;
        y += 1;
      }
    }
    setSelectedMonthYears(range);
  };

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
  const periodLabel = allMonths
    ? isPt
      ? `Todos os períodos (${book.total_count})`
      : `All periods (${book.total_count})`
    : selectorSelectedMonths.length > 1
      ? `${selectorSelectedMonths.length} ${isPt ? "meses" : "months"} (${book.total_count})`
      : activeMonth
        ? `${formatMonthYear(activeMonth, intlLocale)} (${book.total_count})`
        : isPt
          ? "Sem lançamentos"
          : "No entries";

  return (
    <div className="mx-auto w-full max-w-5xl space-y-4">
      <div className="rounded-2xl border border-border bg-card p-3.5 shadow-sm sm:p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3">
            <EntityAvatar
              name={book.entity_name}
              avatarName={book.entity_avatar_name}
              sizeClass="size-11 sm:size-12"
              iconClass="h-5 w-5"
            />
            <div className="min-w-0">
              <h1 className="truncate text-lg font-bold text-foreground sm:text-xl">
                {book.entity_name}
              </h1>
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

          <div className="flex items-center gap-1 rounded-full border border-border bg-background p-1">
            <button
              type="button"
              onClick={() => {
                setKind("cash");
                resetPeriod();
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
                resetPeriod();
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

        <div className="mt-4">
          <MonthYearSelector
            year={viewYear}
            month={null}
            years={availableYears}
            selectedMonthYears={selectorSelectedMonths}
            countsByMonth={countsByMonth}
            onChangeYear={setViewYear}
            onSelectMonth={(nextMonth) => {
              if (nextMonth === null) {
                setAllMonths(true);
                setSelectedMonthYears([]);
              } else {
                toggleMonthYear(viewYear * 100 + nextMonth);
              }
            }}
            onToggleMonthYear={toggleMonthYear}
            onSelectOnlyMonthYear={(my) => {
              setAllMonths(false);
              setSelectedMonthYears([my]);
            }}
            onToggleMonthYearRange={toggleMonthYearRange}
            onSelectAll={() => {
              setAllMonths(true);
              setSelectedMonthYears([]);
            }}
          />
        </div>

        <form
          className="mt-4 flex flex-col gap-2 sm:flex-row sm:items-center"
          onSubmit={(e) => {
            e.preventDefault();
            setSearchTerm(searchInput);
            resetPeriod();
          }}
        >
          <div className="relative min-w-0 flex-1">
            <Search
              className="pointer-events-none absolute top-2.5 left-2.5 h-4 w-4 text-muted-foreground"
              aria-hidden="true"
            />
            <input
              id="search_term"
              type="search"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder={isPt ? "Buscar descrição..." : "Search description..."}
              className="h-9 w-full rounded-md border border-border bg-background pr-3 pl-8 text-sm text-foreground focus:ring-2 focus:ring-primary/40 focus:outline-none"
            />
          </div>

          <div className="flex items-center gap-2">
            {kind === "cash" && (
              <select
                aria-label={isPt ? "Status" : "Status"}
                value={statusFilter}
                onChange={(e) => {
                  setStatusFilter(e.target.value as "all" | "paid" | "pending");
                  resetPeriod();
                }}
                className="h-9 flex-1 rounded-md border border-border bg-background px-2.5 text-sm text-foreground sm:flex-none"
              >
                <option value="all">{isPt ? "Todos" : "All"}</option>
                <option value="paid">{isPt ? "Pagos" : "Paid"}</option>
                <option value="pending">{isPt ? "Pendentes" : "Pending"}</option>
              </select>
            )}

            <button
              type="submit"
              className="h-9 rounded-md bg-primary px-4 text-xs font-semibold text-primary-foreground hover:opacity-90"
            >
              {isPt ? "Filtrar" : "Filter"}
            </button>
          </div>
        </form>
      </div>

      <div className="space-y-3">
        <MonthYearHeader periodLabel={periodLabel} totalCents={book.total_cents} />

        {book.rows.length === 0 ? (
          <div className="rounded-2xl border border-border bg-card p-8 text-center text-sm text-muted-foreground shadow-sm">
            {isPt
              ? "Nenhum lançamento encontrado para os filtros selecionados."
              : "No entries found for the selected filters."}
          </div>
        ) : (
          <div className="space-y-2.5">
            {book.rows.map((row) => (
              <article
                key={row.installment_id}
                className="rounded-xl border border-border bg-card p-3.5 shadow-sm transition-colors hover:bg-muted/20 sm:p-4"
              >
                <div className="grid gap-2.5 md:grid-cols-[minmax(0,1fr)_auto_auto_auto_auto] md:items-center md:gap-4">
                  <div className="min-w-0 text-left">
                    <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground md:hidden">
                      {isPt ? "Descrição" : "Description"}
                    </p>
                    <p className="break-words font-semibold text-foreground">{row.description}</p>
                    {row.comment ? (
                      <p className="mt-0.5 break-words text-xs text-muted-foreground">
                        {row.comment}
                      </p>
                    ) : null}
                  </div>

                  <div className="grid grid-cols-3 gap-2 md:contents">
                    <div className="min-w-0 text-left md:text-right">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
                        {isPt ? "Data" : "Date"}
                      </p>
                      <p className="mt-0.5 whitespace-nowrap text-xs text-foreground sm:text-sm">
                        {formatDate(row.date, intlLocale)}
                      </p>
                    </div>

                    <div className="min-w-0 text-left md:text-right">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
                        {isPt ? "Parcela" : "Inst."}
                      </p>
                      <p className="mt-0.5 whitespace-nowrap text-xs text-foreground sm:text-sm">
                        {row.number}/{row.total_installments}
                      </p>
                    </div>

                    <div className="min-w-0 text-left md:text-right">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
                        {kind === "card"
                          ? isPt
                            ? "Cartão"
                            : "Card"
                          : isPt
                            ? "Conta"
                            : "Account"}
                      </p>
                      <p className="mt-0.5 truncate text-xs text-foreground sm:text-sm">
                        {row.owner_label ?? "-"}
                      </p>
                    </div>
                  </div>

                  <div className="flex items-center justify-between gap-3 border-t border-border/60 pt-2 md:flex-col md:items-end md:justify-center md:gap-1 md:border-t-0 md:pt-0">
                    <span className="whitespace-nowrap font-mono text-sm font-bold text-foreground sm:text-base">
                      {formatCents(row.price_cents, intlLocale)}
                    </span>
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
                  </div>
                </div>
              </article>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
