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
      <button
        type="button"
        aria-label={t.scrollBottomLabel}
        title={t.scrollBottomLabel}
        onClick={() => scrollTo(document.documentElement?.scrollHeight ?? 2000)}
        className="fixed right-3 bottom-52 z-50 flex h-11 w-11 items-center justify-center rounded-full bg-gray-300/95 text-black shadow-lg"
      >
        <ArrowDown className="h-5 w-5" />
      </button>

      <div className="fixed right-3 bottom-20 z-50">
        {menuOpen && (
          <div
            role="menu"
            className="absolute right-0 bottom-full mb-2 w-60 overflow-hidden rounded-xl border border-slate-200 bg-white p-1 shadow-xl dark:border-slate-700 dark:bg-slate-900"
          >
            <Link
              to="/fiscal-imports"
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
          className="relative flex h-14 w-14 items-center justify-center rounded-full bg-sky-700 text-white shadow-lg transition-transform active:scale-95"
        >
          <Paperclip className="h-5 w-5" />
        </button>
      </div>

      <button
        type="button"
        aria-label={t.newTransaction}
        onClick={onCreate}
        className="fixed right-3 bottom-4 z-50 flex h-14 w-14 items-center justify-center rounded-full bg-blue-600 text-white shadow-lg transition-transform active:scale-95"
      >
        <Plus className="h-6 w-6" />
      </button>

      <button
        type="button"
        aria-label={t.scrollTopLabel}
        title={t.scrollTopLabel}
        onClick={() => scrollTo(0)}
        className="fixed right-3 bottom-36 z-50 flex h-11 w-11 items-center justify-center rounded-full bg-gray-300/95 text-black shadow-lg"
      >
        <ArrowUp className="h-5 w-5" />
      </button>
    </div>
  );
}
