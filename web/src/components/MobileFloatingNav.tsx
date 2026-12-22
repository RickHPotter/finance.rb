import { Link } from "@tanstack/react-router";
import { ArrowDown, ArrowUp, Paperclip, Plus } from "lucide-react";
import { useState } from "react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

export function MobileFloatingNav({ onCreate }: { onCreate: () => void }) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const [menuOpen, setMenuOpen] = useState(false);

  const scrollTo = (top: number) => {
    window.scrollTo?.({ top, behavior: "smooth" });
  };

  return (
    <div className="md:hidden">
      {menuOpen && (
        <div
          className="fixed inset-0 z-40"
          aria-hidden="true"
          onClick={() => setMenuOpen(false)}
        />
      )}

      <div
        className="fixed right-[max(0.75rem,env(safe-area-inset-right))] bottom-[calc(env(safe-area-inset-bottom)+1rem)] z-50 flex flex-col items-center gap-2.5"
      >
        <button
          type="button"
          aria-label={t.scrollBottomLabel}
          title={t.scrollBottomLabel}
          onClick={() => scrollTo(document.documentElement?.scrollHeight ?? 2000)}
          className="flex h-10 w-10 items-center justify-center rounded-full bg-gray-300/95 text-black shadow-lg active:scale-95"
        >
          <ArrowDown className="h-4 w-4" />
        </button>

        <button
          type="button"
          aria-label={t.scrollTopLabel}
          title={t.scrollTopLabel}
          onClick={() => scrollTo(0)}
          className="flex h-10 w-10 items-center justify-center rounded-full bg-gray-300/95 text-black shadow-lg active:scale-95"
        >
          <ArrowUp className="h-4 w-4" />
        </button>

        <div className="relative">
          {menuOpen && (
            <div
              role="menu"
              className="absolute right-0 bottom-full mb-2 w-60 overflow-hidden rounded-xl border border-slate-200 bg-white p-1 shadow-xl dark:border-slate-700 dark:bg-slate-900"
            >
              <Link
                to="/fiscal-imports/new"
                role="menuitem"
                onClick={() => setMenuOpen(false)}
                className="flex w-full items-center rounded-lg px-3 py-2.5 text-left text-sm font-medium text-slate-700 hover:bg-slate-100 dark:text-slate-200 dark:hover:bg-slate-800"
              >
                {t.fiscalImportAction}
              </Link>
              <Link
                to="/fiscal-imports"
                role="menuitem"
                onClick={() => setMenuOpen(false)}
                className="flex w-full items-center rounded-lg px-3 py-2.5 text-left text-sm font-medium text-slate-700 hover:bg-slate-100 dark:text-slate-200 dark:hover:bg-slate-800"
              >
                {t.savedDraftsAction}
              </Link>
            </div>
          )}

          <button
            type="button"
            aria-label={t.attachmentsMenuLabel}
            aria-expanded={menuOpen}
            aria-haspopup="menu"
            onClick={() => setMenuOpen((prev) => !prev)}
            className="relative flex h-13 w-13 items-center justify-center rounded-full border border-slate-300 bg-white text-slate-900 shadow-lg transition-transform hover:bg-slate-50 active:scale-95 dark:border-slate-600 dark:bg-slate-100 dark:text-slate-900"
          >
            <Paperclip className="h-5 w-5" />
          </button>
        </div>

        <button
          type="button"
          aria-label={t.newTransaction}
          onClick={onCreate}
          className="flex h-13 w-13 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-lg transition-transform hover:bg-primary/90 active:scale-95"
        >
          <Plus className="h-6 w-6" />
        </button>
      </div>
    </div>
  );
}
