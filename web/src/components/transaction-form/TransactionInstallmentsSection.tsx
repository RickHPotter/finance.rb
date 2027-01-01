import { ChevronDown, ChevronLeft, ChevronRight, ChevronUp, Lock, Unlock } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { Time24hInput } from "@/components/DatetimePickerInput";
import { useAuth } from "@/lib/auth-context";
import { formatCents } from "@/lib/money";
import { cn } from "@/lib/utils";
import type { CashInstallmentDto } from "@/types/generated/CashInstallmentDto";
import type { CardInstallmentDto } from "@/types/generated/CardInstallmentDto";

export interface InstallmentDraftItem {
  key: string;
  number: number;
  date: string;
  month: number;
  year: number;
  priceCents: number;
  paid: boolean;
  locked: boolean;
}

function clampedUtcDate(year: number, month: number, day: number): Date {
  const lastDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return new Date(Date.UTC(year, month - 1, Math.min(Math.max(1, day), lastDay)));
}

function addMonthsToYearMonth(
  year: number,
  month: number,
  offsetMonths: number,
): { month: number; year: number } {
  const dt = new Date(Date.UTC(year, month - 1 + offsetMonths, 1));
  return {
    month: dt.getUTCMonth() + 1,
    year: dt.getUTCFullYear(),
  };
}

function splitDateAndTime(raw: string): { datePart: string; timePart: string } {
  const [datePart, rest] = raw.split("T");
  const timePart = rest ? rest.slice(0, 5) : "12:00";
  return {
    datePart: datePart || new Date().toISOString().slice(0, 10),
    timePart: /^\d{2}:\d{2}$/.test(timePart) ? timePart : "12:00",
  };
}

function addMonthsToIso(
  isoDate: string,
  offsetMonths: number,
  fixedDay?: number | null,
): { date: string; month: number; year: number } {
  const { datePart, timePart } = splitDateAndTime(isoDate);
  const hasTime = isoDate.includes("T");
  const [y, m, d] = datePart.split("-").map(Number);
  const baseYear = Number.isFinite(y) ? y : new Date().getUTCFullYear();
  const baseMonth = Number.isFinite(m) ? m : new Date().getUTCMonth() + 1;
  const baseDay = fixedDay && fixedDay >= 1 ? fixedDay : Number.isFinite(d) ? d : 1;

  const dt = new Date(Date.UTC(baseYear, baseMonth - 1 + offsetMonths, 1));
  const finalDt = clampedUtcDate(dt.getUTCFullYear(), dt.getUTCMonth() + 1, baseDay);
  const isoDay = finalDt.toISOString().slice(0, 10);
  return {
    date: hasTime ? `${isoDay}T${timePart}` : isoDay,
    month: finalDt.getUTCMonth() + 1,
    year: finalDt.getUTCFullYear(),
  };
}

export function calculateCardBillingDueDate(
  txDateIso: string,
  dueDateDay: number,
  daysUntilDueDate: number,
): { date: string; month: number; year: number } {
  const dateOnly = txDateIso.split("T")[0] || new Date().toISOString().slice(0, 10);
  const [y, m, d] = dateOnly.split("-").map(Number);
  const txYear = Number.isFinite(y) ? y : new Date().getUTCFullYear();
  const txMonth = Number.isFinite(m) ? m : new Date().getUTCMonth() + 1;
  const txDay = Number.isFinite(d) ? d : 1;
  const txDateMs = Date.UTC(txYear, txMonth - 1, txDay);

  let dueDate = clampedUtcDate(txYear, txMonth, dueDateDay);
  if (txDateMs >= dueDate.getTime()) {
    const shifted = new Date(Date.UTC(dueDate.getUTCFullYear(), dueDate.getUTCMonth() + 1, 1));
    dueDate = clampedUtcDate(shifted.getUTCFullYear(), shifted.getUTCMonth() + 1, dueDateDay);
  }

  const closingDateMs = dueDate.getTime() - daysUntilDueDate * 86_400_000;
  let finalDueDate = dueDate;
  if (closingDateMs <= txDateMs) {
    const shifted = new Date(Date.UTC(dueDate.getUTCFullYear(), dueDate.getUTCMonth() + 1, 1));
    finalDueDate = clampedUtcDate(shifted.getUTCFullYear(), shifted.getUTCMonth() + 1, dueDateDay);
  }

  return {
    date: finalDueDate.toISOString().slice(0, 10),
    month: finalDueDate.getUTCMonth() + 1,
    year: finalDueDate.getUTCFullYear(),
  };
}

function formatMonthYearBadge(month: number, year: number, intlLocale: string): string {
  const dt = new Date(Date.UTC(year, month - 1, 15));
  return new Intl.DateTimeFormat(intlLocale, {
    month: "short",
    year: "numeric",
    timeZone: "UTC",
  })
    .format(dt)
    .toUpperCase();
}

export function buildInstallmentDrafts({
  persistedInstallments,
  priceCents,
  installmentsCount,
  date,
  isNonCredit,
  dueDateDay,
  daysUntilDueDate,
}: {
  persistedInstallments?: Array<
    Pick<CardInstallmentDto | CashInstallmentDto, "id" | "number" | "date" | "month" | "year" | "price" | "paid">
  >;
  priceCents: number;
  installmentsCount: number;
  date: string;
  isNonCredit: boolean;
  dueDateDay?: number | null;
  daysUntilDueDate?: number | null;
}): InstallmentDraftItem[] {
  const count = isNonCredit ? 1 : Math.max(1, Math.min(120, Math.floor(installmentsCount) || 1));

  if (persistedInstallments && persistedInstallments.length > 0) {
    const base: InstallmentDraftItem[] = [...persistedInstallments]
      .sort((a, b) => a.number - b.number)
      .map((inst) => ({
        key: String(inst.id),
        number: inst.number,
        date: inst.date,
        month: inst.month,
        year: inst.year,
        priceCents: inst.price,
        paid: inst.paid,
        locked: inst.paid,
      }));

    const persistedSum = base.reduce((sum, item) => sum + item.priceCents, 0);
    if (count === base.length && priceCents === persistedSum) return base;

    const next = [...base];
    if (count < next.length) {
      while (next.length > count) {
        let removeIdx = -1;
        for (let i = next.length - 1; i >= 0; i--) {
          if (!next[i].locked) {
            removeIdx = i;
            break;
          }
        }
        if (removeIdx === -1) break;
        next.splice(removeIdx, 1);
      }
    } else {
      for (let num = next.length + 1; num <= count; num++) {
        const prev = next.at(-1);
        const shiftedDate = prev
          ? addMonthsToIso(prev.date, 1)
          : addMonthsToIso(date, num - 1);
        const shiftedPeriod = prev
          ? addMonthsToYearMonth(prev.year, prev.month, 1)
          : { month: shiftedDate.month, year: shiftedDate.year };
        next.push({
          key: `draft-${num}`,
          number: num,
          date: shiftedDate.date,
          month: shiftedPeriod.month,
          year: shiftedPeriod.year,
          priceCents: 0,
          paid: false,
          locked: false,
        });
      }
    }

    const lockedSum = next.reduce((sum, item) => sum + (item.locked ? item.priceCents : 0), 0);
    const unlockedIndices = next
      .map((item, idx) => (!item.locked ? idx : -1))
      .filter((idx) => idx !== -1);
    if (unlockedIndices.length > 0) {
      const remaining = priceCents - lockedSum;
      const sign = remaining < 0 ? -1 : 1;
      const absRem = Math.abs(remaining);
      const baseShare = Math.floor(absRem / unlockedIndices.length);
      const remainder = absRem - baseShare * unlockedIndices.length;
      unlockedIndices.forEach((idx, pos) => {
        const share = pos === unlockedIndices.length - 1 ? baseShare + remainder : baseShare;
        next[idx] = { ...next[idx], priceCents: sign * share };
      });
    }

    return next;
  }

  const sign = priceCents < 0 ? -1 : 1;
  const absTotal = Math.abs(priceCents);
  const baseShare = Math.floor(absTotal / count);
  const remainder = absTotal - baseShare * count;

  const useBillingRef =
    !isNonCredit &&
    typeof dueDateDay === "number" &&
    dueDateDay >= 1 &&
    dueDateDay <= 31 &&
    typeof daysUntilDueDate === "number" &&
    daysUntilDueDate >= 0;

  const firstDue = useBillingRef
    ? calculateCardBillingDueDate(date, dueDateDay, daysUntilDueDate)
    : null;

  return Array.from({ length: count }, (_, idx) => {
    const num = idx + 1;
    const share = idx === count - 1 ? baseShare + remainder : baseShare;
    const shiftedDate = addMonthsToIso(date, idx);
    const period = firstDue
      ? addMonthsToYearMonth(firstDue.year, firstDue.month, idx)
      : { month: shiftedDate.month, year: shiftedDate.year };
    return {
      key: `draft-${num}`,
      number: num,
      date: shiftedDate.date,
      month: period.month,
      year: period.year,
      priceCents: sign * share,
      paid: false,
      locked: false,
    };
  });
}

export function TransactionInstallmentsSection({
  items,
  onTogglePaid,
  onChangeItemPrice,
  onChangeItemDate,
  onChangeItemMonthYear,
}: {
  items: InstallmentDraftItem[];
  onTogglePaid?: (item: InstallmentDraftItem) => void;
  onChangeItemPrice?: (key: string, nextCents: number) => void;
  onChangeItemDate?: (key: string, nextDateTime: string) => void;
  onChangeItemMonthYear?: (key: string, nextMonth: number, nextYear: number) => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const [expanded, setExpanded] = useState(false);
  const [lockedKeys, setLockedKeys] = useState<Record<string, boolean>>({});
  const [monthOffsets, setMonthOffsets] = useState<Record<string, number>>({});
  const viewportRef = useRef<HTMLDivElement | null>(null);

  const resolvedItems = useMemo(
    () =>
      items.map((item) => {
        if (onChangeItemMonthYear) {
          return {
            ...item,
            locked: lockedKeys[item.key] ?? item.locked,
          };
        }
        const offset = monthOffsets[item.key] ?? 0;
        const shiftedPeriod = offset !== 0 ? addMonthsToYearMonth(item.year, item.month, offset) : null;
        return {
          ...item,
          month: shiftedPeriod ? shiftedPeriod.month : item.month,
          year: shiftedPeriod ? shiftedPeriod.year : item.year,
          locked: lockedKeys[item.key] ?? item.locked,
        };
      }),
    [items, lockedKeys, monthOffsets, onChangeItemMonthYear],
  );

  if (resolvedItems.length === 0) return null;

  const scrollBy = (dx: number) => {
    viewportRef.current?.scrollBy({ left: dx, behavior: "smooth" });
  };

  return (
    <div className="border-t border-border/70 py-3">
      <div className="mb-2 flex items-center justify-between">
        <span
          id="installments-section-heading"
          className="text-xs font-semibold uppercase tracking-wide text-muted-foreground"
        >
          {isPt ? `Parcelas (${resolvedItems.length})` : `Installments (${resolvedItems.length})`}
        </span>
        <button
          type="button"
          onClick={() => setExpanded((prev) => !prev)}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-background px-2 py-1 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
        >
          {expanded ? <ChevronUp className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
          <span>{expanded ? (isPt ? "Recolher" : "Collapse") : (isPt ? "Expandir" : "Expand")}</span>
        </button>
      </div>

      <div className={expanded ? "" : "grid grid-cols-[1.75rem_minmax(0,1fr)_1.75rem] items-stretch gap-2"}>
        {!expanded && (
          <button
            type="button"
            aria-label={isPt ? "Parcelas anteriores" : "Previous installments"}
            onClick={() => scrollBy(-260)}
            className="flex cursor-pointer items-center justify-center rounded-lg border border-border bg-background text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <ChevronLeft className="h-4 w-4" />
          </button>
        )}

        <div
          ref={viewportRef}
          className={
            expanded
              ? "grid gap-2.5 sm:grid-cols-2 md:grid-cols-3 lg:grid-cols-4"
              : "flex gap-2.5 overflow-x-auto pb-1 [scrollbar-width:thin]"
          }
        >
          {resolvedItems.map((inst) => (
            <div
              key={inst.key}
              data-installment-number={inst.number}
              className={cn(
                "shrink-0 space-y-1 rounded-md border bg-card p-1 shadow-xs transition-shadow hover:shadow-sm",
                !expanded && "w-56",
                inst.locked
                  ? "border-emerald-400/70 dark:border-emerald-500/50"
                  : "border-red-300/80 dark:border-red-500/40",
              )}
            >
              <div className="flex items-center justify-between rounded-sm border border-border bg-muted/50 px-1.5 py-1 text-xs">
                <button
                  type="button"
                  disabled={inst.locked}
                  aria-label={`Previous month for installment ${inst.number}`}
                  onClick={() => {
                    if (onChangeItemMonthYear) {
                      const prev = addMonthsToYearMonth(inst.year, inst.month, -1);
                      onChangeItemMonthYear(inst.key, prev.month, prev.year);
                    } else {
                      setMonthOffsets((prev) => ({
                        ...prev,
                        [inst.key]: (prev[inst.key] ?? 0) - 1,
                      }));
                    }
                  }}
                  className="cursor-pointer rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <ChevronLeft className="h-3.5 w-3.5" />
                </button>
                <div className="flex items-center gap-1.5">
                  <span className="font-mono text-muted-foreground">{inst.number}</span>
                  <button
                    type="button"
                    aria-label={inst.paid ? "Paid" : "Unpaid"}
                    title={inst.paid ? (isPt ? "Pago" : "Paid") : (isPt ? "Pendente" : "Unpaid")}
                    onClick={() => onTogglePaid?.(inst)}
                    className={cn(
                      "size-2.5 rounded-full border border-white/80 shadow-xs transition-transform",
                      onTogglePaid ? "cursor-pointer hover:scale-125" : "cursor-default",
                      inst.paid ? "bg-emerald-500" : "bg-amber-500",
                    )}
                  />
                  <span className="font-mono font-semibold uppercase tracking-wide text-foreground">
                    {formatMonthYearBadge(inst.month, inst.year, intlLocale)}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={inst.locked}
                  aria-label={`Next month for installment ${inst.number}`}
                  onClick={() => {
                    if (onChangeItemMonthYear) {
                      const next = addMonthsToYearMonth(inst.year, inst.month, 1);
                      onChangeItemMonthYear(inst.key, next.month, next.year);
                    } else {
                      setMonthOffsets((prev) => ({
                        ...prev,
                        [inst.key]: (prev[inst.key] ?? 0) + 1,
                      }));
                    }
                  }}
                  className="cursor-pointer rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <ChevronRight className="h-3.5 w-3.5" />
                </button>
              </div>

              <div className="space-y-1">
                {onChangeItemDate ? (
                  <div className="flex items-center gap-1">
                    {(() => {
                      const { datePart, timePart } = splitDateAndTime(inst.date);
                      return (
                        <>
                          <input
                            id={`tx-inst-${inst.number}-date`}
                            type="date"
                            aria-label={`Installment ${inst.number} date`}
                            disabled={inst.locked}
                            value={datePart}
                            onChange={(e) => {
                              if (!e.target.value) return;
                              onChangeItemDate(inst.key, `${e.target.value}T${timePart}`);
                            }}
                            className="h-8 min-w-0 flex-1 rounded-sm border border-border/80 bg-background px-1.5 font-mono text-[11px] text-foreground focus-visible:border-sky-500/80 focus-visible:outline-none disabled:cursor-not-allowed disabled:bg-muted/40 disabled:text-muted-foreground [&::-webkit-calendar-picker-indicator]:hidden [&::-webkit-inner-spin-button]:hidden"
                          />
                          <Time24hInput
                            ariaLabel={`Installment ${inst.number} time`}
                            disabled={inst.locked}
                            value={timePart}
                            onChange={(nextTime) => {
                              onChangeItemDate(inst.key, `${datePart}T${nextTime}`);
                            }}
                            className="h-8 w-[4.2rem] shrink-0 rounded-sm border border-border/80 bg-background px-1.5 text-center font-mono text-[11px] text-foreground focus-visible:border-sky-500/80 focus-visible:outline-none disabled:cursor-not-allowed disabled:bg-muted/40 disabled:text-muted-foreground"
                          />
                        </>
                      );
                    })()}
                  </div>
                ) : (
                  <div className="rounded-sm border border-border/70 bg-muted/25 px-2 py-1 font-mono text-xs text-muted-foreground">
                    {inst.date}
                  </div>
                )}
                <div className="flex items-center gap-1">
                  {onChangeItemPrice && !inst.locked ? (
                    <input
                      id={`tx-inst-${inst.number}-price`}
                      type="text"
                      inputMode="numeric"
                      aria-label={`Installment ${inst.number} price`}
                      value={(inst.priceCents / 100).toFixed(2)}
                      onChange={(e) => {
                        const raw = e.target.value;
                        const neg = raw.includes("-") || inst.priceCents < 0;
                        const digits = raw.replace(/\D/g, "");
                        const abs = digits ? Number.parseInt(digits, 10) : 0;
                        onChangeItemPrice(inst.key, neg ? -abs : abs);
                      }}
                      className="h-9 min-w-0 flex-1 rounded-sm border border-border/80 bg-background px-2 py-1 font-mono text-xs font-semibold text-foreground focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25"
                    />
                  ) : (
                    <div
                      className={cn(
                        "flex h-9 flex-1 items-center rounded-sm border border-border/80 px-2 font-mono text-xs font-semibold",
                        inst.locked ? "bg-muted/40 text-muted-foreground" : "bg-background text-foreground",
                      )}
                    >
                      {formatCents(inst.priceCents, intlLocale)}
                    </div>
                  )}
                  <button
                    id={`tx-inst-${inst.number}-lock`}
                    type="button"
                    aria-label={inst.locked ? "Unlock installment" : "Lock installment"}
                    onClick={() =>
                      setLockedKeys((prev) => ({
                        ...prev,
                        [inst.key]: !inst.locked,
                      }))
                    }
                    className={cn(
                      "flex h-9 w-9 shrink-0 cursor-pointer items-center justify-center rounded-sm border transition-colors",
                      inst.locked
                        ? "border-emerald-500/50 bg-emerald-500/10 text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-300"
                        : "border-red-500/50 bg-red-500/10 text-red-700 hover:bg-red-500/20 dark:text-red-300",
                    )}
                  >
                    {inst.locked ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>

        {!expanded && (
          <button
            type="button"
            aria-label={isPt ? "Próximas parcelas" : "Next installments"}
            onClick={() => scrollBy(260)}
            className="flex cursor-pointer items-center justify-center rounded-lg border border-border bg-background text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <ChevronRight className="h-4 w-4" />
          </button>
        )}
      </div>
    </div>
  );
}
