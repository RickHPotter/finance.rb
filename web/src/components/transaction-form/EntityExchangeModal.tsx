import {
  ArrowDownLeft,
  Calculator,
  ChevronLeft,
  ChevronRight,
  Lock,
  RotateCcw,
  Sparkles,
  Unlock,
  User,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { CurrencyInput } from "@/components/CurrencyInput";
import { Time24hInput } from "@/components/DatetimePickerInput";
import { EntityAvatar } from "@/components/EntityAvatar";
import { ModalDialog } from "@/components/ModalDialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { formatCents, todayIsoDate } from "@/lib/money";
import { cn } from "@/lib/utils";
import type { EntityDto } from "@/types/generated/EntityDto";
import type { ExchangeBoundType } from "@/types/generated/ExchangeBoundType";
import type { ExchangeType } from "@/types/generated/ExchangeType";

export interface DraftExchangeRow {
  bound_type: ExchangeBoundType;
  exchange_type: ExchangeType;
  price: number;
  date: string;
  month: number;
  year: number;
  paid?: boolean;
  locked?: boolean;
}

export interface DraftEntityExchange {
  entity_id: number;
  price: number;
  price_to_be_returned: number;
  loan_return_percentage?: number;
  default_bound_type?: ExchangeBoundType;
  default_exchange_type?: ExchangeType;
  friend_notification_intent?: "loan" | "reimbursement";
  exchanges: DraftExchangeRow[];
}

export interface EntityExchangeGroup {
  key: string;
  title?: string;
  targetTotalCents: number;
  initial: DraftEntityExchange;
}

interface GroupFormState {
  key: string;
  title?: string;
  targetTotalCents: number;
  entity_id: number;
  price: number;
  price_to_be_returned: number;
  loanPercentageText: string;
  initialPercentageText: string;
  boundType: ExchangeBoundType;
  friendNotificationIntent: "loan" | "reimbursement";
  exchanges: DraftExchangeRow[];
}

function parseIsoDateParts(raw: string): { year: number; month: number; day: number } {
  const clean = (raw || todayIsoDate()).split("T")[0] || todayIsoDate();
  const [yStr, mStr, dStr] = clean.split("-");
  const now = new Date();
  const year = Number.parseInt(yStr ?? "", 10) || now.getFullYear();
  const month = Number.parseInt(mStr ?? "", 10) || now.getMonth() + 1;
  const day = Number.parseInt(dStr ?? "", 10) || now.getDate();
  return { year, month, day };
}

function toIsoDate(year: number, month: number, day: number): string {
  const maxDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const clampedDay = Math.min(Math.max(1, day), maxDay);
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(clampedDay).padStart(2, "0")}`;
}

function shiftMonthYear(year: number, month: number, deltaMonths: number): { year: number; month: number } {
  const zeroBased = year * 12 + (month - 1) + deltaMonths;
  const nextYear = Math.floor(zeroBased / 12);
  const nextMonth = (((zeroBased % 12) + 12) % 12) + 1;
  return { year: nextYear, month: nextMonth };
}

function shiftIsoDateMonths(
  raw: string,
  deltaMonths: number,
  fixedDay?: number | null,
): { date: string; month: number; year: number } {
  const { year, month, day } = parseIsoDateParts(raw);
  const shifted = shiftMonthYear(year, month, deltaMonths);
  const targetDay = fixedDay && fixedDay >= 1 ? fixedDay : day;
  return {
    year: shifted.year,
    month: shifted.month,
    date: toIsoDate(shifted.year, shifted.month, targetDay),
  };
}

function addDaysIso(raw: string, days: number): string {
  const { year, month, day } = parseIsoDateParts(raw);
  const dt = new Date(Date.UTC(year, month - 1, day + days));
  return `${dt.getUTCFullYear()}-${String(dt.getUTCMonth() + 1).padStart(2, "0")}-${String(dt.getUTCDate()).padStart(2, "0")}`;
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

function trimTrailingZeroes(value: string): string {
  return value.replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
}

function computePercentageText(targetTotalCents: number, returnCents: number): string {
  const denom = Math.abs(targetTotalCents);
  if (!denom) return "100";
  const pct = (Math.abs(returnCents) / denom) * 100;
  return trimTrailingZeroes(pct.toFixed(4));
}

function redistributeExchanges(
  totalReturnCents: number,
  rows: DraftExchangeRow[],
): DraftExchangeRow[] {
  const lockedSum = rows.reduce((sum, r) => sum + (r.locked ? r.price : 0), 0);
  const unlockedIndices: number[] = [];
  rows.forEach((r, idx) => {
    if (!r.locked) unlockedIndices.push(idx);
  });
  if (unlockedIndices.length === 0) return rows;

  const remaining = totalReturnCents - lockedSum;
  const count = unlockedIndices.length;
  const base = remaining >= 0 ? Math.floor(remaining / count) : Math.ceil(remaining / count);
  const remainder = remaining - base * count;

  return rows.map((row, idx) => {
    if (row.locked) return row;
    const isFirstUnlocked = idx === unlockedIndices[0];
    return {
      ...row,
      price: isFirstUnlocked ? base + remainder : base,
    };
  });
}

function syncExchangeCount(
  existing: DraftExchangeRow[],
  targetCount: number,
  totalReturnCents: number,
  boundType: ExchangeBoundType,
  defaultDate: string,
  firstBillingDate?: string,
  cardDueDateDay?: number | null,
): DraftExchangeRow[] {
  const clamped = Math.min(Math.max(0, Math.trunc(targetCount)), 72);
  const next = [...existing];

  if (clamped < next.length) {
    // Remove unlocked rows from the end; keep locked/paid rows intact
    while (next.length > clamped) {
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
  } else if (clamped > next.length) {
    const toAdd = clamped - next.length;
    const fixedDay = boundType === "card_bound" ? cardDueDateDay : undefined;
    for (let i = 0; i < toAdd; i++) {
      const prev = next.at(-1);
      if (prev) {
        const shifted = shiftIsoDateMonths(prev.date, 1, fixedDay);
        next.push({
          bound_type: boundType,
          exchange_type: prev.exchange_type,
          price: 0,
          date: shifted.date,
          month: shifted.month,
          year: shifted.year,
          paid: false,
          locked: false,
        });
      } else {
        const baseDate =
          boundType === "card_bound"
            ? (firstBillingDate || defaultDate || todayIsoDate()).split("T")[0] ||
              todayIsoDate()
            : addDaysIso(defaultDate, 1);
        const parts = parseIsoDateParts(baseDate);
        next.push({
          bound_type: boundType,
          exchange_type: "monetary",
          price: 0,
          date: baseDate,
          month: parts.month,
          year: parts.year,
          paid: false,
          locked: false,
        });
      }
    }
  }

  return redistributeExchanges(totalReturnCents, next);
}

export function syncDraftExchangesForDuplicate({
  prev,
  selectedEntityIds,
  parentPriceCents,
  installmentsCount,
  defaultDate,
  firstBillingDate,
  cardDueDateDay,
  isCardTransaction,
  isNonCreditCard,
}: {
  prev: Record<number, DraftEntityExchange>;
  selectedEntityIds: number[];
  parentPriceCents: number;
  installmentsCount: number;
  defaultDate: string;
  firstBillingDate?: string;
  cardDueDateDay?: number | null;
  isCardTransaction: boolean;
  isNonCreditCard: boolean;
}): Record<number, DraftEntityExchange> {
  const targetReturnCents = parentPriceCents === 0 ? 0 : -parentPriceCents;
  const targetCount =
    targetReturnCents === 0 ? 0 : Math.min(Math.max(1, Math.trunc(installmentsCount) || 1), 72);
  const targetPct = targetReturnCents === 0 ? 0 : 100;

  let changed = false;
  const next: Record<number, DraftEntityExchange> = { ...prev };

  for (const entId of selectedEntityIds) {
    const existing = prev[entId];
    if (!existing) continue;

    const boundType: ExchangeBoundType = isNonCreditCard
      ? "standalone"
      : (existing.exchanges[0]?.bound_type ??
        existing.default_bound_type ??
        (isCardTransaction ? "card_bound" : "standalone"));
    const exchangeType: ExchangeType =
      existing.exchanges[0]?.exchange_type ?? existing.default_exchange_type ?? "monetary";

    const rawRows: DraftExchangeRow[] = [];
    if (targetCount > 0) {
      const fixedDay = boundType === "card_bound" ? cardDueDateDay : undefined;
      for (let i = 0; i < targetCount; i++) {
        if (i === 0) {
          const baseDate =
            boundType === "card_bound"
              ? (firstBillingDate || defaultDate || todayIsoDate()).split("T")[0] ||
                todayIsoDate()
              : addDaysIso(defaultDate, 1);
          const parts = parseIsoDateParts(baseDate);
          rawRows.push({
            bound_type: boundType,
            exchange_type: exchangeType,
            price: 0,
            date: baseDate,
            month: parts.month,
            year: parts.year,
            paid: false,
            locked: false,
          });
        } else {
          const prevRow = rawRows[i - 1];
          const shifted = shiftIsoDateMonths(prevRow.date, 1, fixedDay);
          rawRows.push({
            bound_type: boundType,
            exchange_type: exchangeType,
            price: 0,
            date: shifted.date,
            month: shifted.month,
            year: shifted.year,
            paid: false,
            locked: false,
          });
        }
      }
    }

    const nextRows = redistributeExchanges(targetReturnCents, rawRows);
    const sameRows =
      existing.exchanges.length === nextRows.length &&
      existing.exchanges.every((row, idx) => {
        const target = nextRows[idx];
        return (
          row.bound_type === target.bound_type &&
          row.exchange_type === target.exchange_type &&
          row.price === target.price &&
          row.date === target.date &&
          row.month === target.month &&
          row.year === target.year &&
          Boolean(row.paid) === false &&
          Boolean(row.locked) === false
        );
      });

    if (
      existing.price === targetReturnCents &&
      existing.price_to_be_returned === targetReturnCents &&
      existing.loan_return_percentage === targetPct &&
      existing.default_bound_type === boundType &&
      existing.default_exchange_type === exchangeType &&
      sameRows
    ) {
      continue;
    }

    next[entId] = {
      ...existing,
      price: targetReturnCents,
      price_to_be_returned: targetReturnCents,
      loan_return_percentage: targetPct,
      default_bound_type: boundType,
      default_exchange_type: exchangeType,
      exchanges: nextRows,
    };
    changed = true;
  }

  return changed ? next : prev;
}

function buildInitialGroupState(
  group: EntityExchangeGroup,
  isCardTransaction: boolean,
  isNonCreditCard: boolean,
): GroupFormState {
  const defaultBound: ExchangeBoundType =
    isCardTransaction && !isNonCreditCard ? "card_bound" : "standalone";
  const inferredBound =
    group.initial.exchanges[0]?.bound_type ?? group.initial.default_bound_type ?? defaultBound;
  const pctText =
    group.initial.loan_return_percentage !== undefined &&
    Number.isFinite(group.initial.loan_return_percentage)
      ? trimTrailingZeroes(group.initial.loan_return_percentage.toFixed(4))
      : computePercentageText(group.targetTotalCents, group.initial.price_to_be_returned);

  return {
    key: group.key,
    title: group.title,
    targetTotalCents: group.targetTotalCents,
    entity_id: group.initial.entity_id,
    price: group.initial.price,
    price_to_be_returned: group.initial.price_to_be_returned,
    loanPercentageText: pctText,
    initialPercentageText: pctText,
    boundType: isNonCreditCard ? "standalone" : inferredBound,
    friendNotificationIntent:
      group.initial.friend_notification_intent === "reimbursement"
        ? "reimbursement"
        : "loan",
    exchanges: group.initial.exchanges.map((ex) => {
      const parts = parseIsoDateParts(ex.date);
      const locked = ex.locked ?? Boolean(ex.paid);
      return {
        ...ex,
        date: ex.date.includes("T") ? ex.date.slice(0, 16) : ex.date,
        month: ex.month || parts.month,
        year: ex.year || parts.year,
        locked,
      };
    }),
  };
}

function toResultMap(states: GroupFormState[]): Record<string, DraftEntityExchange> {
  const out: Record<string, DraftEntityExchange> = {};
  for (const g of states) {
    const pctNum = Number(g.loanPercentageText.replace(",", "."));
    out[g.key] = {
      entity_id: g.entity_id,
      price: g.price,
      price_to_be_returned: g.price_to_be_returned,
      loan_return_percentage: Number.isFinite(pctNum) ? pctNum : undefined,
      default_bound_type: g.boundType,
      default_exchange_type: g.exchanges[0]?.exchange_type ?? "monetary",
      friend_notification_intent: g.friendNotificationIntent,
      exchanges: g.exchanges,
    };
  }
  return out;
}

export function EntityExchangeModal({
  open,
  mode,
  entity,
  groups,
  focusedGroupKey,
  parentInstallmentsCount = 1,
  defaultDate,
  firstBillingDate,
  cardDueDateDay,
  isCardTransaction,
  isNonCreditCard,
  showFriendNotificationIntent = false,
  onClose,
  onLiveChange,
}: {
  open: boolean;
  mode: "single" | "split";
  entity: EntityDto | undefined;
  groups: EntityExchangeGroup[];
  focusedGroupKey?: string;
  parentInstallmentsCount?: number;
  defaultDate: string;
  firstBillingDate?: string;
  cardDueDateDay?: number | null;
  isCardTransaction: boolean;
  isNonCreditCard: boolean;
  showFriendNotificationIntent?: boolean;
  onClose: () => void;
  onLiveChange: (results: Record<string, DraftEntityExchange>) => void;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";

  const [groupStates, setGroupStates] = useState<GroupFormState[]>([]);
  const [openQuickFill, setOpenQuickFill] = useState<{
    groupKey: string;
    field: "price" | "return";
  } | null>(null);
  const lastSessionKeyRef = useRef<string | null>(null);
  const shouldSyncRef = useRef(false);

  useEffect(() => {
    if (!open) {
      lastSessionKeyRef.current = null;
      shouldSyncRef.current = false;
      setOpenQuickFill(null);
      return;
    }
    const sessionKey = `${mode}:${entity?.id ?? ""}:${groups.map((g) => g.key).join(",")}`;
    if (lastSessionKeyRef.current === sessionKey) return;
    lastSessionKeyRef.current = sessionKey;
    shouldSyncRef.current = false;
    setGroupStates(
      groups.map((g) => buildInitialGroupState(g, isCardTransaction, isNonCreditCard)),
    );
  }, [open, mode, entity?.id, groups, isCardTransaction, isNonCreditCard]);

  useEffect(() => {
    if (!open || !shouldSyncRef.current) return;
    shouldSyncRef.current = false;
    onLiveChange(toResultMap(groupStates));
  }, [open, groupStates, onLiveChange]);

  const defaultInstallmentCount = Math.max(1, Math.trunc(parentInstallmentsCount) || 1);

  const updateGroup = (groupKey: string, updater: (prev: GroupFormState) => GroupFormState) => {
    shouldSyncRef.current = true;
    setGroupStates((prev) => prev.map((g) => (g.key === groupKey ? updater(g) : g)));
  };

  const applyReturnChange = (
    group: GroupFormState,
    nextReturnCents: number,
    opts?: { nextPriceCents?: number; forceCount?: number; syncPct?: boolean },
  ): GroupFormState => {
    const nextPrice =
      opts?.nextPriceCents !== undefined
        ? opts.nextPriceCents
        : Math.abs(nextReturnCents) > Math.abs(group.price)
          ? nextReturnCents
          : group.price;

    let nextExchanges: DraftExchangeRow[];
    if (nextReturnCents === 0) {
      nextExchanges = syncExchangeCount(
        group.exchanges,
        0,
        0,
        group.boundType,
        defaultDate,
        firstBillingDate,
        cardDueDateDay,
      );
    } else {
      const targetCount =
        opts?.forceCount !== undefined
          ? opts.forceCount
          : group.exchanges.length > 0
            ? group.exchanges.length
            : defaultInstallmentCount;
      nextExchanges = syncExchangeCount(
        group.exchanges,
        targetCount,
        nextReturnCents,
        group.boundType,
        defaultDate,
        firstBillingDate,
        cardDueDateDay,
      );
    }

    return {
      ...group,
      price: nextPrice,
      price_to_be_returned: nextReturnCents,
      loanPercentageText: opts?.syncPct
        ? computePercentageText(group.targetTotalCents, nextReturnCents)
        : group.loanPercentageText,
      exchanges: nextExchanges,
    };
  };

  const handleQuickFill = (
    groupKey: string,
    field: "price" | "return",
    divider: 1 | 2 | 3,
  ) => {
    updateGroup(groupKey, (g) => {
      const rawDivided = Math.trunc((g.targetTotalCents * -1) / divider);
      if (field === "price") {
        const sameSign =
          rawDivided === 0 ||
          g.price_to_be_returned === 0 ||
          rawDivided > 0 === g.price_to_be_returned > 0;
        const clampedReturn =
          sameSign && Math.abs(rawDivided) < Math.abs(g.price_to_be_returned)
            ? rawDivided
            : g.price_to_be_returned;
        return applyReturnChange(g, clampedReturn, {
          nextPriceCents: rawDivided,
          syncPct: true,
        });
      }

      const sameSign =
        g.price === 0 || rawDivided === 0 || g.price > 0 === rawDivided > 0;
      const nextPrice =
        g.price === 0 || (sameSign && Math.abs(rawDivided) > Math.abs(g.price))
          ? rawDivided
          : g.price;
      return applyReturnChange(g, rawDivided, {
        nextPriceCents: nextPrice,
        syncPct: true,
      });
    });
    setOpenQuickFill(null);
  };

  const applyPercentage = (group: GroupFormState, pctText: string): GroupFormState => {
    const normalized = pctText.replace(",", ".").trim();
    const pct = Number(normalized);
    if (!normalized || !Number.isFinite(pct) || pct < 0) {
      return { ...group, loanPercentageText: pctText };
    }
    const targetAbs = Math.abs(group.targetTotalCents);
    if (!targetAbs) {
      return { ...group, loanPercentageText: pctText };
    }
    const sign =
      group.price_to_be_returned !== 0
        ? group.price_to_be_returned < 0
          ? -1
          : 1
        : group.price !== 0
          ? group.price < 0
            ? -1
            : 1
          : group.targetTotalCents < 0
            ? 1
            : -1;
    const computed = Math.round(targetAbs * (pct / 100)) * sign;
    return {
      ...applyReturnChange(group, computed, { nextPriceCents: computed }),
      loanPercentageText: pctText,
    };
  };

  const handleAutoRepayment = (groupKey: string) => {
    updateGroup(groupKey, (g) => {
      const sign = g.targetTotalCents < 0 ? 1 : -1;
      const fullCents = Math.abs(g.targetTotalCents) * sign;
      const updated = applyReturnChange(g, fullCents, {
        nextPriceCents: fullCents,
        forceCount: defaultInstallmentCount,
      });
      return {
        ...updated,
        loanPercentageText: "100",
      };
    });
  };

  const aggregateTarget = groupStates.reduce((sum, g) => sum + g.targetTotalCents, 0);
  const aggregateReturn = groupStates.reduce((sum, g) => sum + g.price_to_be_returned, 0);

  const hasMismatch = groupStates.some((g) => {
    if (g.exchanges.length === 0) return false;
    const exSum = g.exchanges.reduce((sum, ex) => sum + ex.price, 0);
    return exSum !== g.price_to_be_returned;
  });

  const modalTitle = entity
    ? `${isPt ? "Intercâmbio / Divisão" : "Entity Exchange"} — ${entity.entity_name}`
    : isPt
      ? "Intercâmbio / Divisão"
      : "Entity Exchange";

  return (
    <ModalDialog open={open} title={modalTitle} onClose={onClose} maxWidthClass="max-w-5xl">
      <div className="max-h-[78vh] space-y-4 overflow-y-auto pr-1">
        {mode === "split" && (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-muted/35 px-3.5 py-2.5 text-sm">
            <div className="flex items-center gap-2.5">
              {entity ? (
                <EntityAvatar
                  name={entity.entity_name}
                  avatarName={entity.avatar_name}
                  avatarAttachmentId={entity.avatar_attachment_id}
                  sizeClass="size-6"
                  iconClass="h-3.5 w-3.5"
                />
              ) : (
                <User className="h-5 w-5 text-muted-foreground" />
              )}
              <span className="font-semibold text-foreground">{entity?.entity_name}</span>
              <span className="rounded-full bg-muted px-2 py-0.5 text-xs font-medium text-muted-foreground">
                {groupStates.length}{" "}
                {groupStates.length === 1
                  ? isPt
                    ? "item"
                    : "item"
                  : isPt
                    ? "itens"
                    : "items"}
              </span>
            </div>
            <div className="flex items-center gap-4 text-xs">
              <div>
                <span className="text-muted-foreground">
                  {isPt ? "Total dos itens:" : "Items total:"}{" "}
                </span>
                <span className="font-mono font-semibold text-foreground">
                  {formatCents(aggregateTarget, intlLocale)}
                </span>
              </div>
              <div>
                <span className="text-muted-foreground">
                  {isPt ? "Total a retornar:" : "Total to return:"}{" "}
                </span>
                <span className="font-mono font-semibold text-foreground">
                  {formatCents(aggregateReturn, intlLocale)}
                </span>
              </div>
            </div>
          </div>
        )}

        <div className="space-y-4">
          {groupStates.map((group) => {
            const priceExceedsTarget = Math.abs(group.price) > Math.abs(group.targetTotalCents);
            const exSum = group.exchanges.reduce((sum, ex) => sum + ex.price, 0);
            const groupDiff = group.price_to_be_returned - exSum;
            const isFocused = mode === "split" && focusedGroupKey === group.key;

            return (
              <div
                key={group.key}
                className={cn(
                  "space-y-4 rounded-xl border bg-card p-3.5",
                  isFocused ? "border-sky-500/70 ring-1 ring-sky-500/25" : "border-border",
                )}
              >
                {mode === "split" && (
                  <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border pb-2.5">
                    <div>
                      <p className="text-sm font-semibold text-foreground">
                        {group.title?.trim() || (isPt ? "Item da compra" : "Line item")}
                      </p>
                      <p className="font-mono text-xs text-muted-foreground">
                        {formatCents(group.targetTotalCents, intlLocale)}
                      </p>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => handleAutoRepayment(group.key)}
                    >
                      <Sparkles className="h-3.5 w-3.5" />
                      <span>{isPt ? "Automático 100%" : "Auto 100%"}</span>
                    </Button>
                  </div>
                )}

                <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                  {/* Entity Share Price + Quick Fill */}
                  <div className="space-y-1">
                    <Label htmlFor={`et-price-${group.key}`}>
                      {isPt ? "Parcela da entidade" : "Entity share price"}
                    </Label>
                    <div
                      className={cn(
                        "relative flex items-center gap-1.5",
                        openQuickFill?.groupKey === group.key &&
                          openQuickFill.field === "price" &&
                          "z-30",
                      )}
                    >
                      <div className="min-w-0 flex-1">
                        <CurrencyInput
                          id={`et-price-${group.key}`}
                          label={isPt ? "Parcela da entidade" : "Entity share price"}
                          hideLabel
                          compactSign
                          valueCents={group.price}
                          inputClassName={
                            priceExceedsTarget ? "border-red-500 focus-visible:ring-red-500/30" : ""
                          }
                          onChangeCents={(next) => {
                            updateGroup(group.key, (g) => {
                              const sameSign =
                                next === 0 ||
                                g.price_to_be_returned === 0 ||
                                next > 0 === g.price_to_be_returned > 0;
                              const clampedReturn =
                                sameSign && Math.abs(next) < Math.abs(g.price_to_be_returned)
                                  ? next
                                  : g.price_to_be_returned;
                              return applyReturnChange(g, clampedReturn, {
                                nextPriceCents: next,
                                syncPct: true,
                              });
                            });
                          }}
                        />
                      </div>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-10 w-10 shrink-0 px-0"
                        aria-label={isPt ? "Preencher parcela" : "Quick-fill share price"}
                        title={isPt ? "Preencher parcela" : "Quick-fill share price"}
                        onClick={() =>
                          setOpenQuickFill((curr) =>
                            curr?.groupKey === group.key && curr.field === "price"
                              ? null
                              : { groupKey: group.key, field: "price" },
                          )
                        }
                      >
                        <ArrowDownLeft className="h-4 w-4" />
                      </Button>

                      {openQuickFill?.groupKey === group.key && openQuickFill.field === "price" && (
                        <div className="absolute top-11 right-0 z-50 w-40 rounded-md border border-border bg-white p-1 shadow-xl ring-1 ring-border dark:bg-slate-900">
                          {[
                            { divider: 1 as const, label: isPt ? "Valor total (1/1)" : "Full price (1/1)" },
                            { divider: 2 as const, label: isPt ? "Metade (1/2)" : "Half price (1/2)" },
                            { divider: 3 as const, label: isPt ? "Um terço (1/3)" : "Third price (1/3)" },
                          ].map((opt) => (
                            <button
                              key={opt.divider}
                              type="button"
                              onClick={() => handleQuickFill(group.key, "price", opt.divider)}
                              className="w-full cursor-pointer rounded-md px-2.5 py-1.5 text-left text-xs font-medium text-popover-foreground hover:bg-accent"
                            >
                              {opt.label}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Price to be returned + Quick Fill */}
                  <div className="space-y-1">
                    <Label htmlFor={`et-return-${group.key}`}>
                      {isPt ? "Valor a retornar" : "Price to be returned"}
                    </Label>
                    <div
                      className={cn(
                        "relative flex items-center gap-1.5",
                        openQuickFill?.groupKey === group.key &&
                          openQuickFill.field === "return" &&
                          "z-30",
                      )}
                    >
                      <div className="min-w-0 flex-1">
                        <CurrencyInput
                          id={`et-return-${group.key}`}
                          label={isPt ? "Valor a retornar" : "Price to be returned"}
                          hideLabel
                          compactSign
                          valueCents={group.price_to_be_returned}
                          onChangeCents={(next) => {
                            updateGroup(group.key, (g) =>
                              applyReturnChange(g, next, { syncPct: true }),
                            );
                          }}
                        />
                      </div>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-10 w-10 shrink-0 px-0"
                        aria-label={isPt ? "Preencher retorno" : "Quick-fill return price"}
                        title={isPt ? "Preencher retorno" : "Quick-fill return price"}
                        onClick={() =>
                          setOpenQuickFill((curr) =>
                            curr?.groupKey === group.key && curr.field === "return"
                              ? null
                              : { groupKey: group.key, field: "return" },
                          )
                        }
                      >
                        <ArrowDownLeft className="h-4 w-4" />
                      </Button>

                      {openQuickFill?.groupKey === group.key && openQuickFill.field === "return" && (
                        <div className="absolute top-11 right-0 z-50 w-40 rounded-md border border-border bg-white p-1 shadow-xl ring-1 ring-border dark:bg-slate-900">
                          {[
                            { divider: 1 as const, label: isPt ? "Valor total (1/1)" : "Full price (1/1)" },
                            { divider: 2 as const, label: isPt ? "Metade (1/2)" : "Half price (1/2)" },
                            { divider: 3 as const, label: isPt ? "Um terço (1/3)" : "Third price (1/3)" },
                          ].map((opt) => (
                            <button
                              key={opt.divider}
                              type="button"
                              onClick={() => handleQuickFill(group.key, "return", opt.divider)}
                              className="w-full cursor-pointer rounded-md px-2.5 py-1.5 text-left text-xs font-medium text-popover-foreground hover:bg-accent"
                            >
                              {opt.label}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Exchanges Count + = */}
                  <div className="space-y-1">
                    <Label htmlFor={`et-count-${group.key}`}>
                      {isPt ? "Quantidade de retornos" : "Exchanges count"}
                    </Label>
                    <div className="flex items-center gap-1.5">
                      <Input
                        id={`et-count-${group.key}`}
                        type="number"
                        min={0}
                        max={72}
                        disabled={group.price_to_be_returned === 0}
                        value={group.exchanges.length}
                        onChange={(e) => {
                          const nextCount = Number.parseInt(e.target.value || "0", 10) || 0;
                          updateGroup(group.key, (g) => ({
                            ...g,
                            exchanges: syncExchangeCount(
                              g.exchanges,
                              nextCount,
                              g.price_to_be_returned,
                              g.boundType,
                              defaultDate,
                              firstBillingDate,
                              cardDueDateDay,
                            ),
                          }));
                        }}
                        className="font-mono"
                      />
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-10 w-10 shrink-0 px-0"
                        disabled={group.price_to_be_returned === 0}
                        aria-label={
                          isPt
                            ? "Copiar número de parcelas da transação"
                            : "Match transaction installments count"
                        }
                        title={
                          isPt
                            ? "Copiar número de parcelas da transação"
                            : "Match transaction installments count"
                        }
                        onClick={() => {
                          updateGroup(group.key, (g) => ({
                            ...g,
                            exchanges: syncExchangeCount(
                              g.exchanges,
                              defaultInstallmentCount,
                              g.price_to_be_returned,
                              g.boundType,
                              defaultDate,
                              firstBillingDate,
                              cardDueDateDay,
                            ),
                          }));
                        }}
                      >
                        <span className="font-mono text-sm font-bold">=</span>
                      </Button>
                    </div>
                  </div>

                  {/* Loan Return % + Reset + Match % + Auto */}
                  <div className="space-y-1">
                    <Label htmlFor={`et-pct-${group.key}`}>
                      {isPt ? "Percentual de retorno (%)" : "Loan return percentage (%)"}
                    </Label>
                    <div className="flex items-center gap-1.5">
                      <Input
                        id={`et-pct-${group.key}`}
                        type="number"
                        min={0}
                        step="0.0001"
                        value={group.loanPercentageText}
                        onChange={(e) => {
                          const val = e.target.value;
                          updateGroup(group.key, (g) => applyPercentage(g, val));
                        }}
                        className="font-mono"
                      />
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-10 w-10 shrink-0 px-0"
                        aria-label={isPt ? "Restaurar percentual" : "Reset percentage"}
                        title={isPt ? "Restaurar percentual" : "Reset percentage"}
                        onClick={() =>
                          updateGroup(group.key, (g) =>
                            applyPercentage(g, g.initialPercentageText || "100"),
                          )
                        }
                      >
                        <RotateCcw className="h-4 w-4" />
                      </Button>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-10 w-10 shrink-0 px-0"
                        aria-label={isPt ? "Calcular percentual" : "Calculate percentage from return"}
                        title={isPt ? "Calcular percentual" : "Calculate percentage from return"}
                        onClick={() =>
                          updateGroup(group.key, (g) => ({
                            ...g,
                            loanPercentageText: computePercentageText(
                              g.targetTotalCents,
                              g.price_to_be_returned,
                            ),
                          }))
                        }
                      >
                        <Calculator className="h-4 w-4" />
                      </Button>
                      {mode === "single" && (
                        <Button
                          type="button"
                          variant="outline"
                          className="h-10 shrink-0 px-3"
                          onClick={() => handleAutoRepayment(group.key)}
                        >
                          <Sparkles className="h-3.5 w-3.5" />
                          <span>{isPt ? "Auto" : "Auto"}</span>
                        </Button>
                      )}
                    </div>
                  </div>

                  {/* Friend Notification Type (for shared cash transactions per entity) */}
                  {showFriendNotificationIntent &&
                    entity !== undefined &&
                    entity.friendship_id !== null && (
                      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-sky-500/30 bg-sky-500/5 px-3 py-2 md:col-span-2">
                        <span className="text-xs font-medium text-foreground">
                          {isPt ? "Tipo de compartilhamento com amigo" : "Friend notification type"}
                        </span>
                        <div className="inline-flex rounded-md border border-border bg-background p-0.5">
                          <button
                            type="button"
                            onClick={() =>
                              updateGroup(group.key, (g) => ({
                                ...g,
                                friendNotificationIntent: "loan",
                              }))
                            }
                            className={`cursor-pointer rounded-sm px-3 py-1 text-xs font-semibold transition-colors ${
                              group.friendNotificationIntent === "loan"
                                ? "bg-sky-600 text-white"
                                : "text-muted-foreground hover:text-foreground"
                            }`}
                          >
                            {isPt ? "Empréstimo" : "Loan"}
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              updateGroup(group.key, (g) => ({
                                ...g,
                                friendNotificationIntent: "reimbursement",
                              }))
                            }
                            className={`cursor-pointer rounded-sm px-3 py-1 text-xs font-semibold transition-colors ${
                              group.friendNotificationIntent === "reimbursement"
                                ? "bg-sky-600 text-white"
                                : "text-muted-foreground hover:text-foreground"
                            }`}
                          >
                            {isPt ? "Reembolso" : "Reimbursement"}
                          </button>
                        </div>
                      </div>
                    )}

                  {/* Bound Type (only for credit card transactions) */}
                  {isCardTransaction && !isNonCreditCard && (
                    <div className="space-y-1 md:col-span-2">
                      <Label>{isPt ? "Vínculo do retorno" : "Exchange bound type"}</Label>
                      <div className="flex flex-wrap gap-2">
                        {(
                          [
                            {
                              value: "standalone" as const,
                              label: isPt ? "Avulso (standalone)" : "Standalone",
                            },
                            {
                              value: "card_bound" as const,
                              label: isPt ? "Vinculado ao cartão (card_bound)" : "Card-bound",
                            },
                          ] as const
                        ).map((opt) => {
                          const selected = group.boundType === opt.value;
                          return (
                            <label
                              key={opt.value}
                              className={cn(
                                "inline-flex cursor-pointer items-center gap-2 rounded-sm border px-3 py-2 text-xs font-medium transition-colors",
                                selected
                                  ? "border-sky-500 bg-sky-500/10 text-sky-700 dark:text-sky-300"
                                  : "border-border bg-background text-muted-foreground hover:bg-muted/40",
                              )}
                            >
                              <input
                                type="radio"
                                name={`bound-type-${group.key}`}
                                value={opt.value}
                                checked={selected}
                                onChange={() => {
                                  updateGroup(group.key, (g) => {
                                    const baseDate =
                                      opt.value === "card_bound"
                                        ? (firstBillingDate || defaultDate || todayIsoDate()).split(
                                            "T",
                                          )[0] || todayIsoDate()
                                        : addDaysIso(defaultDate, 1);
                                    const fixedDay =
                                      opt.value === "card_bound" ? cardDueDateDay : undefined;
                                    let unlockedStep = 0;
                                    return {
                                      ...g,
                                      boundType: opt.value,
                                      exchanges: g.exchanges.map((ex) => {
                                        if (ex.locked) return ex;
                                        const shifted =
                                          unlockedStep === 0
                                            ? (() => {
                                                const p = parseIsoDateParts(baseDate);
                                                return {
                                                  date: baseDate,
                                                  month: p.month,
                                                  year: p.year,
                                                };
                                              })()
                                            : shiftIsoDateMonths(baseDate, unlockedStep, fixedDay);
                                        unlockedStep += 1;
                                        return {
                                          ...ex,
                                          bound_type: opt.value,
                                          date: shifted.date,
                                          month: shifted.month,
                                          year: shifted.year,
                                        };
                                      }),
                                    };
                                  });
                                }}
                                className="accent-sky-600"
                              />
                              <span>{opt.label}</span>
                            </label>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </div>

                {/* Exchange Cards Grid */}
                {group.exchanges.length === 0 ? (
                  <p className="rounded-lg border border-border/70 bg-muted/20 px-3 py-2.5 text-xs text-muted-foreground">
                    {isPt
                      ? "Nenhum retorno agendado. Defina o valor a retornar ou clique em Auto."
                      : "No exchanges scheduled. Set a return amount or click Auto."}
                  </p>
                ) : (
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    {group.exchanges.map((ex, idx) => {
                      const isLocked = Boolean(ex.locked);
                      const isPaid = Boolean(ex.paid);
                      const dateDisabled = isLocked || ex.bound_type === "card_bound";

                      return (
                        <div
                          key={`${group.key}-ex-${idx}`}
                          className={cn(
                            "space-y-1 rounded-md border bg-card p-1 shadow-xs transition-shadow hover:shadow-sm",
                            isLocked
                              ? "border-emerald-400/70 dark:border-emerald-500/50"
                              : "border-red-300/80 dark:border-red-500/40",
                          )}
                        >
                          <div className="flex items-center justify-between rounded-sm border border-border bg-muted/50 px-1.5 py-1 text-xs">
                            <button
                              type="button"
                              disabled={isLocked}
                              aria-label={isPt ? "Mês anterior" : "Previous month"}
                              onClick={() => {
                                updateGroup(group.key, (g) => ({
                                  ...g,
                                  exchanges: g.exchanges.map((item, i) => {
                                    if (i !== idx || item.locked) return item;
                                    const shifted = shiftIsoDateMonths(
                                      item.date,
                                      -1,
                                      item.bound_type === "card_bound" ? cardDueDateDay : undefined,
                                    );
                                    return {
                                      ...item,
                                      date: shifted.date,
                                      month: shifted.month,
                                      year: shifted.year,
                                    };
                                  }),
                                }));
                              }}
                              className="cursor-pointer rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                            >
                              <ChevronLeft className="h-4 w-4" />
                            </button>

                            <div className="flex items-center gap-2 text-xs">
                              <span className="font-mono text-muted-foreground">{idx + 1}</span>
                              <span
                                className={cn(
                                  "size-2.5 rounded-full border border-white/80 shadow-xs",
                                  isPaid ? "bg-emerald-500" : "bg-amber-500",
                                )}
                                title={
                                  isPaid
                                    ? isPt
                                      ? "Pago"
                                      : "Paid"
                                    : isPt
                                      ? "Pendente"
                                      : "Pending"
                                }
                              />
                              <span className="font-mono font-semibold uppercase tracking-wide text-foreground">
                                {formatMonthYearBadge(ex.month, ex.year, intlLocale)}
                              </span>
                            </div>

                            <button
                              type="button"
                              disabled={isLocked}
                              aria-label={isPt ? "Próximo mês" : "Next month"}
                              onClick={() => {
                                updateGroup(group.key, (g) => ({
                                  ...g,
                                  exchanges: g.exchanges.map((item, i) => {
                                    if (i !== idx || item.locked) return item;
                                    const shifted = shiftIsoDateMonths(
                                      item.date,
                                      1,
                                      item.bound_type === "card_bound" ? cardDueDateDay : undefined,
                                    );
                                    return {
                                      ...item,
                                      date: shifted.date,
                                      month: shifted.month,
                                      year: shifted.year,
                                    };
                                  }),
                                }));
                              }}
                              className="cursor-pointer rounded p-1 text-muted-foreground hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
                            >
                              <ChevronRight className="h-4 w-4" />
                            </button>
                          </div>

                          <div className="flex items-center gap-1">
                            {(() => {
                              const [datePart, rawTimePart] = ex.date.split("T");
                              const timePart = (rawTimePart ?? "09:00").slice(0, 5);
                              return (
                                <>
                                  <Input
                                    type="date"
                                    aria-label={isPt ? `Data do retorno ${idx + 1}` : `Exchange ${idx + 1} date`}
                                    disabled={dateDisabled}
                                    value={datePart || ""}
                                    onChange={(e) => {
                                      const nextDate = e.target.value;
                                      if (!nextDate) return;
                                      const parts = parseIsoDateParts(nextDate);
                                      updateGroup(group.key, (g) => ({
                                        ...g,
                                        exchanges: g.exchanges.map((item, i) =>
                                          i === idx
                                            ? {
                                                ...item,
                                                date: rawTimePart ? `${nextDate}T${timePart}` : nextDate,
                                                month: parts.month,
                                                year: parts.year,
                                              }
                                            : item,
                                        ),
                                      }));
                                    }}
                                    className="h-9 min-w-0 flex-1 rounded-sm font-mono text-xs [&::-webkit-calendar-picker-indicator]:hidden [&::-webkit-inner-spin-button]:hidden"
                                  />
                                  <Time24hInput
                                    ariaLabel={isPt ? `Hora do retorno ${idx + 1}` : `Exchange ${idx + 1} time`}
                                    disabled={dateDisabled}
                                    value={timePart}
                                    onChange={(nextTime) => {
                                      updateGroup(group.key, (g) => ({
                                        ...g,
                                        exchanges: g.exchanges.map((item, i) =>
                                          i === idx
                                            ? {
                                                ...item,
                                                date: `${datePart}T${nextTime}`,
                                              }
                                            : item,
                                        ),
                                      }));
                                    }}
                                    className="h-9 w-[4.6rem] shrink-0 rounded-sm border border-slate-300/90 bg-white px-1.5 text-center font-mono text-xs text-foreground shadow-xs transition-[border-color,box-shadow,background-color] hover:border-slate-400/90 focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-60 dark:border-slate-700/90 dark:bg-slate-950/60 dark:text-slate-100 dark:hover:border-slate-600 dark:focus-visible:border-sky-400/80 dark:focus-visible:ring-sky-400/25"
                                  />
                                </>
                              );
                            })()}
                          </div>

                          <div className="flex items-center gap-1">
                            <div className="min-w-0 flex-1">
                              <CurrencyInput
                                id={`et-${group.key}-ex-price-${idx}`}
                                label={isPt ? `Valor retorno ${idx + 1}` : `Exchange ${idx + 1} price`}
                                hideLabel
                                compactSign
                                disabled={isLocked}
                                valueCents={ex.price}
                                onChangeCents={(val) => {
                                  updateGroup(group.key, (g) => ({
                                    ...g,
                                    exchanges: g.exchanges.map((item, i) =>
                                      i === idx ? { ...item, price: val } : item,
                                    ),
                                  }));
                                }}
                              />
                            </div>
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              aria-label={
                                isLocked
                                  ? isPt
                                    ? `Desbloquear retorno ${idx + 1}`
                                    : `Unlock exchange ${idx + 1}`
                                  : isPt
                                    ? `Bloquear retorno ${idx + 1}`
                                    : `Lock exchange ${idx + 1}`
                              }
                              title={
                                isLocked
                                  ? isPt
                                    ? "Desbloquear"
                                    : "Unlock"
                                  : isPt
                                    ? "Bloquear"
                                    : "Lock"
                              }
                              className={cn(
                                "h-10 w-10 shrink-0 rounded-sm px-0",
                                isLocked
                                  ? "border-emerald-500/50 bg-emerald-500/10 text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-300"
                                  : "border-red-500/50 bg-red-500/10 text-red-700 hover:bg-red-500/20 dark:text-red-300",
                              )}
                              onClick={() => {
                                updateGroup(group.key, (g) => ({
                                  ...g,
                                  exchanges: g.exchanges.map((item, i) =>
                                    i === idx ? { ...item, locked: !item.locked } : item,
                                  ),
                                }));
                              }}
                            >
                              {isLocked ? (
                                <Lock className="h-4 w-4" />
                              ) : (
                                <Unlock className="h-4 w-4" />
                              )}
                            </Button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}

                {group.exchanges.length > 0 && groupDiff !== 0 && (
                  <p className="text-xs font-medium text-amber-700 dark:text-amber-300">
                    {isPt
                      ? `Diferença entre soma dos retornos e valor a retornar: ${formatCents(groupDiff, intlLocale)}`
                      : `Difference between exchanges sum and return price: ${formatCents(groupDiff, intlLocale)}`}
                  </p>
                )}
              </div>
            );
          })}
        </div>

        {hasMismatch && (
          <div className="border-t border-border pt-3">
            <span className="text-xs font-medium text-amber-700 dark:text-amber-300">
              {isPt
                ? "Ajuste os valores dos retornos para bater com o valor a retornar."
                : "Exchange amounts must match the price to be returned."}
            </span>
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
