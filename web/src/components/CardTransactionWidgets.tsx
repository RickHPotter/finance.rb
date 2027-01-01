import {
  Bookmark,
  CheckSquare,
  ChevronDown,
  Copy,
  CreditCard,
  Eye,
  MoreVertical,
  Pencil,
  ReceiptText,
  RefreshCw,
  Shapes,
  Trash2,
  Wallet,
} from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { CurrencyInput } from "@/components/CurrencyInput";
import { DatetimePickerInput } from "@/components/DatetimePickerInput";
import { EntityAvatar as SharedEntityAvatar } from "@/components/EntityAvatar";
import { ModalDialog } from "@/components/ModalDialog";
import { SafeLink } from "@/components/ScreenChrome";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, type SelectOption } from "@/components/ui/select";
import { useAuth } from "@/lib/auth-context";
import { translateCategoryName, type Locale } from "@/lib/i18n";
import { formatCents } from "@/lib/money";
import type { CategoryDto } from "@/types/generated/CategoryDto";
import type { MonthYearCountDto } from "@/types/generated/MonthYearCountDto";
import type { PayInAdvanceWindowDto } from "@/types/generated/PayInAdvanceWindowDto";
import type { TxCategoryChipDto } from "@/types/generated/TxCategoryChipDto";
import type { TxEntityChipDto } from "@/types/generated/TxEntityChipDto";
import type { TxLineItemDto } from "@/types/generated/TxLineItemDto";

export interface CommonAdvancedFilterFields {
  fromCtPrice: string;
  toCtPrice: string;
  fromPrice: string;
  toPrice: string;
  fromInstallmentsCount: string;
  toInstallmentsCount: string;
  exchangeBoundType: "all" | "bound" | "unbound";
}

export interface CardAdvancedFilterState extends CommonAdvancedFilterFields {
  paidFilter: "all" | "paid" | "unpaid";
}

export interface CashAdvancedFilterState extends CommonAdvancedFilterFields {
  paidFilter: "all" | "paid" | "pending" | "overdue";
  fromDate: string;
  toDate: string;
}

export function buildCategoryOptions(categories: CategoryDto[], locale: Locale): SelectOption[] {
  const activeIds = new Set(categories.map((c) => c.id));
  const childrenByParent = new Map<number, CategoryDto[]>();
  const roots: CategoryDto[] = [];

  for (const cat of categories) {
    if (cat.parent_category_id !== null && activeIds.has(cat.parent_category_id)) {
      const list = childrenByParent.get(cat.parent_category_id) ?? [];
      list.push(cat);
      childrenByParent.set(cat.parent_category_id, list);
    } else {
      roots.push(cat);
    }
  }

  const options: SelectOption[] = [];
  for (const root of roots) {
    options.push({
      value: String(root.id),
      label: translateCategoryName(root.category_name, root.built_in, locale),
      swatchColour: root.colour,
      swatchTextColour: root.resolved_text_colour,
    });
    for (const child of childrenByParent.get(root.id) ?? []) {
      options.push({
        value: String(child.id),
        label: translateCategoryName(child.category_name, child.built_in, locale),
        swatchColour: child.colour,
        swatchTextColour: child.resolved_text_colour,
        indent: true,
      });
    }
  }
  return options;
}

export function buildCountsByMonthForYear(
  monthYearCounts: MonthYearCountDto[] | undefined,
  filterYear: number,
): Record<number, number> {
  const counts: Record<number, number> = {};
  for (const item of monthYearCounts ?? []) {
    if (item.year === filterYear) {
      counts[item.month] = item.count;
    }
  }
  return counts;
}

export function buildAvailableYears(years: number[] | undefined, filterYear: number): number[] {
  if (!years || years.length === 0) return [filterYear - 1, filterYear, filterYear + 1];
  const min = Math.min(...years, filterYear - 1);
  const max = Math.max(...years, filterYear + 1);
  return Array.from({ length: max - min + 1 }, (_, i) => min + i);
}

export function useShiftKeyHeld() {
  const shiftPressedRef = useRef(false);
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Shift") shiftPressedRef.current = true;
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Shift") shiftPressedRef.current = false;
    };
    const onBlur = () => {
      shiftPressedRef.current = false;
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, []);
  return shiftPressedRef;
}

export type RowColorMode = "row_coloured" | "badges_only";

export function resolveRowColorMode(raw?: string | null): RowColorMode {
  return raw === "badges_only" ? "badges_only" : "row_coloured";
}

export function rowColourStyle(
  categories: TxCategoryChipDto[],
  mode: RowColorMode,
): CSSProperties | undefined {
  if (mode !== "row_coloured" || categories.length === 0) {
    return undefined;
  }
  const primary = categories[0];
  return {
    backgroundColor: primary.colour,
    color: primary.resolved_text_colour,
  };
}

export function FloatingTotalBookmark({
  totalCents,
  intlLocale,
  label,
}: {
  totalCents: number;
  intlLocale: "en-US" | "pt-BR";
  label: string;
}) {
  const isPositive = totalCents > 0;
  const badgeNode = (
    <div
      id="totalPriceSum"
      aria-label={label}
      title={label}
      className={`pointer-events-auto inline-flex items-center gap-2 rounded-t-lg border px-3 py-1.5 font-mono text-sm font-bold shadow-md ${
        isPositive
          ? "border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-700"
          : "border-yellow-600 bg-yellow-400 text-black"
      }`}
    >
      <Bookmark className="h-3.5 w-3.5 fill-current opacity-90" />
      <span>{formatCents(totalCents, intlLocale)}</span>
    </div>
  );

  const slot =
    typeof document !== "undefined" ? document.getElementById("page_bookmark_slot") : null;
  if (slot) {
    return createPortal(badgeNode, slot);
  }

  return <div className="pointer-events-none mb-2 flex justify-end">{badgeNode}</div>;
}

export function FiscalImportPeriodMenu({ isPt }: { isPt: boolean }) {
  const [open, setOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div ref={menuRef} className="relative">
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-expanded={open}
        aria-haspopup="menu"
        onClick={() => setOpen((v) => !v)}
      >
        <ReceiptText className="h-3.5 w-3.5" />
        <span>{isPt ? "Importar Nota" : "Fiscal Import"}</span>
        <ChevronDown className="h-3.5 w-3.5 opacity-70" />
      </Button>
      {open && (
        <div
          role="menu"
          className="absolute right-0 top-full z-50 mt-1 min-w-44 rounded-md border border-border bg-card p-1 text-card-foreground shadow-lg"
        >
          <SafeLink
            to="/fiscal-imports/new"
            className="flex w-full items-center rounded-sm px-2.5 py-1.5 text-sm hover:bg-accent hover:text-accent-foreground"
            onClick={() => setOpen(false)}
          >
            {isPt ? "Importar agora" : "Import now"}
          </SafeLink>
          <SafeLink
            to="/fiscal-imports"
            className="flex w-full items-center rounded-sm px-2.5 py-1.5 text-sm hover:bg-accent hover:text-accent-foreground"
            onClick={() => setOpen(false)}
          >
            {isPt ? "Usar rascunho salvo" : "Use saved"}
          </SafeLink>
        </div>
      )}
    </div>
  );
}

function CategoryChip({
  cat,
  locale,
  fullWidth = false,
}: {
  cat: TxCategoryChipDto;
  locale: Locale;
  fullWidth?: boolean;
}) {
  const displayName = translateCategoryName(cat.category_name, cat.built_in, locale);
  const displayParentName = cat.parent_category_name
    ? translateCategoryName(cat.parent_category_name, cat.parent_built_in, locale)
    : null;
  const fullLabel = displayParentName ? `${displayParentName} → ${displayName}` : displayName;
  return (
    <span
      title={fullLabel}
      className={`inline-flex h-[26px] max-w-full min-w-0 items-center justify-center overflow-hidden rounded-md border border-current/25 px-2.5 text-xs font-medium leading-none whitespace-nowrap ${
        fullWidth ? "w-full" : ""
      }`}
      style={{ backgroundColor: cat.colour, color: cat.resolved_text_colour }}
    >
      {displayParentName ? (
        <span className="truncate">
          <span className="font-semibold opacity-80">{displayParentName}</span>
          <span className="mx-1 opacity-75">→</span>
          <span className="font-bold">{displayName}</span>
        </span>
      ) : (
        <span className="truncate">{displayName}</span>
      )}
    </span>
  );
}

function useHoverPortalPopover(align: "start" | "center" | "end") {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ top: number; left: number; right: number }>({
    top: 0,
    left: 0,
    right: 0,
  });
  const triggerRef = useRef<HTMLDivElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearCloseTimer = () => {
    if (closeTimerRef.current !== null) {
      clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  };

  const syncPosition = () => {
    const el = triggerRef.current;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    const top = Math.max(8, rect.bottom + 4);
    const left = align === "center" ? rect.left + rect.width / 2 : rect.left;
    const right = Math.max(8, window.innerWidth - rect.right);
    setPos({ top, left, right });
  };

  const openMenu = () => {
    clearCloseTimer();
    syncPosition();
    setOpen(true);
  };

  const scheduleClose = () => {
    clearCloseTimer();
    closeTimerRef.current = setTimeout(() => setOpen(false), 120);
  };

  const toggleMenu = () => {
    clearCloseTimer();
    setOpen((prev) => {
      if (!prev) syncPosition();
      return !prev;
    });
  };

  const closeNow = () => {
    clearCloseTimer();
    setOpen(false);
  };

  useEffect(() => {
    return () => clearCloseTimer();
  }, []);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        triggerRef.current &&
        !triggerRef.current.contains(target) &&
        (!menuRef.current || !menuRef.current.contains(target))
      ) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const onScrollOrResize = (e: Event) => {
      if (menuRef.current && e.target instanceof Node && menuRef.current.contains(e.target)) {
        return;
      }
      setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    window.addEventListener("scroll", onScrollOrResize, true);
    window.addEventListener("resize", onScrollOrResize);
    return () => {
      document.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("scroll", onScrollOrResize, true);
      window.removeEventListener("resize", onScrollOrResize);
    };
  }, [open]);

  const portalStyle: CSSProperties =
    align === "center"
      ? { top: pos.top, left: pos.left, transform: "translateX(-50%)" }
      : align === "start"
        ? { top: pos.top, left: pos.left }
        : { top: pos.top, right: pos.right };

  return {
    open,
    triggerRef,
    menuRef,
    portalStyle,
    openMenu,
    scheduleClose,
    toggleMenu,
    closeNow,
  };
}

export function CategoryPopoverCell({
  categories,
  align = "center",
}: {
  categories: TxCategoryChipDto[];
  align?: "center" | "start";
}) {
  const { locale } = useAuth();
  const { open, triggerRef, menuRef, portalStyle, openMenu, scheduleClose, toggleMenu } =
    useHoverPortalPopover(align);

  if (categories.length === 0) {
    return <span className="text-xs text-muted-foreground">-</span>;
  }

  const justifyClass = align === "start" ? "justify-start" : "justify-center";

  if (categories.length <= 2) {
    return (
      <div className={`flex max-w-full min-w-0 flex-wrap items-center gap-1 ${justifyClass}`}>
        {categories.map((cat) => (
          <CategoryChip key={cat.id} cat={cat} locale={locale} />
        ))}
      </div>
    );
  }

  return (
    <div
      ref={triggerRef}
      className={`relative flex max-w-full min-w-0 items-center ${justifyClass}`}
      onMouseEnter={openMenu}
      onMouseLeave={scheduleClose}
    >
      <button
        type="button"
        onClick={toggleMenu}
        className="inline-flex max-w-full min-w-0 items-center gap-1 rounded-md transition-opacity hover:opacity-90"
      >
        <CategoryChip cat={categories[0]} locale={locale} />
        <span className="inline-flex h-[26px] shrink-0 items-center justify-center rounded-md border border-current/40 bg-transparent px-2 text-xs font-semibold leading-none text-inherit">
          +{categories.length - 1}
        </span>
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            onMouseEnter={openMenu}
            onMouseLeave={scheduleClose}
            style={portalStyle}
            className="fixed z-[90] flex min-w-48 flex-col gap-1.5 rounded-md border border-border bg-card p-2 shadow-lg"
          >
            {categories.map((cat) => (
              <CategoryChip key={cat.id} cat={cat} locale={locale} fullWidth />
            ))}
          </div>,
          document.body,
        )}
    </div>
  );
}

export function CompositeBadgeCell({
  lineItems,
  installmentsCount,
}: {
  lineItems: TxLineItemDto[];
  installmentsCount: number;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const { open, triggerRef, menuRef, portalStyle, openMenu, scheduleClose, toggleMenu } =
    useHoverPortalPopover("start");

  if (lineItems.length === 0) {
    return null;
  }

  const multiInstallment = installmentsCount > 1;
  const breakdownTitle = isPt ? "Detalhamento dos itens" : "Line Items Breakdown";

  return (
    <div
      ref={triggerRef}
      className="relative inline-flex shrink-0 items-center"
      onMouseEnter={openMenu}
      onMouseLeave={scheduleClose}
    >
      <button
        type="button"
        title={breakdownTitle}
        aria-label={breakdownTitle}
        onClick={(e) => {
          e.stopPropagation();
          toggleMenu();
        }}
        className="inline-flex items-center justify-center rounded-sm p-0.5 text-inherit transition-opacity hover:opacity-75"
      >
        <Shapes className="h-4 w-4 stroke-[2.2]" aria-hidden="true" />
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="region"
            aria-label={breakdownTitle}
            onMouseEnter={openMenu}
            onMouseLeave={scheduleClose}
            style={portalStyle}
            className="fixed z-[95] w-[24rem] max-w-[92vw] overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl sm:w-[28rem]"
          >
            <div className="flex items-center justify-between border-b border-border bg-muted/40 px-3 py-2">
              <div className="flex items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-muted-foreground">
                <Shapes className="h-4 w-4" aria-hidden="true" />
                <span>{breakdownTitle}</span>
              </div>
              <span className="rounded-full border border-purple-400/40 bg-purple-500/10 px-2 py-0.5 text-[11px] font-semibold text-purple-700 dark:text-purple-300">
                {lineItems.length} {isPt ? "itens" : "line items"}
              </span>
            </div>

            <div className="grid grid-cols-12 border-b border-border bg-muted/20 px-3 py-1.5 text-[10px] font-bold uppercase tracking-wider text-muted-foreground">
              <span className="col-span-5 text-left">{isPt ? "Descrição" : "Description"}</span>
              <span className="col-span-3 text-left">{isPt ? "Categoria" : "Category"}</span>
              <span className="col-span-2 text-left">{isPt ? "Entidade" : "Entity"}</span>
              <span className="col-span-2 text-right">{isPt ? "Valor" : "Price"}</span>
            </div>

            <div className="max-h-60 divide-y divide-border overflow-y-auto">
              {lineItems.map((item) => {
                const displayPrice = multiInstallment
                  ? Math.round(item.price / installmentsCount)
                  : item.price;
                const priceTitle = multiInstallment
                  ? `${isPt ? "Total" : "Parent total"} ${formatCents(item.price, intlLocale)}`
                  : formatCents(item.price, intlLocale);
                return (
                  <div
                    key={item.id}
                    className="grid grid-cols-12 items-center gap-1 px-3 py-2 text-xs hover:bg-muted/30"
                  >
                    <div className="col-span-5 min-w-0 pr-1 text-left">
                      <p className="truncate font-semibold text-foreground">{item.description}</p>
                      {item.comment && (
                        <p className="truncate text-[11px] text-muted-foreground">
                          {item.comment}
                        </p>
                      )}
                    </div>
                    <div className="col-span-3 min-w-0 pr-1 text-left">
                      {item.category ? (
                        <CategoryChip cat={item.category} locale={locale} />
                      ) : (
                        <span className="text-[11px] text-muted-foreground">-</span>
                      )}
                    </div>
                    <div className="col-span-2 min-w-0 pr-1 text-left">
                      {item.entity ? (
                        <span className="inline-flex max-w-full items-center gap-1 truncate text-[11px] text-muted-foreground">
                          <EntityAvatar entity={item.entity} sizeClass="size-3.5" />
                          <span className="truncate">{item.entity.entity_name}</span>
                        </span>
                      ) : (
                        <span className="text-[11px] text-muted-foreground">-</span>
                      )}
                    </div>
                    <div
                      className="col-span-2 text-right font-mono text-xs font-bold whitespace-nowrap text-foreground"
                      title={priceTitle}
                    >
                      {formatCents(displayPrice, intlLocale)}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}

function EntityAvatar({ entity, sizeClass = "size-5" }: { entity: TxEntityChipDto; sizeClass?: string }) {
  return (
    <SharedEntityAvatar
      name={entity.entity_name}
      avatarName={entity.avatar_name}
      avatarAttachmentId={entity.avatar_attachment_id}
      sizeClass={sizeClass}
      iconClass="h-3 w-3"
    />
  );
}

function EntityItemRow({
  ent,
  userCardId,
  newTxBasePath = "/card-transactions/new",
  intlLocale,
  isPt,
  onNavigate,
  compact = false,
}: {
  ent: TxEntityChipDto;
  userCardId?: number;
  newTxBasePath?: string;
  intlLocale: "pt-BR" | "en-US";
  isPt: boolean;
  onNavigate?: () => void;
  compact?: boolean;
}) {
  const newTxHref = userCardId
    ? `${newTxBasePath}?entity_id=${ent.id}&user_card_id=${userCardId}`
    : `${newTxBasePath}?entity_id=${ent.id}`;
  const isCardBound = ent.exchange_bound_type === "card_bound";
  const boundLabel = isCardBound
    ? isPt
      ? "Vínculo com cartão"
      : "Card-bound"
    : isPt
      ? "Avulsa"
      : "Standalone";

  return (
    <div
      className={
        compact
          ? "inline-flex h-[26px] max-w-full min-w-0 items-center gap-1.5 rounded-md border border-current/40 bg-transparent px-2 text-xs font-normal text-inherit"
          : "flex items-center justify-between gap-2 rounded-sm px-1.5 py-1 text-xs font-normal text-foreground hover:bg-accent"
      }
    >
      <SafeLink
        to={newTxHref}
        onClick={onNavigate}
        className="inline-flex min-w-0 items-center gap-1.5 leading-none hover:underline"
      >
        <EntityAvatar entity={ent} />
        <span className={compact ? "max-w-28 truncate leading-none" : "truncate leading-none"}>
          {ent.entity_name}
        </span>
      </SafeLink>
      {ent.exchanges_count > 0 && (
        <span
          title={boundLabel}
          aria-label={boundLabel}
          className={`inline-flex shrink-0 items-center gap-1 text-xs font-normal leading-none ${
            compact ? "text-inherit" : "text-muted-foreground"
          }`}
        >
          <span className="inline-flex shrink-0 items-center justify-center">
            {isCardBound ? (
              <CreditCard className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            )}
          </span>
          <span className="leading-none">
            [{formatCents(ent.price_to_be_returned, intlLocale)}] ({ent.exchanges_count})
          </span>
        </span>
      )}
    </div>
  );
}

export function EntityPopoverCell({
  entities,
  userCardId,
  newTxBasePath = "/card-transactions/new",
  align = "center",
}: {
  entities: TxEntityChipDto[];
  userCardId?: number;
  newTxBasePath?: string;
  align?: "center" | "start";
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const { open, triggerRef, menuRef, portalStyle, openMenu, scheduleClose, toggleMenu, closeNow } =
    useHoverPortalPopover(align === "start" ? "start" : "end");

  if (entities.length === 0) {
    return <span className="text-xs text-muted-foreground">-</span>;
  }

  const justifyClass = align === "start" ? "justify-start" : "justify-center";

  if (entities.length === 1) {
    return (
      <div className={`flex max-w-full min-w-0 items-center ${justifyClass}`}>
        <EntityItemRow
          ent={entities[0]}
          userCardId={userCardId}
          newTxBasePath={newTxBasePath}
          intlLocale={intlLocale}
          isPt={isPt}
          compact
        />
      </div>
    );
  }

  return (
    <div
      ref={triggerRef}
      className={`relative flex max-w-full min-w-0 items-center ${justifyClass}`}
      onMouseEnter={openMenu}
      onMouseLeave={scheduleClose}
    >
      <button
        type="button"
        onClick={toggleMenu}
        className="inline-flex h-[26px] max-w-full min-w-0 items-center gap-1 rounded-md border border-current/40 bg-transparent px-2 text-xs font-medium text-inherit transition-colors hover:bg-current/10"
      >
        <div className="flex -space-x-1.5">
          {entities.slice(0, 2).map((ent) => (
            <EntityAvatar key={ent.id} entity={ent} />
          ))}
        </div>
        <span>+{entities.length - 1}</span>
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            onMouseEnter={openMenu}
            onMouseLeave={scheduleClose}
            style={portalStyle}
            className="fixed z-[90] flex min-w-52 flex-col gap-1 rounded-md border border-border bg-card p-2 shadow-lg"
          >
            {entities.map((ent) => (
              <EntityItemRow
                key={ent.id}
                ent={ent}
                userCardId={userCardId}
                newTxBasePath={newTxBasePath}
                intlLocale={intlLocale}
                isPt={isPt}
                onNavigate={closeNow}
              />
            ))}
          </div>,
          document.body,
        )}
    </div>
  );
}

const ACTION_ICON_BTN =
  "inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground";

export function MobileCardPriceBookmark({
  cents,
  intlLocale,
  strikeThrough = false,
}: {
  cents: number;
  intlLocale: "en-US" | "pt-BR";
  strikeThrough?: boolean;
}) {
  const isPositive = cents > 0;
  return (
    <span
      className={`pointer-events-none absolute -top-3 right-3 z-10 inline-flex items-center gap-1 rounded-t-md rounded-b-sm border px-2 py-0.5 font-mono text-xs font-bold leading-tight shadow-sm whitespace-nowrap ${
        isPositive
          ? "border-emerald-600 bg-emerald-600 text-white dark:border-emerald-500 dark:bg-emerald-700"
          : "border-yellow-600 bg-yellow-400 text-black"
      } ${strikeThrough ? "line-through decoration-2 opacity-80" : ""}`}
    >
      <Bookmark className="h-3 w-3 shrink-0 fill-current opacity-85" aria-hidden="true" />
      <span>{formatCents(cents, intlLocale)}</span>
    </span>
  );
}

export function MobileCardBalanceRow({
  balanceCents,
  intlLocale,
  isColoured,
  isPt,
}: {
  balanceCents: number;
  intlLocale: "en-US" | "pt-BR";
  isColoured: boolean;
  isPt: boolean;
}) {
  const isNegative = balanceCents < 0;
  return (
    <div
      className={`flex items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-xs ${
        isNegative
          ? isColoured
            ? "border-red-900/40 bg-red-100/90 text-red-950"
            : "border-red-500/35 bg-red-500/10 text-red-700 dark:text-red-300"
          : isColoured
            ? "border-black/20 bg-white/70 text-black"
            : "border-border/80 bg-muted/45 text-foreground"
      }`}
    >
      <span className="inline-flex items-center gap-1.5 text-[11px] font-semibold tracking-wider uppercase opacity-80">
        <Wallet className="h-3.5 w-3.5 shrink-0 opacity-85" aria-hidden="true" />
        <span>{isPt ? "Saldo" : "Balance"}</span>
      </span>
      <span className="font-mono text-sm font-bold leading-none tabular-nums">
        {formatCents(balanceCents, intlLocale)}
      </span>
    </div>
  );
}

export function CardInstallmentRowActions({
  txId,
  description,
  userCardId,
  onDelete,
}: {
  txId: number;
  description: string;
  userCardId?: string;
  onDelete: () => void;
}) {
  const duplicateQuery = userCardId
    ? `duplicate_from=${txId}&user_card_id=${userCardId}`
    : `duplicate_from=${txId}`;
  return (
    <div className="flex items-center justify-end gap-1">
      <SafeLink
        to={`/card-transactions/${txId}`}
        className={ACTION_ICON_BTN}
        aria-label={`Show ${description}`}
        title={`Show ${description}`}
      >
        <Eye className="h-3.5 w-3.5" />
      </SafeLink>
      <SafeLink
        to={`/card-transactions/new?${duplicateQuery}`}
        className={ACTION_ICON_BTN}
        aria-label={`Duplicate ${description}`}
        title={`Duplicate ${description}`}
      >
        <Copy className="h-3.5 w-3.5" />
      </SafeLink>
      <button
        type="button"
        onClick={onDelete}
        className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
        aria-label={`Delete ${description}`}
        title={`Delete ${description}`}
      >
        <Trash2 className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

export function CashInstallmentRowActions({
  txId,
  description,
  paid,
  canUnpay = true,
  canBeDestroyed,
  isPt,
  onTogglePaid,
  onDelete,
}: {
  txId: number;
  description: string;
  paid: boolean;
  canUnpay?: boolean;
  canBeDestroyed: boolean;
  isPt: boolean;
  onTogglePaid: () => void;
  onDelete: () => void;
}) {
  const paidLabel = paid
    ? isPt
      ? `Marcar ${description} como não pago`
      : `Mark ${description} unpaid`
    : isPt
      ? `Pagar ${description}`
      : `Pay ${description}`;
  return (
    <div className="flex items-center justify-end gap-1">
      <SafeLink
        to={`/cash/${txId}`}
        className={ACTION_ICON_BTN}
        aria-label={`Show ${description}`}
        title={isPt ? "Visualizar" : "Show"}
      >
        <Eye className="h-3.5 w-3.5" />
      </SafeLink>
      {(!paid || canUnpay) && (
        <button
          type="button"
          onClick={onTogglePaid}
          className={ACTION_ICON_BTN}
          aria-label={paidLabel}
          title={
            paid
              ? isPt
                ? "Marcar como não pago"
                : "Mark unpaid"
              : isPt
                ? "Pagar"
                : "Pay"
          }
        >
          <CheckSquare className="h-3.5 w-3.5" />
        </button>
      )}
      <SafeLink
        to={`/cash/new?duplicate_from=${txId}`}
        className={ACTION_ICON_BTN}
        aria-label={`Duplicate ${description}`}
        title={isPt ? "Duplicar" : "Duplicate"}
      >
        <Copy className="h-3.5 w-3.5" />
      </SafeLink>
      {canBeDestroyed && (
        <button
          type="button"
          onClick={onDelete}
          className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-red-200 bg-background text-red-700 shadow-2xs transition-colors hover:border-red-600 hover:bg-red-600 hover:text-white dark:border-red-900/60 dark:text-red-400"
          aria-label={`Delete ${description}`}
          title={isPt ? "Excluir" : "Delete"}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      )}
    </div>
  );
}

export function CashInstallmentRowActionsMenu({
  txId,
  description,
  paid,
  canUnpay = true,
  canBeDestroyed,
  isPt,
  onTogglePaid,
  onDelete,
}: {
  txId: number;
  description: string;
  paid: boolean;
  canUnpay?: boolean;
  canBeDestroyed: boolean;
  isPt: boolean;
  onTogglePaid: () => void;
  onDelete: () => void;
}) {
  const { open, triggerRef, menuRef, portalStyle, toggleMenu, closeNow } =
    useHoverPortalPopover("end");

  return (
    <div ref={triggerRef} className="relative inline-flex justify-end">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={isPt ? `Ações para ${description}` : `Actions for ${description}`}
        title={isPt ? `Ações para ${description}` : `Actions for ${description}`}
        onClick={toggleMenu}
        className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground"
      >
        <MoreVertical className="h-4 w-4" aria-hidden="true" />
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            style={portalStyle}
            className="fixed z-[95] flex min-w-44 flex-col gap-0.5 rounded-md border border-border bg-card p-1 text-card-foreground shadow-xl"
          >
            <SafeLink
              to={`/cash/${txId}`}
              role="menuitem"
              onClick={closeNow}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
            >
              <Eye className="h-3.5 w-3.5" />
              <span>{isPt ? "Visualizar" : "Show"}</span>
            </SafeLink>
            {(!paid || canUnpay) && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  closeNow();
                  onTogglePaid();
                }}
                className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
              >
                <CheckSquare className="h-3.5 w-3.5" />
                <span>
                  {paid
                    ? isPt
                      ? "Marcar como não pago"
                      : "Mark unpaid"
                    : isPt
                      ? "Pagar"
                      : "Pay"}
                </span>
              </button>
            )}
            <SafeLink
              to={`/cash/new?duplicate_from=${txId}`}
              role="menuitem"
              onClick={closeNow}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
            >
              <Copy className="h-3.5 w-3.5" />
              <span>{isPt ? "Duplicar" : "Duplicate"}</span>
            </SafeLink>
            {canBeDestroyed && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  closeNow();
                  onDelete();
                }}
                className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium text-destructive hover:bg-destructive/10"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>{isPt ? "Excluir" : "Delete"}</span>
              </button>
            )}
          </div>,
          document.body,
        )}
    </div>
  );
}

export function BudgetRowActionsMenu({
  budgetId,
  description,
  isPt,
  onDelete,
}: {
  budgetId: number;
  description: string;
  isPt: boolean;
  onDelete: () => void;
}) {
  const { open, triggerRef, menuRef, portalStyle, toggleMenu, closeNow } =
    useHoverPortalPopover("end");

  return (
    <div ref={triggerRef} className="relative inline-flex justify-end">
      <button
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={isPt ? `Ações para ${description}` : `Actions for ${description}`}
        title={isPt ? `Ações para ${description}` : `Actions for ${description}`}
        onClick={toggleMenu}
        className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-border bg-background/90 text-foreground shadow-2xs transition-colors hover:bg-accent hover:text-accent-foreground"
      >
        <MoreVertical className="h-4 w-4" aria-hidden="true" />
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            style={portalStyle}
            className="fixed z-[95] flex min-w-44 flex-col gap-0.5 rounded-md border border-border bg-card p-1 text-card-foreground shadow-xl"
          >
            <SafeLink
              to={`/budgets/${budgetId}`}
              role="menuitem"
              onClick={closeNow}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
            >
              <Eye className="h-3.5 w-3.5" />
              <span>{isPt ? "Visualizar" : "Show"}</span>
            </SafeLink>
            <SafeLink
              to={`/budgets/${budgetId}/edit`}
              role="menuitem"
              onClick={closeNow}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
            >
              <Pencil className="h-3.5 w-3.5" />
              <span>{isPt ? "Editar" : "Edit"}</span>
            </SafeLink>
            <SafeLink
              to={`/budgets/new?duplicate_from=${budgetId}`}
              role="menuitem"
              onClick={closeNow}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent hover:text-accent-foreground"
            >
              <Copy className="h-3.5 w-3.5" />
              <span>{isPt ? "Duplicar" : "Duplicate"}</span>
            </SafeLink>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                closeNow();
                onDelete();
              }}
              className="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-xs font-medium text-destructive hover:bg-destructive/10"
            >
              <Trash2 className="h-3.5 w-3.5" />
              <span>{isPt ? "Excluir" : "Delete"}</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}

function TransactionAdvancedFilterCommonFields<T extends CommonAdvancedFilterFields>({
  isPt,
  draft,
  onDraftChange,
}: {
  isPt: boolean;
  draft: T;
  onDraftChange: (next: T) => void;
}) {
  return (
    <>
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <Label htmlFor="adv-ct-from">
            {isPt ? "Valor total da transação (de)" : "Transaction price (from)"}
          </Label>
          <Input
            id="adv-ct-from"
            placeholder="-500.00"
            value={draft.fromCtPrice}
            onChange={(e) => onDraftChange({ ...draft, fromCtPrice: e.target.value })}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor="adv-ct-to">
            {isPt ? "Valor total da transação (até)" : "Transaction price (to)"}
          </Label>
          <Input
            id="adv-ct-to"
            placeholder="0.00"
            value={draft.toCtPrice}
            onChange={(e) => onDraftChange({ ...draft, toCtPrice: e.target.value })}
          />
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <Label htmlFor="adv-inst-from">
            {isPt ? "Valor da parcela (de)" : "Installment price (from)"}
          </Label>
          <Input
            id="adv-inst-from"
            placeholder="-100.00"
            value={draft.fromPrice}
            onChange={(e) => onDraftChange({ ...draft, fromPrice: e.target.value })}
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor="adv-inst-to">
            {isPt ? "Valor da parcela (até)" : "Installment price (to)"}
          </Label>
          <Input
            id="adv-inst-to"
            placeholder="0.00"
            value={draft.toPrice}
            onChange={(e) => onDraftChange({ ...draft, toPrice: e.target.value })}
          />
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1">
          <Label htmlFor="adv-count-from">
            {isPt ? "Parcelas (mín.)" : "Installments count (min)"}
          </Label>
          <Input
            id="adv-count-from"
            type="number"
            min={1}
            value={draft.fromInstallmentsCount}
            onChange={(e) =>
              onDraftChange({ ...draft, fromInstallmentsCount: e.target.value })
            }
          />
        </div>
        <div className="space-y-1">
          <Label htmlFor="adv-count-to">
            {isPt ? "Parcelas (máx.)" : "Installments count (max)"}
          </Label>
          <Input
            id="adv-count-to"
            type="number"
            min={1}
            value={draft.toInstallmentsCount}
            onChange={(e) =>
              onDraftChange({ ...draft, toInstallmentsCount: e.target.value })
            }
          />
        </div>
      </div>

      <div className="space-y-1">
        <Label htmlFor="adv-exchange">
          {isPt ? "Vínculo de Rateio" : "Exchange Bound Filter"}
        </Label>
        <Select
          id="adv-exchange"
          ariaLabel={isPt ? "Vínculo de Rateio" : "Exchange Bound Filter"}
          searchable={false}
          value={draft.exchangeBoundType}
          onValueChange={(v) =>
            onDraftChange({ ...draft, exchangeBoundType: v as "all" | "bound" | "unbound" })
          }
          options={[
            { value: "all", label: isPt ? "Todos" : "All" },
            { value: "bound", label: isPt ? "Com rateio" : "Bound to exchange" },
            { value: "unbound", label: isPt ? "Sem rateio" : "Unbound" },
          ]}
        />
      </div>
    </>
  );
}

export function CardAdvancedFilterModal({
  open,
  isPt,
  draft,
  onDraftChange,
  onApply,
  onClear,
  onClose,
}: {
  open: boolean;
  isPt: boolean;
  draft: CardAdvancedFilterState;
  onDraftChange: (next: CardAdvancedFilterState) => void;
  onApply: () => void;
  onClear: () => void;
  onClose: () => void;
}) {
  return (
    <ModalDialog
      open={open}
      title={isPt ? "Filtros Avançados" : "Advanced Filters"}
      onClose={onClose}
    >
      <div className="space-y-4 text-sm">
        <div className="space-y-1">
          <Label htmlFor="adv-paid">{isPt ? "Status de Pagamento" : "Paid Status"}</Label>
          <Select
            id="adv-paid"
            ariaLabel={isPt ? "Status de Pagamento" : "Paid Status"}
            searchable={false}
            value={draft.paidFilter}
            onValueChange={(v) =>
              onDraftChange({ ...draft, paidFilter: v as "all" | "paid" | "unpaid" })
            }
            options={[
              { value: "all", label: isPt ? "Todos" : "All" },
              { value: "paid", label: isPt ? "Pagos" : "Paid" },
              { value: "unpaid", label: isPt ? "Em aberto" : "Unpaid" },
            ]}
          />
        </div>

        <TransactionAdvancedFilterCommonFields
          isPt={isPt}
          draft={draft}
          onDraftChange={onDraftChange}
        />

        <div className="flex flex-wrap justify-between gap-2 pt-2">
          <Button type="button" variant="outline" onClick={onClear}>
            {isPt ? "Limpar" : "Clear"}
          </Button>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onClose}>
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="button" onClick={onApply}>
              {isPt ? "Aplicar" : "Apply"}
            </Button>
          </div>
        </div>
      </div>
    </ModalDialog>
  );
}

export function CashAdvancedFilterModal({
  open,
  isPt,
  draft,
  onDraftChange,
  onApply,
  onClear,
  onClose,
}: {
  open: boolean;
  isPt: boolean;
  draft: CashAdvancedFilterState;
  onDraftChange: (next: CashAdvancedFilterState) => void;
  onApply: () => void;
  onClear: () => void;
  onClose: () => void;
}) {
  return (
    <ModalDialog
      open={open}
      title={isPt ? "Filtros Avançados" : "Advanced Filters"}
      onClose={onClose}
    >
      <div className="space-y-4 text-sm">
        <div className="space-y-1">
          <Label htmlFor="adv-cash-paid">{isPt ? "Status de Pagamento" : "Paid Status"}</Label>
          <Select
            id="adv-cash-paid"
            ariaLabel={isPt ? "Status de Pagamento" : "Paid Status"}
            searchable={false}
            value={draft.paidFilter}
            onValueChange={(v) =>
              onDraftChange({
                ...draft,
                paidFilter: v as CashAdvancedFilterState["paidFilter"],
              })
            }
            options={[
              { value: "all", label: isPt ? "Todos" : "All" },
              { value: "paid", label: isPt ? "Pagos" : "Paid" },
              { value: "pending", label: isPt ? "Pendentes" : "Pending" },
              { value: "overdue", label: isPt ? "Em atraso" : "Overdue" },
            ]}
          />
        </div>

        <TransactionAdvancedFilterCommonFields
          isPt={isPt}
          draft={draft}
          onDraftChange={onDraftChange}
        />

        <div className="grid gap-3 sm:grid-cols-2">
          <DatetimePickerInput
            id="adv-cash-from-date"
            label={isPt ? "Data da parcela (de)" : "Installment date (from)"}
            value={draft.fromDate}
            onChange={(fromDate) => onDraftChange({ ...draft, fromDate })}
          />
          <DatetimePickerInput
            id="adv-cash-to-date"
            label={isPt ? "Data da parcela (até)" : "Installment date (to)"}
            value={draft.toDate}
            onChange={(toDate) => onDraftChange({ ...draft, toDate })}
          />
        </div>

        <div className="flex flex-wrap justify-between gap-2 pt-2">
          <Button type="button" variant="outline" onClick={onClear}>
            {isPt ? "Limpar" : "Clear"}
          </Button>
          <div className="flex gap-2">
            <Button type="button" variant="outline" onClick={onClose}>
              {isPt ? "Cancelar" : "Cancel"}
            </Button>
            <Button type="button" onClick={onApply}>
              {isPt ? "Aplicar" : "Apply"}
            </Button>
          </div>
        </div>
      </div>
    </ModalDialog>
  );
}

const MAX_CARD_ADVANCE_FUTURE_MS = 6 * 60 * 60 * 1000;

function parseLocalDateTime(raw: string): Date | null {
  const m = raw
    .trim()
    .match(/^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2}))?)?$/);
  if (!m) return null;
  const year = Number(m[1]);
  const month = Number(m[2]) - 1;
  const day = Number(m[3]);
  const hour = m[4] ? Number(m[4]) : 0;
  const minute = m[5] ? Number(m[5]) : 0;
  const second = m[6] ? Number(m[6]) : 0;
  const dt = new Date(year, month, day, hour, minute, second);
  return Number.isNaN(dt.getTime()) ? null : dt;
}

function withDefaultTime(raw: string): string {
  if (!raw || raw.includes("T")) return raw;
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return `${raw}T${hh}:${mm}`;
}

export function PayInAdvanceModal({
  windowInfo,
  isPt,
  pending,
  onClose,
  onSubmit,
}: {
  windowInfo: PayInAdvanceWindowDto | null;
  isPt: boolean;
  pending: boolean;
  onClose: () => void;
  onSubmit: (date: string, priceCents: number) => void;
}) {
  const [date, setDate] = useState(() =>
    windowInfo
      ? withDefaultTime(windowInfo.default_date ?? windowInfo.max_date ?? windowInfo.min_date ?? "")
      : "",
  );
  const [priceCents, setPriceCents] = useState(10000);

  useEffect(() => {
    if (windowInfo) {
      setDate(
        withDefaultTime(windowInfo.default_date ?? windowInfo.max_date ?? windowInfo.min_date ?? ""),
      );
      setPriceCents(10000);
    }
  }, [windowInfo]);

  if (!windowInfo) return null;

  const parsedDate = parseLocalDateTime(date);
  const isTooFarInFuture =
    parsedDate !== null && parsedDate.getTime() > Date.now() + MAX_CARD_ADVANCE_FUTURE_MS;

  return (
    <ModalDialog
      open={true}
      title={isPt ? "Adiantar Pagamento do Cartão" : "Pay Card In Advance"}
      onClose={onClose}
    >
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit(date, Math.abs(priceCents));
        }}
      >
        <div className="rounded-md border border-border bg-muted/30 p-2.5 text-xs text-muted-foreground">
          {isPt ? "Janela válida:" : "Valid payment window:"}{" "}
          <span className="font-mono font-medium text-foreground">
            {windowInfo.min_date ?? "..."} → {windowInfo.max_date ?? "..."}
          </span>
        </div>

        <DatetimePickerInput
          id="advance-pay-date"
          label={isPt ? "Data do pagamento" : "Payment date"}
          value={date}
          onChange={setDate}
          showTime
          required
        />
        {isTooFarInFuture && (
          <p className="text-xs font-medium text-destructive" role="alert">
            {isPt
              ? "A data do adiantamento não pode ser mais de 6 horas no futuro."
              : "Advance payment date cannot be more than 6 hours in the future."}
          </p>
        )}

        <CurrencyInput
          id="advance-pay-price"
          label={isPt ? "Valor do adiantamento" : "Advance amount"}
          valueCents={priceCents}
          onChangeCents={(v) => setPriceCents(Math.abs(v))}
          forceIncome
        />

        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="outline" onClick={onClose}>
            {isPt ? "Cancelar" : "Cancel"}
          </Button>
          <Button
            type="submit"
            disabled={pending || !date || priceCents <= 0 || isTooFarInFuture}
          >
            {isPt ? "Confirmar pagamento" : "Confirm advance payment"}
          </Button>
        </div>
      </form>
    </ModalDialog>
  );
}
