import { Link, useNavigate } from "@tanstack/react-router";
import { Bell, BookOpen, Heart, LogIn, LogOut, RefreshCw } from "lucide-react";
import { CalculatorWidget } from "@/components/CalculatorWidget";
import {
  isTauriDesktop,
  triggerDesktopUpdateCheck,
} from "@/components/DesktopUpdateController";
import { useAuth } from "@/lib/auth-context";
import { getTranslations, type Locale } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";

const DOCS_URL = "https://rickhpotter.github.io/30fev_docs.ts/";

function FlagBrIcon() {
  return (
    <svg viewBox="0 0 24 16" className="h-3.5 w-5 rounded-[2px]" aria-hidden="true">
      <rect width="24" height="16" fill="#009c3b" />
      <polygon points="12,2 22,8 12,14 2,8" fill="#ffdf00" />
      <circle cx="12" cy="8" r="3.2" fill="#002776" />
    </svg>
  );
}

function FlagUsIcon() {
  return (
    <svg viewBox="0 0 24 16" className="h-3.5 w-5 rounded-[2px]" aria-hidden="true">
      <rect width="24" height="16" fill="#b22234" />
      <rect y="2.5" width="24" height="2" fill="#ffffff" />
      <rect y="6.5" width="24" height="2" fill="#ffffff" />
      <rect y="10.5" width="24" height="2" fill="#ffffff" />
      <rect width="10" height="8.5" fill="#3c3b6e" />
    </svg>
  );
}

export function LocaleButtons() {
  const { locale, setAppLocale } = useAuth();

  const renderBtn = (target: Locale, label: string, flag: "br" | "us") => {
    const active = locale === target;
    return (
      <button
        type="button"
        aria-pressed={active}
        onClick={() => void setAppLocale(target)}
        className={`inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs text-white transition-colors hover:bg-gray-600 ${
          active ? "bg-slate-700/80 font-semibold" : ""
        }`}
      >
        {flag === "br" ? <FlagBrIcon /> : <FlagUsIcon />}
        <span>{label}</span>
      </button>
    );
  };

  return (
    <div className="flex items-center gap-2">
      {renderBtn("pt-BR", "PT-BR", "br")}
      {renderBtn("en", "EN", "us")}
    </div>
  );
}

export function AppFooter() {
  const { isAuthenticated, me, locale, isDark, toggleTheme, logout } = useAuth();
  const { pushToast, notifySuccess } = useNotifications();
  const navigate = useNavigate();
  const t = getTranslations(locale);

  const handlePushSubscribe = async () => {
    if (typeof window === "undefined" || !("Notification" in window)) {
      pushToast("info", t.pushUnsupportedNotice);
      return;
    }
    const perm = await window.Notification.requestPermission();
    if (perm === "granted") {
      notifySuccess(t.pushSubscribedNotice);
    } else {
      pushToast("info", t.pushUnsupportedNotice);
    }
  };

  const themeSwitcher = (id: string, compact = false) => (
    <button
      id={id}
      type="button"
      title={t.switchThemeTitle}
      aria-pressed={isDark}
      onClick={() => void toggleTheme()}
      className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-slate-300 bg-white px-2.5 text-xs font-semibold text-slate-700 shadow-sm transition-colors hover:border-sky-400 hover:text-sky-700 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-sky-500 dark:hover:text-sky-300 ${
        compact ? "h-7 py-0.5" : "min-h-9 py-1"
      }`}
    >
      <span aria-hidden="true">◐</span>
      <span>{isDark ? t.themeDark : t.themeLight}</span>
    </button>
  );

  return (
    <>
      {/* Mobile footer */}
      <footer className="mx-auto block w-full max-w-[1420px] px-2 pt-1 pb-[calc(env(safe-area-inset-bottom)+4.5rem)] antialiased md:hidden">
        <div className="flex w-full items-center justify-between px-4 py-1 text-sm text-white">
          <Link to="/donate" className="flex items-center gap-2 p-1.5 hover:text-slate-200">
            <span>{t.donateLabel}</span>
            <Heart className="h-4 w-4 text-rose-400" />
          </Link>
          {isAuthenticated && (
            <button
              type="button"
              onClick={() => {
                logout();
                void navigate({ to: "/login" });
              }}
              className="flex items-center gap-2 p-1.5 hover:text-slate-200"
            >
              <span>{t.signOut}</span>
              <LogOut className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="flex items-center justify-center py-1">
          {themeSwitcher("theme_toggle_mobile")}
        </div>

        <div className="flex items-center justify-center py-1">
          <LocaleButtons />
        </div>

        {me?.active_context && (
          <div className="flex items-center justify-center gap-1.5 py-1 text-xs text-gray-400">
            <span className="text-[11px] uppercase text-gray-500">
              {t.contextShortLabel}:
            </span>
            <span className="font-semibold text-slate-200">
              {me.active_context.name}
            </span>
          </div>
        )}

        <button
          type="button"
          onClick={() => void handlePushSubscribe()}
          className="mx-auto mb-1 flex pt-3 text-xs text-slate-300 hover:text-white"
          aria-label="Enable push notifications"
        >
          🔔
        </button>

        <div className="mb-1 flex justify-center">
          <a
            className="flex items-center text-sm text-gray-400 hover:text-gray-200"
            href={DOCS_URL}
            target="_blank"
            rel="noreferrer"
          >
            {t.docsLabel}
          </a>
        </div>
      </footer>

      {/* Desktop sticky footer bar */}
      <footer className="sticky bottom-0 z-40 hidden w-full border-t border-slate-700/70 bg-slate-950/90 backdrop-blur-md antialiased md:block">
        <div className="mx-auto flex w-full max-w-[1420px] flex-wrap items-center justify-between gap-1.5 px-3 py-1">
          <div className="flex items-center gap-1.5">
            {isAuthenticated && me?.active_context && (
              <div
                id="desktop_context_info"
                className="flex h-7 items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-2.5 text-xs text-gray-400"
              >
                <span className="text-[11px] uppercase text-gray-500">
                  {t.contextShortLabel}:
                </span>
                <span className="font-semibold text-slate-200">
                  {me.active_context.name}
                </span>
              </div>
            )}
            {themeSwitcher("theme_toggle", true)}
            <button
              type="button"
              onClick={() => void handlePushSubscribe()}
              className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-slate-700/80 bg-slate-900/80 text-slate-300 transition-colors hover:bg-slate-800 hover:text-white"
              aria-label="Enable push notifications"
              title="Enable push notifications"
            >
              <Bell className="h-3.5 w-3.5" />
            </button>
            {isTauriDesktop() && (
              <button
                type="button"
                onClick={triggerDesktopUpdateCheck}
                className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-slate-700/80 bg-slate-900/80 text-slate-300 transition-colors hover:bg-slate-800 hover:text-white"
                aria-label={t.desktopUpdateCheckAction}
                title={t.desktopUpdateCheckAction}
              >
                <RefreshCw className="h-3.5 w-3.5" />
              </button>
            )}
          </div>

          <div className="flex items-center gap-1.5">
            <Link
              id="desktop_donate"
              to="/donate"
              className="inline-flex h-7 items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-2.5 text-xs font-medium text-white transition-colors hover:bg-slate-800"
            >
              <Heart className="h-3.5 w-3.5 text-rose-400" />
              <span>{t.donateLabel}</span>
            </Link>
            <a
              className="inline-flex h-7 items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-2.5 text-xs font-medium text-slate-300 transition-colors hover:bg-slate-800 hover:text-white"
              href={DOCS_URL}
              target="_blank"
              rel="noreferrer"
            >
              <BookOpen className="h-3.5 w-3.5" />
              <span>{t.docsLabel}</span>
            </a>
            <LocaleButtons />
          </div>

          <div className="flex items-center gap-1.5">
            {isAuthenticated && <CalculatorWidget inline />}
            <div id="desktop_logout" className="flex items-center">
              {isAuthenticated ? (
                <button
                  type="button"
                  onClick={() => {
                    logout();
                    void navigate({ to: "/login" });
                  }}
                  className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-2.5 text-xs font-medium text-white transition-colors hover:bg-slate-800"
                >
                  <span>{t.signOut}</span>
                  <LogOut className="h-3.5 w-3.5" />
                </button>
              ) : (
                <Link
                  to="/login"
                  className="inline-flex h-7 items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/80 px-2.5 text-xs font-medium text-white transition-colors hover:bg-slate-800"
                >
                  <span>{t.signIn}</span>
                  <LogIn className="h-3.5 w-3.5" />
                </Link>
              )}
            </div>
          </div>
        </div>
      </footer>
    </>
  );
}
