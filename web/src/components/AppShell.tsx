import { useEffect, type ReactNode } from "react";
import { AppFooter } from "@/components/AppFooter";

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
        if (
          key === "escape" &&
          !document.querySelector('[data-quick-jump-active="true"]')
        ) {
          activeEl?.blur();
        }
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
      <main className="mx-auto flex w-full max-w-[1420px] flex-1 flex-col pt-4 pb-4 antialiased md:pt-5">
        {navSlot && (
          <div id="tabs" className="mb-4 flex shrink-0 justify-center px-2">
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
    </div>
  );
}
