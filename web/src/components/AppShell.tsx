import { Link, useNavigate } from "@tanstack/react-router";
import { Heart, LogIn, LogOut } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { AppFooter } from "@/components/AppFooter";
import { CalculatorWidget } from "@/components/CalculatorWidget";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";

export function PageCard({ children }: { children: ReactNode }) {
  return (
    <div className="relative mx-1 flex min-h-0 flex-1 flex-col break-words rounded-lg border border-transparent bg-white text-slate-950 shadow-md shadow-red-50/10 dark:border-slate-800 dark:bg-black dark:text-slate-100 dark:shadow-slate-950">
      <div
        id="page_bookmark_slot"
        className="pointer-events-none absolute -top-8 right-2 z-30 flex justify-end"
      />
      <div className="flex min-h-0 flex-1 flex-col p-2 md:p-3 lg:p-4">
        {children}
      </div>
    </div>
  );
}

export function AppShell({
  isAuthScreen,
  navSlot,
  children,
}: {
  isAuthScreen: boolean;
  navSlot?: ReactNode;
  children: ReactNode;
}) {
  const { isAuthenticated, me, locale, logout } = useAuth();
  const navigate = useNavigate();
  const t = getTranslations(locale);

  useEffect(() => {
    const handleKeyUp = (e: KeyboardEvent) => {
      if (!e.key) return;
      const activeEl = document.activeElement as HTMLElement | null;
      const tag = activeEl?.tagName ?? "";
      const key = e.key.toLowerCase();
      const inInput =
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        Boolean(activeEl?.isContentEditable);

      if (inInput) {
        if (key === "escape") activeEl?.blur();
        return;
      }

      if (key === "f") {
        e.preventDefault();
        document.getElementById("search_term")?.focus();
        return;
      }

      if (key === "p") {
        e.preventDefault();
        const tabsEl = document.getElementById("tabs");
        if (tabsEl && typeof tabsEl.scrollIntoView === "function") {
          tabsEl.scrollIntoView({ behavior: "smooth", block: "center" });
        } else {
          window.scrollTo({ top: 0, behavior: "smooth" });
        }
        return;
      }

      if (key === "n") {
        e.preventDefault();
        const isCashIndex = document.querySelector(".cash_transaction_description");
        if (!isCashIndex) {
          window.scrollTo({
            top: document.documentElement.scrollHeight,
            behavior: "smooth",
          });
          return;
        }
        const paidRows = Array.from(
          document.querySelectorAll<HTMLElement>("[data-tx-row][data-paid='true']"),
        );
        const lastPaid = paidRows.at(-1);
        if (!lastPaid) return;
        const descEl = lastPaid.querySelector(".cash_transaction_description");
        if (typeof lastPaid.scrollIntoView === "function") {
          lastPaid.scrollIntoView({ behavior: "smooth", block: "center" });
        }
        descEl?.classList.add("animate-bounce");
        window.setTimeout(() => descEl?.classList.remove("animate-bounce"), 3000);
      }
    };

    document.addEventListener("keyup", handleKeyUp);
    return () => document.removeEventListener("keyup", handleKeyUp);
  }, []);

  if (isAuthScreen) {
    return (
      <div className="min-h-screen bg-black text-white antialiased">
        {children}
      </div>
    );
  }

  return (
    <div className="flex min-h-screen flex-col bg-linear-to-r from-gray-600 via-gray-900 to-gray-900 text-white antialiased">
      {/* Desktop sticky corner pills mirroring Views::Layouts::Application */}
      {isAuthenticated && me?.active_context && (
        <div
          id="desktop_context_info"
          className="pointer-events-none fixed top-4 left-4 z-40 hidden items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-3 py-1.5 text-xs text-gray-400 shadow-md backdrop-blur-xs md:flex"
        >
          <span className="text-[11px] uppercase text-gray-500">
            {t.contextShortLabel}:
          </span>
          <span className="font-semibold text-slate-200">
            {me.active_context.name}
          </span>
        </div>
      )}

      <div
        id="desktop_logout"
        className="fixed top-4 right-4 z-40 hidden items-center md:flex"
      >
        {isAuthenticated ? (
          <button
            type="button"
            onClick={() => {
              logout();
              void navigate({ to: "/login" });
            }}
            className="flex items-center gap-2 rounded-full border border-slate-700/80 bg-slate-900/80 px-3 py-1.5 text-sm text-white shadow-md backdrop-blur-xs transition-colors hover:bg-gray-700/80"
          >
            <span>{t.signOut}</span>
            <LogOut className="h-4 w-4" />
          </button>
        ) : (
          <Link
            to="/login"
            className="flex items-center gap-2 rounded-full border border-slate-700/80 bg-slate-900/80 px-3 py-1.5 text-sm text-white shadow-md backdrop-blur-xs transition-colors hover:bg-gray-700/80"
          >
            <span>{t.signIn}</span>
            <LogIn className="h-4 w-4" />
          </Link>
        )}
      </div>

      <div
        id="desktop_donate"
        className="fixed bottom-4 left-4 z-40 hidden items-center md:flex"
      >
        <Link
          to="/donate"
          className="flex items-center gap-2 rounded-full border border-slate-700/80 bg-slate-900/80 px-3 py-1.5 text-sm text-white shadow-md backdrop-blur-xs transition-colors hover:bg-gray-700/80"
        >
          <span>{t.donateLabel}</span>
          <Heart className="h-4 w-4 text-rose-400" />
        </Link>
      </div>

      <main className="mx-auto flex w-full max-w-[1420px] flex-1 flex-col pt-4 antialiased md:pt-6">
        {navSlot && (
          <div id="tabs" className="mb-5 flex shrink-0 justify-center px-2">
            {navSlot}
          </div>
        )}
        <PageCard>
          <div className="flex min-h-0 flex-1 flex-col text-black dark:text-slate-100">
            {children}
          </div>
        </PageCard>
      </main>

      <AppFooter />
      {isAuthenticated && <CalculatorWidget />}
    </div>
  );
}
