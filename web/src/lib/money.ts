import type { Cents } from "@/types/generated/Cents";

export function formatCents(cents: Cents, locale: "en-US" | "pt-BR" = "pt-BR"): string {
  const value = cents / 100;
  return new Intl.NumberFormat(locale, {
    style: "currency",
    currency: "BRL",
  }).format(value);
}

/**
 * Parses human-entered currency decimals ("123.45", "123,45", "-1.234,56") into exact integer cents.
 * Avoids floating-point multiplication rounding drift.
 */
export function parseCurrencyToCents(raw: string): Cents | null {
  const cleaned = raw.trim().replace(/[^\d.,-]/g, "");
  if (!cleaned || cleaned === "-") {
    return null;
  }

  const isNegative = cleaned.startsWith("-");
  const unsigned = cleaned.replace(/-/g, "");
  if (!unsigned) {
    return null;
  }

  const lastComma = unsigned.lastIndexOf(",");
  const lastDot = unsigned.lastIndexOf(".");
  let decimalIndex = -1;
  if (lastComma > -1 && lastDot > -1) {
    decimalIndex = Math.max(lastComma, lastDot);
  } else if (lastComma > -1) {
    decimalIndex = lastComma;
  } else if (lastDot > -1) {
    decimalIndex = lastDot;
  }

  let wholeStr = unsigned;
  let fracStr = "";
  if (decimalIndex >= 0) {
    wholeStr = unsigned.slice(0, decimalIndex).replace(/[.,]/g, "");
    fracStr = unsigned.slice(decimalIndex + 1).replace(/[.,]/g, "");
  } else {
    wholeStr = unsigned.replace(/[.,]/g, "");
  }

  if (!/^\d*$/.test(wholeStr) || !/^\d*$/.test(fracStr)) {
    return null;
  }
  if (!wholeStr && !fracStr) {
    return null;
  }

  const whole = Number(wholeStr || "0");
  const frac = Number(fracStr.padEnd(2, "0").slice(0, 2));
  const absCents = whole * 100 + frac;
  return isNegative && absCents > 0 ? -absCents : absCents;
}

export function formatAbsoluteCentsInput(cents: Cents): string {
  const abs = Math.abs(Math.trunc(cents));
  const whole = Math.floor(abs / 100);
  const frac = String(abs % 100).padStart(2, "0");
  return `${whole}.${frac}`;
}

export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}
