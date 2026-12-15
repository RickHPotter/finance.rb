# OROCHIMARU-06 — Attachments, Fiscal XML Import & OCR Pipeline: Contract

## Status

In progress — documentation initialized on branch `feature/orochimaru-06` (branched from `feature/orochimaru-05`).

## Goal

Port documentary evidence storage (`NARUTO-03`), Brazilian NF-e (model 55) / NFC-e (model 65) XML parsing & SEFAZ consultation helpers (`NARUTO-03`, `NARUTO-07`), duplicate fiscal-key tracking, and OCR-assisted receipt draft extraction (`NARUTO-08`) into typed Rust (`crates/fiscal`, `crates/db`, `crates/web`) and React (`web/`).

---

## Data & Behavioral Contract

### 1. ActiveStorage-Compatible Attachment Store (`NARUTO-03`)
- Tables:
  - `public.active_storage_blobs` (`key`, `filename`, `content_type`, `metadata`, `service_name`, `byte_size`, `checksum`, `created_at`)
  - `public.active_storage_attachments` (`name`, `record_type`, `record_id`, `blob_id`, `created_at`)
- Disk layout compatibility with `financerb_homolog_storage:/rails/storage`:
  - Stored via `object_store` (`LocalFileSystem`) using Rails ActiveStorage DiskService two-level sharding `<key[0..2]>/<key[2..4]>/<key>`, falling back cleanly on read to flat `<key>` paths if present.
  - Computes Rails-compatible base64-encoded MD5 `checksum`.
- Validation rules:
  - Source/receipt uploads enforce allowlisted MIME types (`application/json`, `application/pdf`, `image/jpeg`, `image/png`, `image/heic`, `image/heif`, `image/tiff`, `application/xml`, `text/xml`, plus `text/html` for SEFAZ evidence) and `<= 10 MiB` max file size.
  - Polymorphic attachment ownership checks ensure users can only view/download/delete blobs attached to their own `CashTransaction`, `CardTransaction`, `LineItem`, `FiscalReceiptDraft`, or `UserProfile` (`avatar`).

### 2. Fiscal Access Keys, NF-e/NFC-e XML Parser & `FiscalDocumentLink` (`NARUTO-03`, `NARUTO-07`)
- `FiscalReceipts::AccessKey`:
  - 44 digits, weighted mod-11 check digit, restricted to supported models `55` (NF-e) and `65` (NFC-e).
- `FiscalReceipts::SourceKey`:
  - Accepts raw 44-digit strings (ignoring spaces) or Paraná (`www.fazenda.pr.gov.br/nfce/qrcode`) and Goiás (`nfeweb.sefaz.go.gov.br/nfeweb/sites/nfce/danfeNFCe`) QR URLs; explicitly rejects Goiás consultation links (`/nfeweb/sites/nfce/render/xml-consulta-completa`).
- `FiscalReceipts::XmlParser` (`quick-xml`):
  - Enforces non-empty UTF-8 XML `<= 10 MiB` and rejects `<!DOCTYPE` / `<!ENTITY` DTD declarations.
  - Requires `<nfeProc>` with `<protNFe><infProt><cStat>` in `["100", "150"]`, matching `<ide><mod>` vs `AccessKey.model`, and matching `<chNFe>` protocol key.
  - Extracts `1..=500` `<det>` product lines (`xProd` truncated to 255 chars, non-negative `vProd`), `<total><ICMSTot><vNF>` (`> 0`), `vDesc` (`discount_cents`), and `vFrete` (`freight_cents`), validating item-vs-document adjustment parity.
  - Computes `difference_cents = total_cents - sum(items.price_cents) + discount_cents - freight_cents`.
- Table `public.fiscal_document_links`:
  - Tracks `(user_id, context_id, access_key)` and unique `(transactable_type, transactable_id)` (`CashTransaction` | `CardTransaction`) with DB constraint parity (`^[0-9]{44}$`).
  - Signed HMAC `identity_token` binds `(user_id, access_key)` between parse preview and draft/transaction save.

### 3. OCR-Assisted Receipt Pipeline & `FiscalReceiptDraft` (`NARUTO-08`)
- Table `public.fiscal_receipt_drafts` (`user_id`, `payload` jsonb, `status` = `'processing' | 'ready' | 'failed'`, `ocr_error`, `created_at`, `updated_at`):
  - Ready drafts validate `payload <= 256 KiB`, `items.len() <= 500`, non-negative item `price_cents`, and non-negative `discount_cents`/`freight_cents` (allowing empty/partial fields when `payload.source == "ocr"` so low-confidence drafts still reach user review).
- Image/PDF preprocessing (`<= 10 MiB`, `<= 25_000_000` pixels, PDF `<= 3` pages; selectable-text PDFs attempt QR/key extraction via `pdftotext` before falling back to OCR).
- Line extraction & receipt parser (`por+eng`):
  - Parses Brazilian BRL numbers (`1.234,56`), item/simple/loose item rows, subtotal/total, issue timestamp (`dd/mm/yyyy HH:MM[:SS]`), issuer header, and 44-digit valid access key candidates.
  - Attaches per-field confidence (`high >= 85`, `medium >= 60`, `low < 60`) and `ocr_original` snapshots so users review/edit drafts before creating transactions.
  - `SourceComparator` compares structured XML/SEFAZ fields against OCR output and sets `review_required = true` whenever any compared field conflicts.
  - Duplicate ready draft protection returns `409 Conflict` unless `duplicate_confirmed = true`.
