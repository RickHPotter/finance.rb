import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded-sm text-sm font-medium transition-[color,background-color,border-color,box-shadow,transform] active:scale-[0.99] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/50 focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50",
  {
    variants: {
      variant: {
        default:
          "border border-transparent bg-primary text-primary-foreground shadow-xs hover:bg-primary/90 dark:border-sky-500/60 dark:bg-sky-500/20 dark:text-sky-200 dark:shadow-none dark:hover:border-sky-400/80 dark:hover:bg-sky-500/30 dark:hover:text-white",
        destructive:
          "border border-red-700/20 bg-destructive text-destructive-foreground shadow-xs hover:bg-destructive/90 dark:border-red-500/50 dark:bg-red-500/20 dark:text-red-200 dark:shadow-none dark:hover:border-red-400/80 dark:hover:bg-red-500/30 dark:hover:text-white",
        secondary: "border border-transparent bg-secondary text-secondary-foreground hover:bg-secondary/80",
        outline:
          "border border-slate-300/90 bg-white text-foreground shadow-xs hover:bg-accent hover:text-accent-foreground dark:border-slate-700/90 dark:bg-slate-900/60 dark:shadow-none dark:hover:border-slate-600 dark:hover:bg-slate-800",
      },
      size: {
        default: "h-10 px-4 py-2 text-sm",
        sm: "h-8 rounded-sm px-3 text-xs",
        lg: "h-11 rounded-sm px-6 text-sm",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
);

export interface ButtonProps
  extends ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

export function Button({
  className,
  variant,
  size,
  asChild = false,
  ...props
}: ButtonProps) {
  const Comp = asChild ? Slot : "button";
  return (
    <Comp
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}
