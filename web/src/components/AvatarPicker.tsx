import { useEffect, useRef, useState } from "react";
import { AVATAR_TABS, DEFAULT_AVATAR } from "@/lib/avatars";
import { useAuth } from "@/lib/auth-context";
import { cn } from "@/lib/utils";

export function AvatarPicker({
  value,
  onChange,
  disabled = false,
}: {
  value: string;
  onChange: (next: string) => void;
  disabled?: boolean;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const effectiveValue = value.trim() || DEFAULT_AVATAR;
  const initialTab = effectiveValue.split("/")[0];
  const resolvedInitialTab = AVATAR_TABS.some((tab) => tab.key === initialTab)
    ? initialTab
    : AVATAR_TABS[0].key;

  const [open, setOpen] = useState(false);
  const [activeTab, setActiveTab] = useState(resolvedInitialTab);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const nextTab = effectiveValue.split("/")[0];
    if (AVATAR_TABS.some((tab) => tab.key === nextTab)) {
      setActiveTab(nextTab);
    }
  }, [effectiveValue]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const currentTab = AVATAR_TABS.find((t) => t.key === activeTab) ?? AVATAR_TABS[0];

  return (
    <div ref={containerRef} className="relative flex flex-col items-center">
      <button
        type="button"
        disabled={disabled}
        aria-expanded={open}
        aria-label={isPt ? "Escolher avatar" : "Choose avatar"}
        onClick={() => !disabled && setOpen((prev) => !prev)}
        className="group flex size-22 cursor-pointer flex-col items-center justify-center rounded-xl border border-border bg-muted/20 p-1.5 shadow-xs transition-all hover:border-sky-500/70 hover:ring-2 hover:ring-sky-500/20 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/40 disabled:cursor-not-allowed disabled:opacity-50 dark:border-slate-700 dark:bg-slate-950/60"
      >
        <img
          src={`/avatars/${effectiveValue}`}
          alt={isPt ? "Avatar selecionado" : "Selected avatar"}
          className="size-16 rounded-lg object-contain transition-transform group-hover:scale-105"
        />
      </button>
      <span className="mt-1.5 text-xs font-medium text-muted-foreground">
        {isPt ? "Clique para escolher o avatar" : "Click to choose avatar"}
      </span>

      {open && (
        <div
          role="dialog"
          aria-label={isPt ? "Seletor de avatar" : "Avatar picker"}
          className="absolute top-full z-[70] mt-2 w-[min(92vw,42rem)] overflow-hidden rounded-xl border border-border bg-card shadow-2xl ring-1 ring-black/5 dark:border-slate-700 dark:ring-white/5"
        >
          <div className="flex overflow-x-auto border-b border-border/80 bg-muted/30">
            {AVATAR_TABS.map((tab) => {
              const selected = tab.key === currentTab.key;
              return (
                <button
                  key={tab.key}
                  type="button"
                  onClick={() => setActiveTab(tab.key)}
                  className={cn(
                    "flex-1 cursor-pointer whitespace-nowrap border-b-2 px-3 py-2.5 text-center text-xs font-semibold transition-colors",
                    selected
                      ? "border-sky-500 bg-card text-foreground"
                      : "border-transparent text-muted-foreground hover:text-foreground",
                  )}
                >
                  {isPt ? tab.labelPt : tab.labelEn}
                </button>
              );
            })}
          </div>

          <div className="max-h-72 overflow-y-auto p-3">
            <div className="grid grid-cols-[repeat(auto-fill,minmax(2.75rem,1fr))] gap-2">
              {currentTab.files.map((filename) => {
                const avatarPath = `${currentTab.key}/${filename}`;
                const isSelected = effectiveValue === avatarPath;
                return (
                  <button
                    key={avatarPath}
                    type="button"
                    aria-label={avatarPath}
                    onClick={() => {
                      onChange(avatarPath);
                      setOpen(false);
                    }}
                    className={cn(
                      "flex size-11 cursor-pointer items-center justify-center rounded-lg border p-1 transition-all hover:scale-110 hover:border-sky-500",
                      isSelected
                        ? "border-sky-500 bg-sky-500/15 ring-2 ring-sky-500/30"
                        : "border-border/70 bg-background/70",
                    )}
                  >
                    <img
                      src={`/avatars/${avatarPath}`}
                      alt={filename}
                      className="h-full w-full object-contain"
                    />
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
