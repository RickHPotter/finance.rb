import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";

export type NotificationTone = "info" | "success" | "error";

export interface ToastNotification {
  id: string;
  tone: NotificationTone;
  message: string;
}

interface NotificationContextValue {
  toasts: ToastNotification[];
  pushToast: (tone: NotificationTone, message: string) => void;
  notifySuccess: (message: string) => void;
  notifyError: (message: string) => void;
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

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const clearToasts = useCallback(() => {
    setToasts([]);
  }, []);

  const pushToast = useCallback((tone: NotificationTone, message: string) => {
    const trimmed = message.trim();
    if (!trimmed) return;
    toastSeq += 1;
    const id = `toast-${toastSeq}`;
    setToasts((prev) => [...prev, { id, tone, message: trimmed }]);
  }, []);

  const notifySuccess = useCallback(
    (message: string) => pushToast("success", message),
    [pushToast],
  );

  const notifyError = useCallback(
    (message: string) => pushToast("error", message),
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
          className="fixed right-4 top-4 z-50 flex w-full max-w-sm flex-col gap-2"
        >
          {toasts.map((toast) => (
            <div
              key={toast.id}
              role={toast.tone === "error" ? "alert" : "status"}
              className={
                toast.tone === "error"
                  ? "flex items-start justify-between gap-2 rounded-md border border-destructive bg-destructive px-3 py-2 text-xs text-destructive-foreground shadow-md"
                  : toast.tone === "success"
                    ? "flex items-start justify-between gap-2 rounded-md border border-border bg-card px-3 py-2 text-xs text-foreground shadow-md"
                    : "flex items-start justify-between gap-2 rounded-md border border-border bg-muted px-3 py-2 text-xs text-foreground shadow-md"
              }
            >
              <span>{toast.message}</span>
              <button
                type="button"
                aria-label="Dismiss notification"
                className="shrink-0 opacity-75 hover:opacity-100"
                onClick={() => dismissToast(toast.id)}
              >
                ×
              </button>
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
