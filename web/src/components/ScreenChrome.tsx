import { ArrowLeft, Plus } from "lucide-react";
import { createContext, useContext, type AnchorHTMLAttributes, type ReactNode } from "react";
import { FormModeBadge, type FormMode } from "@/components/FormPrimitives";
import { Card, CardContent, CardTitle } from "@/components/ui/card";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type NavigateFn = (to: string) => void;

const RouteNavContext = createContext<NavigateFn | null>(null);

export function RouteNavProvider({
  onNavigate,
  children,
}: {
  onNavigate: NavigateFn;
  children: ReactNode;
}) {
  return <RouteNavContext.Provider value={onNavigate}>{children}</RouteNavContext.Provider>;
}

export function useSafeNavigate(): NavigateFn {
  const nav = useContext(RouteNavContext);
  return (
    nav ??
    ((to: string) => {
      window.history.pushState({}, "", to);
    })
  );
}

export function SafeLink({
  to,
  className,
  children,
  onClick,
  ...rest
}: {
  to: string;
  children: ReactNode;
} & Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "href">) {
  const nav = useContext(RouteNavContext);

  return (
    <a
      href={to}
      className={className}
      onClick={(e) => {
        onClick?.(e);
        if (e.defaultPrevented || !nav) return;
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
        e.preventDefault();
        nav(to);
      }}
      {...rest}
    >
      {children}
    </a>
  );
}

export function IndexActionLink({
  to,
  label,
  className,
}: {
  to: string;
  label: string;
  className?: string;
}) {
  return (
    <SafeLink
      to={to}
      className={cn(
        "inline-flex h-9 items-center justify-center gap-1.5 rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground shadow-xs transition-colors hover:bg-primary/90",
        className,
      )}
    >
      <Plus className="h-4 w-4" />
      <span>{label}</span>
    </SafeLink>
  );
}

export function FormScreenShell({
  title,
  backTo,
  mode,
  badgeText,
  floatingTopAction,
  children,
}: {
  title?: string;
  backTo: string;
  mode?: FormMode;
  badgeText?: string;
  errorText?: string | null;
  floatingTopAction?: ReactNode;
  children: ReactNode;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);

  return (
    <div className="w-full space-y-4">
      <Card className="relative w-full">
        <div className="flex flex-row flex-wrap items-center justify-between gap-2 border-b border-border/60 px-3 py-2 sm:px-6">
          <div className="flex items-center gap-2.5">
            {mode ? (
              <FormModeBadge mode={mode} />
            ) : (
              <>
                {badgeText && (
                  <span className="rounded bg-sky-500/15 px-2 py-0.5 text-xs font-semibold text-sky-700 dark:text-sky-300">
                    {badgeText}
                  </span>
                )}
                {title && <CardTitle>{title}</CardTitle>}
              </>
            )}
          </div>
          <SafeLink
            to={backTo}
            className="inline-flex h-8 items-center justify-center gap-1.5 rounded-md border border-border bg-background px-3 text-xs font-medium shadow-xs transition-colors hover:bg-accent hover:text-accent-foreground"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
            <span>{t.backLabel}</span>
          </SafeLink>
        </div>
        {floatingTopAction && (
          <div className="pointer-events-none absolute inset-x-0 top-1.5 z-20 flex justify-center">
            <div className="pointer-events-auto">{floatingTopAction}</div>
          </div>
        )}
        <CardContent className="px-3 pt-4 sm:px-6">{children}</CardContent>
      </Card>
    </div>
  );
}
