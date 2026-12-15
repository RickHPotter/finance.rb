import { Link, useNavigate } from "@tanstack/react-router";
import { Heart, LogOut } from "lucide-react";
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
        className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1.5 text-sm text-white transition-colors hover:bg-gray-600 ${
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

  const themeSwitcher = (id: string) => (
    <button
      id={id}
      type="button"
      title={t.switchThemeTitle}
      aria-pressed={isDark}
      onClick={() => void toggleTheme()}
      className="inline-flex min-h-10 items-center gap-1.5 rounded-full border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 shadow-sm transition-colors hover:border-sky-400 hover:text-sky-700 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:border-sky-500 dark:hover:text-sky-300"
    >
      <span aria-hidden="true">◐</span>
      <span>{isDark ? t.themeDark : t.themeLight}</span>
    </button>
  );

  return (
    <footer className="mx-auto w-full max-w-[1420px] px-2 pt-2 pb-6 antialiased">
      {/* Mobile footer */}
      <div className="block md:hidden">
        <div className="flex w-full items-center justify-between px-4 py-2 text-sm text-white">
          <Link to="/donate" className="flex items-center gap-2 p-2 hover:text-slate-200">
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
              className="flex items-center gap-2 p-2 hover:text-slate-200"
            >
              <span>{t.signOut}</span>
              <LogOut className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="flex items-center justify-center py-2">
          {themeSwitcher("theme_toggle_mobile")}
        </div>

        <div className="flex items-center justify-center py-2">
          <LocaleButtons />
        </div>

        {me?.active_context && (
          <div className="flex items-center justify-center gap-1.5 py-2 text-xs text-gray-400">
            <span className="text-[11px] uppercase text-gray-500">
              {t.contextShortLabel}:
            </span>
            <span className="font-semibold text-slate-200">
              {me.active_context.name}
            </span>
          </div>
        )}
      </div>

      {/* Desktop footer */}
      <div className="hidden md:block">
        <div className="flex w-full items-center justify-between py-1">
          {themeSwitcher("theme_toggle")}
          <LocaleButtons />
        </div>
      </div>

      <button
        type="button"
        onClick={() => void handlePushSubscribe()}
        className="mx-auto mb-2 flex pt-10 text-xs text-slate-300 hover:text-white"
        aria-label="Enable push notifications"
      >
        🔔
      </button>

      <div className="mb-2 flex justify-center">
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
  );
}
