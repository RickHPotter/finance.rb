import type { InputHTMLAttributes } from "react";
import { cn } from "@/lib/utils";

export function Input({
  className,
  type = "text",
  ...props
}: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      type={type}
      className={cn(
        "flex h-10 w-full rounded-sm border border-slate-300/90 bg-white px-3 py-2 text-sm text-foreground shadow-xs transition-[border-color,box-shadow,background-color] placeholder:text-muted-foreground/80 hover:border-slate-400/90 focus-visible:border-sky-500/80 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/25 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-60 dark:border-slate-700/90 dark:bg-slate-950/60 dark:text-slate-100 dark:hover:border-slate-600 dark:focus-visible:border-sky-400/80 dark:focus-visible:ring-sky-400/25",
        className,
      )}
      {...props}
    />
  );
}
