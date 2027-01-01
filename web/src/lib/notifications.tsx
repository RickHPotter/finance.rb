import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

export type NotificationTone = "info" | "success" | "error";

export interface ToastSuggestedFix {
  label: string;
  text: string;
}

export interface ToastOptions {
  title?: string;
  suggestedFix?: ToastSuggestedFix;
}

export interface ToastNotification {
  id: string;
  tone: NotificationTone;
  message: string;
  title?: string;
  suggestedFix?: ToastSuggestedFix;
}

interface NotificationContextValue {
  toasts: ToastNotification[];
  pushToast: (tone: NotificationTone, message: string, options?: ToastOptions) => void;
  notifySuccess: (message: string, options?: ToastOptions) => void;
  notifyError: (message: string, options?: ToastOptions) => void;
  dismissToast: (id: string) => void;
  clearToasts: () => void;
}

const NOOP_CONTEXT: NotificationContextValue = {
  toasts: [],
  pushToast: () => {},
  notifySuccess: () => {},
  notifyError: () => {},
  dismissToast: () => {},
  clearToasts: () => {},
};

const NotificationContext = createContext<NotificationContextValue>(NOOP_CONTEXT);

let toastSeq = 0;

export function NotificationProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<ToastNotification[]>([]);
  const timersRef = useRef<Map<string, number>>(new Map());

  const clearTimer = useCallback((id: string) => {
    const timerId = timersRef.current.get(id);
    if (timerId !== undefined) {
      window.clearTimeout(timerId);
      timersRef.current.delete(id);
    }
  }, []);

  const dismissToast = useCallback(
    (id: string) => {
      clearTimer(id);
      setToasts((prev) => prev.filter((item) => item.id !== id));
    },
    [clearTimer],
  );

  const clearToasts = useCallback(() => {
    timersRef.current.forEach((timerId) => window.clearTimeout(timerId));
    timersRef.current.clear();
    setToasts([]);
  }, []);

  useEffect(() => {
    return () => {
      timersRef.current.forEach((timerId) => window.clearTimeout(timerId));
      timersRef.current.clear();
    };
  }, []);

  const pushToast = useCallback(
    (tone: NotificationTone, message: string, options?: ToastOptions) => {
      const trimmed = message.trim();
      if (!trimmed) return;
      toastSeq += 1;
      const id = `toast-${toastSeq}`;
      setToasts((prev) => [
        ...prev,
        {
          id,
          tone,
          message: trimmed,
          title: options?.title,
          suggestedFix: options?.suggestedFix,
        },
      ]);
      const delayMs = options?.suggestedFix ? 8000 : 3000;
      const timerId = window.setTimeout(() => {
        dismissToast(id);
      }, delayMs);
      timersRef.current.set(id, timerId);
    },
    [dismissToast],
  );

  const notifySuccess = useCallback(
    (message: string, options?: ToastOptions) => pushToast("success", message, options),
    [pushToast],
  );

  const notifyError = useCallback(
    (message: string, options?: ToastOptions) => pushToast("error", message, options),
    [pushToast],
  );

  const value = useMemo<NotificationContextValue>(
    () => ({ toasts, pushToast, notifySuccess, notifyError, dismissToast, clearToasts }),
    [toasts, pushToast, notifySuccess, notifyError, dismissToast, clearToasts],
  );

  return (
    <NotificationContext.Provider value={value}>
      {children}
      {toasts.length > 0 && (
        <div
          data-testid="notification-stack"
          aria-live="polite"
          className="fixed top-[calc(env(safe-area-inset-top)+0.75rem)] right-3 left-3 z-50 flex flex-col gap-2 sm:top-4 sm:right-4 sm:left-auto sm:w-full sm:max-w-sm"
        >
          {toasts.map((toast) => (
            <div
              key={toast.id}
              role={toast.tone === "error" ? "alert" : "status"}
              className="w-full rounded-lg border border-border bg-white p-3.5 text-slate-900 shadow-lg dark:border-slate-700 dark:bg-slate-950 dark:text-slate-100"
            >
              <div className="flex items-start gap-3">
                {toast.tone === "error" ? (
                  <AlertCircle className="mt-0.5 size-4 shrink-0 text-rose-600 dark:text-rose-400" />
                ) : toast.tone === "success" ? (
                  <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
                ) : (
                  <Info className="mt-0.5 size-4 shrink-0 text-sky-600 dark:text-sky-400" />
                )}

                <div className="min-w-0 flex-1 text-xs">
                  {toast.title && (
                    <p className="mb-0.5 text-sm font-semibold text-slate-900 dark:text-slate-100">
                      {toast.title}
                    </p>
                  )}
                  <p className="text-slate-600 dark:text-slate-300">{toast.message}</p>

                  {toast.suggestedFix && (
                    <div className="mt-2.5 rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-500/40 dark:bg-amber-950/40 dark:text-amber-100">
                      <p className="font-semibold">{toast.suggestedFix.label}</p>
                      <p className="mt-0.5">{toast.suggestedFix.text}</p>
                    </div>
                  )}
                </div>

                <button
                  type="button"
                  aria-label="Dismiss notification"
                  className="shrink-0 rounded p-0.5 text-slate-400 hover:text-slate-700 dark:text-slate-500 dark:hover:text-slate-200"
                  onClick={() => dismissToast(toast.id)}
                >
                  <X className="size-4" />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </NotificationContext.Provider>
  );
}

export function useNotifications(): NotificationContextValue {
  return useContext(NotificationContext);
}
