import { useEffect, useRef, useState } from "react";

const ZOOM_STORAGE_KEY = "finance_desktop_zoom";
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2.5;
const ZOOM_STEP = 0.1;

interface TauriInternals {
  invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
}

function getTauriInvoke(): TauriInternals["invoke"] | null {
  if (typeof window === "undefined") return null;
  const internals = (window as unknown as { __TAURI_INTERNALS__?: TauriInternals })
    .__TAURI_INTERNALS__;
  return typeof internals?.invoke === "function" ? internals.invoke : null;
}

function clampZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  const rounded = Math.round(value * 10) / 10;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, rounded));
}

function readStoredZoom(): number {
  try {
    const raw = window.localStorage.getItem(ZOOM_STORAGE_KEY);
    if (!raw) return 1;
    return clampZoom(Number(raw));
  } catch {
    return 1;
  }
}

function persistZoom(value: number): void {
  try {
    window.localStorage.setItem(ZOOM_STORAGE_KEY, String(value));
  } catch {
    // Ignore storage errors (e.g. restricted webview storage)
  }
}

export function DesktopZoomController() {
  const [badgeText, setBadgeText] = useState<string | null>(null);
  const zoomRef = useRef<number>(1);
  const hideTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const invoke = getTauriInvoke();
    if (!invoke) return;

    const applyZoom = (nextRaw: number, showBadge: boolean) => {
      const next = clampZoom(nextRaw);
      zoomRef.current = next;
      persistZoom(next);
      void invoke("set_zoom_level", { scale: next }).catch(() => {
        // Ignore invoke failures in mocked/older hosts
      });
      if (showBadge) {
        setBadgeText(`${Math.round(next * 100)}%`);
        if (hideTimerRef.current !== null) {
          window.clearTimeout(hideTimerRef.current);
        }
        hideTimerRef.current = window.setTimeout(() => {
          setBadgeText(null);
          hideTimerRef.current = null;
        }, 1200);
      }
    };

    const initialZoom = readStoredZoom();
    zoomRef.current = initialZoom;
    if (initialZoom !== 1) {
      applyZoom(initialZoom, false);
    }

    const isEditableElement = (target: EventTarget | null): boolean => {
      if (!(target instanceof HTMLElement)) return false;
      const tag = target.tagName;
      return (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        target.isContentEditable
      );
    };

    const onKeyDown = (event: KeyboardEvent) => {
      const { key, code, ctrlKey, metaKey, altKey, shiftKey, repeat } = event;

      if (key === "F11" && !ctrlKey && !metaKey && !altKey && !shiftKey) {
        event.preventDefault();
        if (!repeat) {
          void invoke("toggle_fullscreen").catch(() => {
            // Ignore invoke failures in mocked/older hosts
          });
        }
        return;
      }

      if (key === "Escape" && !ctrlKey && !metaKey && !altKey && !shiftKey) {
        if (
          !repeat &&
          !isEditableElement(document.activeElement) &&
          !document.querySelector('[role="dialog"]')
        ) {
          void invoke("exit_fullscreen").catch(() => {
            // Ignore invoke failures in mocked/older hosts
          });
        }
        return;
      }

      if (key === "F5" && !ctrlKey && !metaKey && !altKey && !shiftKey) {
        event.preventDefault();
        if (!repeat) {
          window.location.reload();
        }
        return;
      }

      if (altKey && !ctrlKey && !metaKey && !shiftKey) {
        if (key === "ArrowLeft") {
          event.preventDefault();
          if (!repeat) window.history.back();
          return;
        }
        if (key === "ArrowRight") {
          event.preventDefault();
          if (!repeat) window.history.forward();
          return;
        }
      }

      if (metaKey && !ctrlKey && !altKey && !shiftKey && key === "ArrowUp") {
        event.preventDefault();
        if (!repeat) {
          void invoke("toggle_maximize").catch(() => {
            // Ignore invoke failures in mocked/older hosts
          });
        }
        return;
      }

      if (ctrlKey && !metaKey && !altKey && !shiftKey && key.toLowerCase() === "q") {
        event.preventDefault();
        if (!repeat) {
          void invoke("quit_app").catch(() => {
            // Ignore invoke failures in mocked/older hosts
          });
        }
        return;
      }

      if (!(ctrlKey || metaKey) || altKey) return;

      if (!shiftKey && key.toLowerCase() === "r") {
        event.preventDefault();
        if (!repeat) {
          window.location.reload();
        }
        return;
      }

      if (key === "+" || key === "=" || code === "NumpadAdd") {
        event.preventDefault();
        applyZoom(zoomRef.current + ZOOM_STEP, true);
      } else if (key === "-" || key === "_" || code === "NumpadSubtract") {
        event.preventDefault();
        applyZoom(zoomRef.current - ZOOM_STEP, true);
      } else if (key === "0" || code === "Numpad0") {
        event.preventDefault();
        applyZoom(1, true);
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      if (hideTimerRef.current !== null) {
        window.clearTimeout(hideTimerRef.current);
      }
    };
  }, []);

  if (!badgeText) return null;

  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed bottom-4 right-4 z-[90] rounded-full border border-border bg-card/95 px-3 py-1 font-mono text-xs font-semibold text-foreground shadow-lg backdrop-blur-sm"
    >
      {badgeText}
    </div>
  );
}
