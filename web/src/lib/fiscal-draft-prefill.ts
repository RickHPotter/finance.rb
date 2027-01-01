import type { DraftLineItem } from "@/components/transaction-form/TransactionAllocationsAndSplit";
import type { FiscalReceiptDraftDto } from "@/types/generated/FiscalReceiptDraftDto";

export interface FiscalDraftPrefill {
  draftId: number;
  accessKey: string | null;
  issuer: string;
  description: string;
  totalCents: number;
  discountCents: number;
  freightCents: number;
  differenceCents: number;
  issuedAt: string | null;
  datetimeValue: string | null;
  source: string | null;
  lineItems: DraftLineItem[];
}

export function readFiscalDraftIdFromSearch(search: string): number | null {
  const qs = new URLSearchParams(search);
  const raw = qs.get("fiscal_receipt_draft_id");
  if (!raw) return null;
  const parsed = Number(raw);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : null;
}

export function buildFiscalDraftPrefill(
  draft: FiscalReceiptDraftDto,
  isPt: boolean,
): FiscalDraftPrefill {
  const payload = (draft.payload ?? {}) as Record<string, unknown>;
  const accessKey =
    typeof payload.access_key === "string" && payload.access_key.trim()
      ? payload.access_key.trim()
      : null;
  const issuer =
    typeof payload.issuer === "string" && payload.issuer.trim()
      ? payload.issuer.trim()
      : isPt
        ? "Cupom fiscal"
        : "Fiscal receipt";
  const totalCents =
    typeof payload.total_cents === "number" && Number.isFinite(payload.total_cents)
      ? Math.max(0, Math.round(payload.total_cents))
      : 0;
  const discountCents =
    typeof payload.discount_cents === "number" && Number.isFinite(payload.discount_cents)
      ? Math.max(0, Math.round(payload.discount_cents))
      : 0;
  const freightCents =
    typeof payload.freight_cents === "number" && Number.isFinite(payload.freight_cents)
      ? Math.max(0, Math.round(payload.freight_cents))
      : 0;
  const differenceCents =
    typeof payload.difference_cents === "number" && Number.isFinite(payload.difference_cents)
      ? Math.round(payload.difference_cents)
      : 0;
  const issuedAt = typeof payload.issued_at === "string" ? payload.issued_at : null;
  const dtMatch = issuedAt?.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})/);
  const datetimeValue = dtMatch ? `${dtMatch[1]}T${dtMatch[2]}` : null;
  const source = typeof payload.source === "string" ? payload.source : null;

  const rawItems = Array.isArray(payload.items) ? payload.items : [];
  const lineItems: DraftLineItem[] = [];
  rawItems.forEach((entry, idx) => {
    if (!entry || typeof entry !== "object") return;
    const item = entry as Record<string, unknown>;
    const desc =
      typeof item.description === "string" && item.description.trim()
        ? item.description.trim()
        : `Item #${idx + 1}`;
    const itemCents =
      typeof item.price_cents === "number" && Number.isFinite(item.price_cents)
        ? Math.round(item.price_cents)
        : 0;
    lineItems.push({
      key: `fiscal-${draft.id}-${idx}`,
      description: desc,
      item_kind: "product",
      price: -Math.abs(itemCents),
      category_id: "",
      entity_id: "",
    });
  });

  if (freightCents > 0) {
    lineItems.push({
      key: `fiscal-${draft.id}-freight`,
      description: isPt ? "Frete" : "Freight",
      item_kind: "product",
      price: -freightCents,
      category_id: "",
      entity_id: "",
    });
  }

  if (discountCents > 0) {
    lineItems.push({
      key: `fiscal-${draft.id}-discount`,
      description: isPt ? "Desconto" : "Discount",
      item_kind: "discount",
      price: discountCents,
      category_id: "",
      entity_id: "",
    });
  }

  return {
    draftId: draft.id,
    accessKey,
    issuer,
    description: issuer,
    totalCents,
    discountCents,
    freightCents,
    differenceCents,
    issuedAt,
    datetimeValue,
    source,
    lineItems,
  };
}
