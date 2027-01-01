import type { Locale } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export interface NotificationInstallmentItem {
  number: number;
  date: string | null;
  price: number;
}

export interface ParsedNotificationDetails {
  version: "message_notification_v2" | "message_paid_state_v1";
  action: string;
  receiverFirstName: string | null;
  transactionType: string | null;
  transactionLabel: string | null;
  description: string | null;
  date: string | null;
  referenceMonthYear: string | null;
  price: number | null;
  installmentsCount: number | null;
  installmentNumber: number | null;
  installments: NotificationInstallmentItem[];
}

const ACTION_LABELS_EN: Record<string, string> = {
  create: "Created",
  update: "Updated",
  destroy: "Deleted",
  paid: "Paid",
  unpaid: "Unpaid",
};

const ACTION_LABELS_PT: Record<string, string> = {
  create: "Criada",
  update: "Atualizada",
  destroy: "Excluída",
  paid: "Paga",
  unpaid: "Não paga",
};

export function parseNotificationPayload(
  headers: string | null | undefined,
): ParsedNotificationDetails | null {
  if (!headers) return null;
  try {
    const parsed = JSON.parse(headers) as Record<string, unknown>;
    const version = parsed.version;
    if (version !== "message_notification_v2" && version !== "message_paid_state_v1") {
      return null;
    }
    const event =
      parsed.event && typeof parsed.event === "object"
        ? (parsed.event as Record<string, unknown>)
        : null;
    if (!event || typeof event.action !== "string") return null;

    const details =
      event.details && typeof event.details === "object"
        ? (event.details as Record<string, unknown>)
        : {};

    const rawInstallments = Array.isArray(details.installments) ? details.installments : [];
    const installments: NotificationInstallmentItem[] = rawInstallments
      .filter((item): item is Record<string, unknown> => Boolean(item) && typeof item === "object")
      .map((item, idx) => ({
        number: typeof item.number === "number" ? item.number : idx + 1,
        date: typeof item.date === "string" ? item.date : null,
        price: typeof item.price === "number" ? item.price : 0,
      }));

    return {
      version,
      action: event.action,
      receiverFirstName:
        typeof event.receiver_first_name === "string" ? event.receiver_first_name : null,
      transactionType:
        typeof event.transaction_type === "string" ? event.transaction_type : null,
      transactionLabel:
        typeof details.transaction_label === "string" ? details.transaction_label : null,
      description: typeof details.description === "string" ? details.description : null,
      date: typeof details.date === "string" ? details.date : null,
      referenceMonthYear:
        typeof details.reference_month_year === "string" ? details.reference_month_year : null,
      price: typeof details.price === "number" ? details.price : null,
      installmentsCount:
        typeof details.installments_count === "number" ? details.installments_count : null,
      installmentNumber:
        typeof details.installment_number === "number" ? details.installment_number : null,
      installments,
    };
  } catch {
    return null;
  }
}

export function formatMessagePreview(
  kind: string | null | undefined,
  body: string | null | undefined,
  headers: string | null | undefined,
  locale: Locale,
): string {
  if (kind && kind !== "human") {
    const parsed = parseNotificationPayload(headers);
    if (parsed) {
      const actionMap = locale === "pt-BR" ? ACTION_LABELS_PT : ACTION_LABELS_EN;
      const actionLabel = actionMap[parsed.action] ?? parsed.action;
      if (parsed.description) {
        return `${actionLabel}: ${parsed.description}`;
      }
      return actionLabel;
    }
  }
  const clean = body?.replace(/\s+/g, " ").trim();
  return clean && clean.length > 0 ? clean : "";
}

export function formatNotificationDate(raw: string | null | undefined, locale: Locale): string {
  if (!raw) return "";
  const datePart = raw.slice(0, 10);
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(datePart);
  if (!match) return raw;
  const [, y, m, d] = match;
  const dt = new Date(Number(y), Number(m) - 1, Number(d));
  return new Intl.DateTimeFormat(locale === "pt-BR" ? "pt-BR" : "en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
  }).format(dt);
}

export function formatNotificationMoney(cents: number | null | undefined): string {
  if (cents === null || cents === undefined) return "";
  return formatCents(cents);
}
