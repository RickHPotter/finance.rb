import type { Cents } from "@/types/generated/Cents";

export function formatCents(cents: Cents, locale: "en-US" | "pt-BR" = "pt-BR"): string {
  const absValue = Math.abs(cents) / 100;
  const formatted = new Intl.NumberFormat(locale, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(absValue);
  const sign = cents < 0 ? "-" : "";
  return `R$ ${sign}${formatted}`;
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

const EN_SHORT_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;

const PT_SHORT_MONTHS = [
  "jan",
  "fev",
  "mar",
  "abr",
  "mai",
  "jun",
  "jul",
  "ago",
  "set",
  "out",
  "nov",
  "dez",
] as const;

/**
 * Formats an ISO date ("YYYY-MM-DD") matching Rails' `:shorter` locale format:
 * - en: "03 Feb" (`%d %b`)
 * - pt-BR: "03 de fev" (`%d de %b`)
 */
export function formatShorterDate(
  isoDate: string | null | undefined,
  locale: string = "pt-BR",
): string {
  if (!isoDate) return "-";
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(isoDate.trim());
  if (!match) return isoDate;
  const monthIdx = Number(match[2]) - 1;
  const day = match[3];
  if (monthIdx < 0 || monthIdx > 11) return isoDate;

  if (locale === "pt-BR") {
    return `${day} de ${PT_SHORT_MONTHS[monthIdx]}`;
  }
  return `${day} ${EN_SHORT_MONTHS[monthIdx]}`;
}
