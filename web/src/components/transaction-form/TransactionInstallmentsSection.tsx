import { ChevronDown, ChevronLeft, ChevronRight, ChevronUp, Lock, Unlock } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { useAuth } from "@/lib/auth-context";
import { formatCents } from "@/lib/money";
import { cn } from "@/lib/utils";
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

function addMonthsToIso(
  isoDate: string,
  offsetMonths: number,
  fixedDay?: number | null,
): { date: string; month: number; year: number } {
  const dateOnly = isoDate.split("T")[0] || new Date().toISOString().slice(0, 10);
  const [y, m, d] = dateOnly.split("-").map(Number);
  const baseYear = Number.isFinite(y) ? y : new Date().getUTCFullYear();
  const baseMonth = Number.isFinite(m) ? m : new Date().getUTCMonth() + 1;
  const baseDay = fixedDay && fixedDay >= 1 ? fixedDay : Number.isFinite(d) ? d : 1;

  const dt = new Date(Date.UTC(baseYear, baseMonth - 1 + offsetMonths, 1));
  const finalDt = clampedUtcDate(dt.getUTCFullYear(), dt.getUTCMonth() + 1, baseDay);
  return {
    date: finalDt.toISOString().slice(0, 10),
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

export function buildInstallmentDrafts({
  persistedInstallments,
  priceCents,
  installmentsCount,
  date,
  isNonCredit,
  dueDateDay,
  daysUntilDueDate,
}: {
  persistedInstallments?: CardInstallmentDto[];
  priceCents: number;
  installmentsCount: number;
  date: string;
  isNonCredit: boolean;
  dueDateDay?: number | null;
  daysUntilDueDate?: number | null;
}): InstallmentDraftItem[] {
  if (persistedInstallments && persistedInstallments.length > 0) {
    return [...persistedInstallments]
      .sort((a, b) => a.number - b.number)
      .map((inst) => ({
        key: String(inst.id),
        number: inst.number,
        date: inst.date.split("T")[0] ?? inst.date,
        month: inst.month,
        year: inst.year,
        priceCents: inst.price,
        paid: inst.paid,
        locked: inst.paid,
      }));
  }

  const count = isNonCredit ? 1 : Math.max(1, Math.min(120, Math.floor(installmentsCount) || 1));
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
    const shifted = firstDue
      ? addMonthsToIso(firstDue.date, idx, dueDateDay)
      : addMonthsToIso(date, idx);
    return {
      key: `draft-${num}`,
      number: num,
      date: shifted.date,
      month: shifted.month,
      year: shifted.year,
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
}: {
  items: InstallmentDraftItem[];
  onTogglePaid?: (item: InstallmentDraftItem) => void;
  onChangeItemPrice?: (key: string, nextCents: number) => void;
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
        const offset = monthOffsets[item.key] ?? 0;
        const shifted = offset !== 0 ? addMonthsToIso(`${item.year}-${String(item.month).padStart(2, "0")}-01`, offset) : null;
        return {
          ...item,
          month: shifted ? shifted.month : item.month,
          year: shifted ? shifted.year : item.year,
          locked: lockedKeys[item.key] ?? item.locked,
        };
      }),
    [items, lockedKeys, monthOffsets],
  );

  if (resolvedItems.length === 0) return null;

  const scrollBy = (dx: number) => {
    viewportRef.current?.scrollBy({ left: dx, behavior: "smooth" });
  };

  return (
    <div className="border-t border-border/70 py-3">
      <div className="mb-2 flex items-center justify-between">
        <span className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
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
              className={cn(
                "shrink-0 space-y-2 rounded-xl border bg-card p-2.5 shadow-xs transition-colors",
                !expanded && "w-52",
                inst.locked
                  ? "border-emerald-400/70 dark:border-emerald-500/50"
                  : "border-rose-300/80 dark:border-slate-700",
              )}
            >
              <div className="flex items-center justify-between gap-1 text-xs">
                <button
                  type="button"
                  disabled={inst.locked}
                  aria-label={`Previous month for installment ${inst.number}`}
                  onClick={() =>
                    setMonthOffsets((prev) => ({
                      ...prev,
                      [inst.key]: (prev[inst.key] ?? 0) - 1,
                    }))
                  }
                  className="cursor-pointer rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                >
                  ←
                </button>
                <div className="flex items-center gap-1.5">
                  <span className="font-mono text-muted-foreground/70">{inst.number}</span>
                  <button
                    type="button"
                    aria-label={inst.paid ? "Paid" : "Unpaid"}
                    title={inst.paid ? (isPt ? "Pago" : "Paid") : (isPt ? "Pendente" : "Unpaid")}
                    onClick={() => onTogglePaid?.(inst)}
                    className={cn(
                      "size-2.5 rounded-full transition-transform",
                      onTogglePaid ? "cursor-pointer hover:scale-125" : "cursor-default",
                      inst.paid ? "bg-emerald-500" : "bg-rose-500",
                    )}
                  />
                  <span className="font-mono text-[11px] font-semibold uppercase tracking-wide text-foreground/85">
                    {String(inst.month).padStart(2, "0")}/{inst.year}
                  </span>
                </div>
                <button
                  type="button"
                  disabled={inst.locked}
                  aria-label={`Next month for installment ${inst.number}`}
                  onClick={() =>
                    setMonthOffsets((prev) => ({
                      ...prev,
                      [inst.key]: (prev[inst.key] ?? 0) + 1,
                    }))
                  }
                  className="cursor-pointer rounded p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                >
                  →
                </button>
              </div>

              <div className="space-y-1.5">
                <div className="rounded-md border border-border/70 bg-muted/25 px-2.5 py-1.5 font-mono text-xs text-muted-foreground">
                  {inst.date}
                </div>
                <div className="flex items-center gap-1.5">
                  {onChangeItemPrice && !inst.locked ? (
                    <input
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
                      className="h-8 min-w-0 flex-1 rounded-md border border-border/70 bg-background px-2.5 py-1 font-mono text-xs font-semibold text-foreground focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25"
                    />
                  ) : (
                    <div
                      className={cn(
                        "flex-1 rounded-md border border-border/70 px-2.5 py-1.5 font-mono text-xs font-semibold",
                        inst.locked ? "bg-muted/40 text-muted-foreground" : "bg-background text-foreground",
                      )}
                    >
                      {formatCents(inst.priceCents, intlLocale)}
                    </div>
                  )}
                  <button
                    type="button"
                    aria-label={inst.locked ? "Unlock installment" : "Lock installment"}
                    onClick={() =>
                      setLockedKeys((prev) => ({
                        ...prev,
                        [inst.key]: !inst.locked,
                      }))
                    }
                    className={cn(
                      "flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-md border transition-colors",
                      inst.locked
                        ? "border-emerald-500/50 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                        : "border-border bg-background text-muted-foreground hover:bg-accent hover:text-foreground",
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
