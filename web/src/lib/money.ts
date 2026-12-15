import type { Cents } from "@/types/generated/Cents";

export function formatCents(cents: Cents, locale: "en-US" | "pt-BR" = "pt-BR"): string {
  const value = cents / 100;
  return new Intl.NumberFormat(locale, {
    style: "currency",
    currency: "BRL",
  }).format(value);
}
