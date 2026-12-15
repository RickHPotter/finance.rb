# OROCHIMARU-07 — React SPA Shell, Typed API Contract & Rust Job Worker: Contract

## Status

In progress — documentation initialized on branch `feature/orochimaru-07` (branched from `feature/orochimaru-06`).

## Goal

Complete the operational replacement of Hotwire/Turbo, `solid_queue` (`bin/jobs`), `foreman`, and asset-pipeline serving with a single-binary `axum` server embedding the React/PWA bundle, a PostgreSQL `FOR UPDATE SKIP LOCKED` Rust job worker (`crates/jobs`), Web Push (`public.subscriptions`) & due-payment reminders, and a stacked toast notification shell in React.

---

## Data & Behavioral Contract

### 1. Rust Background Job Worker (`crates/jobs`, `FOR UPDATE SKIP LOCKED`)
- Replaces `solid_queue` and Ruby ActiveJob classes (`OcrExtractionJob`, `PurgeUnattachedActiveStorageBlobsJob`, `ActionableMessageAutoApplyJob`, `RecalculateBalanceJob`, `SyncSharedPaidStateJob`, `DuePaymentsNotifier`) without altering `db/structure.sql` parity.
- Worker execution modes:
  - Continuous `tokio` loop polling PostgreSQL with `FOR UPDATE SKIP LOCKED` and shutting down cleanly on `SIGINT`/`SIGTERM`.
  - Deterministic `--once` pass mode for scheduled cron invocation and automated integration testing.
- Task runners:
  - **OCR extraction (`fiscal_receipt_drafts.status = 'processing'`)**: materializes the attached `"source"` blob from `LocalBlobStore`, runs preprocessing + OCR extraction + receipt parsing (`finance-fiscal`), attaches HMAC `identity_token` when a valid 44-digit `access_key` is extracted, and transitions the draft to `'ready'` or `'failed'` (`ocr_error`).
  - **Unattached blob purge (`active_storage_blobs`)**: deletes orphaned blobs older than the configured retention cutoff (default 24h) both from `LocalBlobStore` and PostgreSQL.
  - **Due payment digest (`installments` + `public.subscriptions`)**: computes per-user unpaid `CashInstallment` buckets (`overdue`, `due_today`, `due_tomorrow`) matching `DuePaymentsNotifier`.
  - **Balance & actionable message maintenance**: runs `recalculate_context_balances_tx` and auto-accepts eligible pending `transaction_notification` actions.

### 2. Web Push Subscriptions (`public.subscriptions`) & Async OCR Queue
- Table `public.subscriptions` (`id`, `user_id`, `endpoint`, `p256dh`, `auth`, `created_at`, `updated_at`) stores user Web Push endpoints for `/api/v1/push_subscriptions`.
- `POST /api/v1/fiscal_drafts/ocr_upload` persists an immediate `'processing'` `FiscalReceiptDraft` with attached `"source"` blob (`202 Accepted`) for asynchronous fulfillment by `finance-jobs`.
- `GET /api/v1/reminders/due_payments` returns the user's current `overdue`, `due_today`, and `due_tomorrow` counts and items.

### 3. Single-Binary SPA Embedding & Typed API Contract
- `crates/web` embeds built `web/dist` assets via `rust-embed` so the release binary serves both `/api/v1/*` and the PWA SPA (`index.html`, `manifest.webmanifest`, `sw.js`) from one executable, while continuing to honor `SPA_DIST_DIR` / on-disk `web/dist` first when present.
- `GET /api/v1/contract` exposes structured typed API metadata (app version, active limits, enum variants) backed by shared domain/fiscal constants.

### 4. Stacked Notification Toasts & Unified React App Shell
- A global `NotificationProvider` replaces scattered per-page alert banners with a stacked notification viewport (`toast-stack`), separating validation errors and feedback messages chronologically without overlap, matching the Rails notification stacking rule.
- Both desktop (`src-tauri/`) and Web PWA (`vite-plugin-pwa`) consume the exact same React router, `ts-rs` DTOs, and EN / PT-BR i18n dictionaries.
