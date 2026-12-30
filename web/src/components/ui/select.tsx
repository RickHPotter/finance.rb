import { Check, ChevronDown } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { EntityAvatar } from "@/components/EntityAvatar";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
  avatarName?: string;
  avatarAttachmentId?: number | null;
  swatchColour?: string;
  swatchTextColour?: string;
  indent?: boolean;
  badge?: string;
}

function OptionVisualAdornment({ opt }: { opt: SelectOption }) {
  if (opt.avatarAttachmentId || opt.avatarName) {
    return (
      <EntityAvatar
        name={opt.label}
        avatarName={opt.avatarName}
        avatarAttachmentId={opt.avatarAttachmentId}
        sizeClass="size-4"
        iconClass="h-2.5 w-2.5"
        alt=""
      />
    );
  }
  if (opt.swatchColour) {
    return (
      <span
        className="size-3 shrink-0 rounded-xs border border-black/15"
        style={{ backgroundColor: opt.swatchColour }}
        aria-hidden="true"
      />
    );
  }
  return null;
}

const TRIGGER_BASE_CLASS =
  "flex h-10 w-full cursor-pointer items-center justify-between gap-2 rounded-sm border border-slate-300/90 bg-white px-3 py-2 text-left text-sm text-foreground shadow-xs transition-[border-color,box-shadow,background-color] hover:border-slate-400/90 focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-60 dark:border-slate-700/90 dark:bg-slate-950/60 dark:text-slate-100 dark:hover:border-slate-600 dark:focus-visible:border-sky-400/80 dark:focus-visible:ring-sky-400/25";

const TRIGGER_OPEN_CLASS =
  "border-sky-500/80 ring-2 ring-sky-500/20 dark:border-sky-400/80 dark:ring-sky-400/20";

const MENU_PANEL_CLASS =
  "absolute left-0 z-[70] min-w-full w-max max-w-xs overflow-hidden rounded-md border border-border bg-card p-1.5 text-card-foreground shadow-xl ring-1 ring-black/5 dark:border-slate-700/80 dark:ring-white/5";

const OPTION_ROW_CLASS =
  "flex w-full cursor-pointer items-center gap-2 rounded-sm px-2.5 py-2 text-left text-sm transition-colors hover:bg-accent hover:text-accent-foreground disabled:cursor-not-allowed disabled:opacity-50";

function useDismissableMenu(
  open: boolean,
  onClose: () => void,
  menuRef?: { current: HTMLDivElement | null },
  portal = false,
) {
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;

    const handlePointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (
        containerRef.current &&
        !containerRef.current.contains(target) &&
        (!menuRef?.current || !menuRef.current.contains(target))
      ) {
        onClose();
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };

    const handleScrollOrResize = (event: Event) => {
      if (menuRef?.current && event.target instanceof Node && menuRef.current.contains(event.target)) {
        return;
      }
      onClose();
    };

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    window.addEventListener("finance:close-selects", onClose);
    if (portal) {
      window.addEventListener("scroll", handleScrollOrResize, true);
      window.addEventListener("resize", handleScrollOrResize);
    }
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("finance:close-selects", onClose);
      if (portal) {
        window.removeEventListener("scroll", handleScrollOrResize, true);
        window.removeEventListener("resize", handleScrollOrResize);
      }
    };
  }, [open, onClose, menuRef, portal]);

  return containerRef;
}

function usePortalMenuStyle(
  open: boolean,
  portal: boolean,
  placement: "bottom" | "top",
  containerRef: { current: HTMLDivElement | null },
): CSSProperties | undefined {
  const [style, setStyle] = useState<CSSProperties | undefined>(undefined);

  useEffect(() => {
    if (!open || !portal || !containerRef.current || typeof window === "undefined") {
      setStyle(undefined);
      return;
    }
    const rect = containerRef.current.getBoundingClientRect();
    if (placement === "top") {
      setStyle({
        position: "fixed",
        left: rect.left,
        bottom: Math.max(8, window.innerHeight - rect.top + 4),
        minWidth: rect.width,
        zIndex: 110,
      });
    } else {
      setStyle({
        position: "fixed",
        left: rect.left,
        top: Math.max(8, rect.bottom + 4),
        minWidth: rect.width,
        zIndex: 110,
      });
    }
  }, [open, portal, placement, containerRef]);

  return style;
}

function renderMenuNode(
  content: ReactNode,
  portal: boolean,
  menuRef: { current: HTMLDivElement | null },
  className: string,
  style?: CSSProperties,
) {
  const panel = (
    <div ref={menuRef} className={className} style={style}>
      {content}
    </div>
  );
  return portal && typeof document !== "undefined" ? createPortal(panel, document.body) : panel;
}

function useFilteredOptions(options: SelectOption[], query: string): SelectOption[] {
  return useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((opt) => opt.label.toLowerCase().includes(q));
  }, [options, query]);
}

function focusAdjacentTabbable(
  origin: HTMLElement | null,
  reverse: boolean,
  excludeContainers: Array<HTMLElement | null> = [],
): void {
  if (!origin || typeof document === "undefined") return;
  const selector =
    'a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])';
  const candidates = Array.from(document.querySelectorAll<HTMLElement>(selector)).filter((el) => {
    if (el.tabIndex < 0) return false;
    if (el.hasAttribute("disabled")) return false;
    if ((el as HTMLInputElement).disabled) return false;
    if (el.getAttribute("aria-hidden") === "true") return false;
    if (
      el !== origin &&
      excludeContainers.some((container) => container && container.contains(el))
    ) {
      return false;
    }
    return el.getClientRects().length > 0 || el === origin;
  });
  const idx = candidates.indexOf(origin);
  if (idx === -1) return;
  const target = candidates[reverse ? idx - 1 : idx + 1];
  target?.focus();
}

export interface SelectProps {
  value: string;
  onValueChange: (value: string) => void;
  options: SelectOption[];
  placeholder?: string;
  ariaLabel?: string;
  id?: string;
  className?: string;
  triggerClassName?: string;
  disabled?: boolean;
  searchable?: boolean;
  searchPlaceholder?: string;
  emptyText?: string;
  placement?: "bottom" | "top";
  portal?: boolean;
}

export function Select({
  value,
  onValueChange,
  options,
  placeholder = "Select...",
  ariaLabel,
  id,
  className,
  triggerClassName,
  disabled = false,
  searchable,
  searchPlaceholder = "Search...",
  emptyText = "No options",
  placement = "bottom",
  portal = false,
}: SelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const [userNavigated, setUserNavigated] = useState(false);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const pointerDownRef = useRef(false);
  const suppressFocusOpenRef = useRef(false);
  const containerRef = useDismissableMenu(
    open,
    () => {
      setOpen(false);
      setQuery("");
    },
    menuRef,
    portal,
  );
  const portalStyle = usePortalMenuStyle(open, portal, placement, containerRef);

  const showSearch = searchable ?? options.length > 6;
  const filteredOptions = useFilteredOptions(options, query);
  const selectedOption = options.find((opt) => opt.value === value);

  useEffect(() => {
    if (!open) {
      setUserNavigated(false);
      return;
    }
    setUserNavigated(false);
    if (query.trim() === "" && value !== "") {
      const selectedIdx = filteredOptions.findIndex((opt) => opt.value === value && !opt.disabled);
      if (selectedIdx >= 0) {
        setActiveIndex(selectedIdx);
        return;
      }
    }
    const firstEnabled = filteredOptions.findIndex((opt) => !opt.disabled);
    setActiveIndex(firstEnabled >= 0 ? firstEnabled : 0);
  }, [open, query, value, filteredOptions]);

  const closeAndFocusTrigger = () => {
    setOpen(false);
    setQuery("");
    setUserNavigated(false);
    if (typeof window !== "undefined") {
      window.requestAnimationFrame(() => {
        suppressFocusOpenRef.current = true;
        triggerRef.current?.focus();
        suppressFocusOpenRef.current = false;
      });
    }
  };

  const acceptActiveOnTab = (reverse: boolean) => {
    if (query.trim().length > 0 || userNavigated) {
      const candidate =
        (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
          ? filteredOptions[activeIndex]
          : filteredOptions.find((opt) => !opt.disabled)) ?? null;
      if (candidate) {
        onValueChange(candidate.value);
      }
    }
    setOpen(false);
    setQuery("");
    setUserNavigated(false);
    focusAdjacentTabbable(triggerRef.current, reverse, [containerRef.current, menuRef.current]);
  };

  const moveHighlight = (delta: 1 | -1) => {
    if (filteredOptions.length === 0) return;
    setUserNavigated(true);
    for (let step = 1; step <= filteredOptions.length; step++) {
      const next = (activeIndex + step * delta + filteredOptions.length) % filteredOptions.length;
      if (!filteredOptions[next]?.disabled) {
        setActiveIndex(next);
        break;
      }
    }
  };

  const selectOption = (optValue: string) => {
    onValueChange(optValue);
    closeAndFocusTrigger();
  };

  const toggleOpen = () => {
    if (disabled) return;
    setOpen((prev) => {
      if (prev) setQuery("");
      return !prev;
    });
  };

  return (
    <div ref={containerRef} className={cn("relative", className)}>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-expanded={open}
        aria-haspopup="listbox"
        disabled={disabled}
        onMouseDown={() => {
          pointerDownRef.current = true;
        }}
        onFocus={() => {
          if (pointerDownRef.current) {
            pointerDownRef.current = false;
            return;
          }
          if (suppressFocusOpenRef.current) {
            suppressFocusOpenRef.current = false;
            return;
          }
          if (!disabled && !open) {
            setOpen(true);
          }
        }}
        onClick={toggleOpen}
        onKeyDown={(e) => {
          if (!open || showSearch) return;
          if (e.key === "ArrowDown") {
            e.preventDefault();
            moveHighlight(1);
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            moveHighlight(-1);
          } else if (e.key === "Enter") {
            e.preventDefault();
            const candidate =
              (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
                ? filteredOptions[activeIndex]
                : filteredOptions.find((opt) => !opt.disabled)) ?? null;
            if (candidate) {
              selectOption(candidate.value);
            }
          } else if (e.key === "Tab") {
            e.preventDefault();
            acceptActiveOnTab(e.shiftKey);
          }
        }}
        className={cn(TRIGGER_BASE_CLASS, open && TRIGGER_OPEN_CLASS, triggerClassName)}
      >
        <span className={cn("truncate", !selectedOption && "text-muted-foreground")}>
          {selectedOption ? selectedOption.label : placeholder}
        </span>
        <ChevronDown
          className={cn(
            "h-4 w-4 shrink-0 text-muted-foreground transition-transform duration-150",
            open && "rotate-180",
          )}
        />
      </button>

      {open &&
        renderMenuNode(
          <>
            {showSearch && (
              <div className="p-1">
                <Input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      moveHighlight(1);
                    } else if (e.key === "ArrowUp") {
                      e.preventDefault();
                      moveHighlight(-1);
                    } else if (e.key === "Enter") {
                      e.preventDefault();
                      const candidate =
                        (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
                          ? filteredOptions[activeIndex]
                          : filteredOptions.find((opt) => !opt.disabled)) ?? null;
                      if (candidate) {
                        selectOption(candidate.value);
                      }
                    } else if (e.key === "Escape") {
                      e.preventDefault();
                      e.stopPropagation();
                      closeAndFocusTrigger();
                    } else if (e.key === "Tab") {
                      e.preventDefault();
                      acceptActiveOnTab(e.shiftKey);
                    }
                  }}
                  placeholder={searchPlaceholder}
                  className="h-8 text-xs"
                  autoFocus
                />
              </div>
            )}
            <div role="listbox" aria-label={ariaLabel} className="max-h-60 overflow-y-auto py-0.5">
              {filteredOptions.length === 0 ? (
                <div className="px-2.5 py-2 text-xs text-muted-foreground">{emptyText}</div>
              ) : (
                filteredOptions.map((opt, idx) => {
                  const selected = opt.value === value;
                  const keyboardHighlighted = idx === activeIndex && !opt.disabled;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      role="option"
                      tabIndex={-1}
                      aria-selected={selected}
                      disabled={opt.disabled}
                      onClick={() => selectOption(opt.value)}
                      className={cn(
                        OPTION_ROW_CLASS,
                        opt.indent && "pl-5",
                        keyboardHighlighted && "bg-accent text-accent-foreground",
                        selected && "bg-sky-500/12 font-medium text-sky-700 dark:bg-sky-500/15 dark:text-sky-300",
                      )}
                    >
                      <Check
                        className={cn(
                          "h-3.5 w-3.5 shrink-0 text-primary",
                          selected ? "opacity-100" : "opacity-0",
                        )}
                      />
                      <OptionVisualAdornment opt={opt} />
                      <span className="truncate">{opt.label}</span>
                      {opt.badge && (
                        <span className="ml-auto shrink-0 rounded border border-sky-500/40 bg-sky-500/10 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-sky-700 dark:text-sky-300">
                          {opt.badge}
                        </span>
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </>,
          portal,
          menuRef,
          portal
            ? "fixed z-[110] w-max max-w-xs overflow-hidden rounded-md border border-border bg-card p-1.5 text-card-foreground shadow-xl ring-1 ring-black/5 dark:border-slate-700/80 dark:ring-white/5"
            : cn(MENU_PANEL_CLASS, placement === "top" ? "bottom-full mb-1" : "top-full mt-1"),
          portalStyle,
        )}
    </div>
  );
}

export interface MultiSelectProps {
  values: string[];
  onValuesChange: (values: string[]) => void;
  options: SelectOption[];
  placeholder?: string;
  ariaLabel?: string;
  id?: string;
  className?: string;
  triggerClassName?: string;
  disabled?: boolean;
  searchable?: boolean;
  searchPlaceholder?: string;
  emptyText?: string;
  selectAllLabel?: string;
  selectedCountLabel?: (count: number) => string;
  placement?: "bottom" | "top";
}

export function MultiSelect({
  values,
  onValuesChange,
  options,
  placeholder = "Select...",
  ariaLabel,
  id,
  className,
  triggerClassName,
  disabled = false,
  searchable,
  searchPlaceholder = "Search...",
  emptyText = "No options",
  selectAllLabel = "Select all",
  selectedCountLabel,
  placement = "bottom",
}: MultiSelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const [userNavigated, setUserNavigated] = useState(false);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const pointerDownRef = useRef(false);
  const suppressFocusOpenRef = useRef(false);
  const containerRef = useDismissableMenu(open, () => {
    setOpen(false);
    setQuery("");
  });

  const showSearch = searchable ?? options.length > 6;
  const filteredOptions = useFilteredOptions(options, query);
  const selectedSet = useMemo(() => new Set(values), [values]);
  const enabledOptions = options.filter((opt) => !opt.disabled);
  const allSelected =
    enabledOptions.length > 0 && enabledOptions.every((opt) => selectedSet.has(opt.value));

  useEffect(() => {
    if (!open) {
      setUserNavigated(false);
      return;
    }
    setUserNavigated(false);
    const firstEnabled = filteredOptions.findIndex((opt) => !opt.disabled);
    setActiveIndex(firstEnabled >= 0 ? firstEnabled : 0);
  }, [open, query, filteredOptions]);

  const closeAndFocusTrigger = () => {
    setOpen(false);
    setQuery("");
    setUserNavigated(false);
    if (typeof window !== "undefined") {
      window.requestAnimationFrame(() => {
        suppressFocusOpenRef.current = true;
        triggerRef.current?.focus();
        suppressFocusOpenRef.current = false;
      });
    }
  };

  const acceptActiveOnTab = (reverse: boolean) => {
    if (query.trim().length > 0 || userNavigated) {
      const candidate =
        (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
          ? filteredOptions[activeIndex]
          : filteredOptions.find((opt) => !opt.disabled)) ?? null;
      if (candidate && !selectedSet.has(candidate.value)) {
        toggleValue(candidate.value);
      }
    }
    setOpen(false);
    setQuery("");
    setUserNavigated(false);
    focusAdjacentTabbable(triggerRef.current, reverse, [containerRef.current]);
  };

  const moveHighlight = (delta: 1 | -1) => {
    if (filteredOptions.length === 0) return;
    setUserNavigated(true);
    for (let step = 1; step <= filteredOptions.length; step++) {
      const next = (activeIndex + step * delta + filteredOptions.length) % filteredOptions.length;
      if (!filteredOptions[next]?.disabled) {
        setActiveIndex(next);
        break;
      }
    }
  };

  const selectedLabels = useMemo(
    () => options.filter((opt) => selectedSet.has(opt.value)).map((opt) => opt.label),
    [options, selectedSet],
  );

  const displayText =
    selectedLabels.length === 0
      ? placeholder
      : selectedLabels.length === 1
        ? selectedLabels[0]
        : selectedCountLabel
          ? selectedCountLabel(selectedLabels.length)
          : selectedLabels.length <= 2
            ? selectedLabels.join(", ")
            : `${selectedLabels.length} selected`;

  const toggleValue = (val: string) => {
    const next = new Set(values);
    if (next.has(val)) {
      next.delete(val);
    } else {
      next.add(val);
    }
    const ordered = options
      .map((o) => o.value)
      .filter((optVal) => next.has(optVal));
    onValuesChange(ordered);
  };

  const toggleAll = () => {
    if (allSelected) {
      onValuesChange([]);
    } else {
      onValuesChange(enabledOptions.map((opt) => opt.value));
    }
  };

  return (
    <div ref={containerRef} className={cn("relative", className)}>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-expanded={open}
        aria-haspopup="listbox"
        disabled={disabled}
        onMouseDown={() => {
          pointerDownRef.current = true;
        }}
        onFocus={() => {
          if (pointerDownRef.current) {
            pointerDownRef.current = false;
            return;
          }
          if (suppressFocusOpenRef.current) {
            suppressFocusOpenRef.current = false;
            return;
          }
          if (!disabled && !open) {
            setOpen(true);
          }
        }}
        onClick={() => {
          if (disabled) return;
          setOpen((prev) => {
            if (prev) setQuery("");
            return !prev;
          });
        }}
        onKeyDown={(e) => {
          if (!open || showSearch) return;
          if (e.key === "ArrowDown") {
            e.preventDefault();
            moveHighlight(1);
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            moveHighlight(-1);
          } else if (e.key === "Enter") {
            e.preventDefault();
            const candidate =
              (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
                ? filteredOptions[activeIndex]
                : filteredOptions.find((opt) => !opt.disabled)) ?? null;
            if (candidate) {
              toggleValue(candidate.value);
            }
          } else if (e.key === "Tab") {
            e.preventDefault();
            acceptActiveOnTab(e.shiftKey);
          }
        }}
        className={cn(TRIGGER_BASE_CLASS, open && TRIGGER_OPEN_CLASS, triggerClassName)}
      >
        <span className={cn("truncate", selectedLabels.length === 0 && "text-muted-foreground")}>
          {displayText}
        </span>
        <ChevronDown
          className={cn(
            "h-4 w-4 shrink-0 text-muted-foreground transition-transform duration-150",
            open && "rotate-180",
          )}
        />
      </button>

      {open && (
        <div
          className={cn(
            MENU_PANEL_CLASS,
            placement === "top" ? "bottom-full mb-1" : "top-full mt-1",
          )}
        >
          {showSearch && (
            <div className="p-1">
              <Input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    moveHighlight(1);
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    moveHighlight(-1);
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    const candidate =
                      (filteredOptions[activeIndex] && !filteredOptions[activeIndex].disabled
                        ? filteredOptions[activeIndex]
                        : filteredOptions.find((opt) => !opt.disabled)) ?? null;
                    if (candidate) {
                      toggleValue(candidate.value);
                    }
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    e.stopPropagation();
                    closeAndFocusTrigger();
                  } else if (e.key === "Tab") {
                    e.preventDefault();
                    acceptActiveOnTab(e.shiftKey);
                  }
                }}
                placeholder={searchPlaceholder}
                className="h-8 text-xs"
                autoFocus
              />
            </div>
          )}
          <div
            role="listbox"
            aria-multiselectable="true"
            aria-label={ariaLabel}
            className="max-h-60 overflow-y-auto py-0.5"
          >
            {enabledOptions.length > 1 && !query.trim() && (
              <button
                type="button"
                tabIndex={-1}
                onClick={toggleAll}
                className={cn(
                  OPTION_ROW_CLASS,
                  "mb-0.5 border-b border-border/60 font-medium text-muted-foreground",
                )}
              >
                <span
                  className={cn(
                    "flex size-4 shrink-0 items-center justify-center rounded-[4px] border border-border transition-colors",
                    allSelected ? "border-primary bg-primary text-primary-foreground" : "bg-background",
                  )}
                >
                  {allSelected && <Check className="h-3 w-3" />}
                </span>
                <span className="truncate">{selectAllLabel}</span>
              </button>
            )}
            {filteredOptions.length === 0 ? (
              <div className="px-2.5 py-2 text-xs text-muted-foreground">{emptyText}</div>
            ) : (
              filteredOptions.map((opt, idx) => {
                const selected = selectedSet.has(opt.value);
                const keyboardHighlighted = idx === activeIndex && !opt.disabled;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    role="option"
                    tabIndex={-1}
                    aria-selected={selected}
                    disabled={opt.disabled}
                    onClick={() => toggleValue(opt.value)}
                    className={cn(
                      OPTION_ROW_CLASS,
                      opt.indent && "pl-5",
                      keyboardHighlighted && "bg-accent text-accent-foreground",
                      selected && "bg-sky-500/12 font-medium text-sky-700 dark:bg-sky-500/15 dark:text-sky-300",
                    )}
                  >
                    <span
                      className={cn(
                        "flex size-4 shrink-0 items-center justify-center rounded-[4px] border border-border transition-colors",
                        selected ? "border-primary bg-primary text-primary-foreground" : "bg-background",
                      )}
                    >
                      {selected && <Check className="h-3 w-3" />}
                    </span>
                    <OptionVisualAdornment opt={opt} />
                    <span className="truncate">{opt.label}</span>
                  </button>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
