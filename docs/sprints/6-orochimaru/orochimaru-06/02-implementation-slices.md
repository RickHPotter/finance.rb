# OROCHIMARU-06 — Implementation Slices

## Status

Complete — all 5 slices verified (`make test` + Vite production build).

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | ActiveStorage-Compatible Attachment Store (`object_store`, `active_storage_blobs`/`attachments`) | Done |
| Slice 2 | Fiscal Core (`AccessKey`, `SourceKey`, `IdentityToken`, `quick-xml` Parser, `FiscalDocumentLink`) | Done |
| Slice 3 | OCR Pipeline (Preprocessing, Extraction, BRL Receipt Parser, `SourceComparator`) | Done |
| Slice 4 | `FiscalReceiptDraft` Lifecycle, SEFAZ PR/GO HTML Parsers, and Transaction Conversion API | Done |
| Slice 5 | React UI (`FiscalImportPage`, Receipt Attachments & Draft Review) + Vitest Specs | Done |

---

## Slice 1 — ActiveStorage-Compatible Attachment Store (`object_store`, `active_storage_blobs`/`attachments`)

### Goal
Update `REQUIRED_SCHEMA_CONTRACT` for storage and fiscal tables, implement `object_store::local::LocalFileSystem` with ActiveStorage `<ab>/<cd>/<key>` shard paths and MD5 base64 checksums, build `crates/db/src/repos/attachments.rs` with ownership/MIME/size guards, and expose `/api/v1/attachments` upload/download/delete endpoints with live integration tests.

---

## Slice 2 — Fiscal Core (`AccessKey`, `SourceKey`, `IdentityToken`, `quick-xml` Parser, `FiscalDocumentLink`)

### Goal
Port NF-e/NFC-e 44-digit mod-11 check-digit validation, PR/GO QR URL normalization, `quick-xml` parser with XXE/size/protocol/adjustment guards against `spec/fixtures/files/fiscal_naruto_07/*.xml`, HMAC `identity_token` signing, `fiscal_document_links` repo, and `POST /api/v1/fiscal_imports/parse`.

---

## Slice 3 — OCR Pipeline (Preprocessing, Extraction, BRL Receipt Parser, `SourceComparator`)

### Goal
Port image validation & PDF text/page guards, `ReceiptParser` (BRL decimals, item rows, dates, issuer, confidence bands), `SourceComparator`, and Rust OCR extraction (`tesseract` TSV parser / `ocrs` engine trait evaluated on `spec/fixtures/files/ocr_naruto_08/*`).

---

## Slice 4 — `FiscalReceiptDraft` Lifecycle, SEFAZ PR/GO HTML Parsers, and Transaction Conversion API

### Goal
Port SEFAZ PR/GO HTML extractors & evidence snapshot builders (tested on `goias_discount.html`), `fiscal_receipt_drafts` CRUD + lock-guarded duplicate detection + `retry_ocr`, and transaction conversion routes (`/api/v1/fiscal_drafts/...`) attaching sources/evidence and creating `LineItem`s + `FiscalDocumentLink`.

---

## Slice 5 — React UI (`FiscalImportPage`, Receipt Attachments & Draft Review) + Vitest Specs

### Goal
Add React views for fiscal XML/key/receipt upload, OCR confidence review & edit, draft list & retry/conversion actions, and attachment previews on cash/card transactions, verified with Vitest specs, `make test`, and Vite production build.
