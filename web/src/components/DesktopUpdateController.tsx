import { useCallback, useEffect, useState } from "react";
import { Download, X } from "lucide-react";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { useNotifications } from "@/lib/notifications";

const MANUAL_CHECK_EVENT = "finance:check-desktop-update";

interface TauriInternals {
  invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
}

export interface DesktopUpdateInfo {
  version: string;
  currentVersion: string;
  body?: string | null;
  date?: string | null;
}

function getTauriInvoke(): TauriInternals["invoke"] | null {
  if (typeof window === "undefined") return null;
  const internals = (window as unknown as { __TAURI_INTERNALS__?: TauriInternals })
    .__TAURI_INTERNALS__;
  return typeof internals?.invoke === "function" ? internals.invoke : null;
}

export function isTauriDesktop(): boolean {
  return getTauriInvoke() !== null;
}

export function triggerDesktopUpdateCheck(): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(MANUAL_CHECK_EVENT));
}

export function DesktopUpdateController() {
  const { locale } = useAuth();
  const { pushToast } = useNotifications();
  const t = getTranslations(locale);
  const [update, setUpdate] = useState<DesktopUpdateInfo | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const runCheck = useCallback(
    async (manual: boolean, isCancelled: () => boolean) => {
      const invoke = getTauriInvoke();
      if (!invoke) return;

      if (manual) {
        setDismissed(false);
        setErrorText(null);
      }

      try {
        const result = await invoke("check_for_update");
        if (isCancelled()) return;
        if (result && typeof result === "object") {
          const candidate = result as Partial<DesktopUpdateInfo>;
          if (
            typeof candidate.version === "string" &&
            typeof candidate.currentVersion === "string"
          ) {
            setUpdate({
              version: candidate.version,
              currentVersion: candidate.currentVersion,
              body: typeof candidate.body === "string" ? candidate.body : null,
              date: typeof candidate.date === "string" ? candidate.date : null,
            });
            return;
          }
        }
        if (manual) {
          pushToast("info", t.desktopUpdateUpToDate);
        }
      } catch {
        if (!isCancelled() && manual) {
          pushToast("error", t.desktopUpdateCheckFailed);
        }
      }
    },
    [pushToast, t.desktopUpdateCheckFailed, t.desktopUpdateUpToDate],
  );

  useEffect(() => {
    const invoke = getTauriInvoke();
    if (!invoke) return;

    let cancelled = false;
    void runCheck(false, () => cancelled);

    const onManualCheck = () => {
      void runCheck(true, () => cancelled);
    };
    window.addEventListener(MANUAL_CHECK_EVENT, onManualCheck);

    return () => {
      cancelled = true;
      window.removeEventListener(MANUAL_CHECK_EVENT, onManualCheck);
    };
  }, [runCheck]);

  if (!update || dismissed) return null;

  const handleInstall = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;

    setInstalling(true);
    setErrorText(null);
    try {
      await invoke("install_update");
    } catch {
      setInstalling(false);
      setErrorText(t.desktopUpdateFailed);
    }
  };

  return (
    <div
      role="dialog"
      aria-live="polite"
      aria-label={t.desktopUpdateAvailableTitle}
      className="fixed bottom-4 right-4 z-[85] w-80 max-w-[calc(100vw-2rem)] rounded-xl border border-border bg-card/95 p-4 text-card-foreground shadow-xl backdrop-blur-sm"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2 text-sm font-semibold text-foreground">
            <Download className="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
            <span>
              {t.desktopUpdateAvailableTitle}: v{update.version}
            </span>
          </div>
          <p className="mt-1 text-xs text-muted-foreground">
            {t.desktopUpdateCurrentVersion}: v{update.currentVersion}
          </p>
        </div>
        <button
          type="button"
          aria-label={t.desktopUpdateLater}
          disabled={installing}
          onClick={() => setDismissed(true)}
          className="rounded-md p-1 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:opacity-50"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      {update.body ? (
        <p className="mt-2 max-h-24 overflow-y-auto whitespace-pre-line text-xs text-muted-foreground">
          {update.body}
        </p>
      ) : null}

      {errorText ? (
        <p role="alert" className="mt-2 text-xs font-medium text-destructive">
          {errorText}
        </p>
      ) : null}

      <div className="mt-3 flex items-center justify-end gap-2">
        <button
          type="button"
          disabled={installing}
          onClick={() => setDismissed(true)}
          className="rounded-md border border-border px-3 py-1.5 text-xs font-medium text-foreground transition-colors hover:bg-muted disabled:opacity-50"
        >
          {t.desktopUpdateLater}
        </button>
        <button
          type="button"
          disabled={installing}
          onClick={() => void handleInstall()}
          className="inline-flex items-center gap-1.5 rounded-md bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          {installing ? t.desktopUpdateInstalling : t.desktopUpdateInstallAction}
        </button>
      </div>
    </div>
  );
}
