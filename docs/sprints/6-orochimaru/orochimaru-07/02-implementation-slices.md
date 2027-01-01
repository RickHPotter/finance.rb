# OROCHIMARU-07 — Implementation Slices

## Status

Complete — all 4 slices verified (`make test` + Vite production build).

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Rust Background Job Worker (`crates/jobs` + `FOR UPDATE SKIP LOCKED` Runners) | Done |
| Slice 2 | Web Push Subscriptions (`public.subscriptions`), Async OCR Enqueue & Due Reminders API | Done |
| Slice 3 | Single-Binary Embedded SPA (`rust-embed`) & Typed Contract Manifest (`/api/v1/contract`) | Done |
| Slice 4 | Stacked React Toast Notification Shell, Async OCR/Push UI & Vitest Specs | Done |

---

## Slice 1 — Rust Background Job Worker (`crates/jobs` + `FOR UPDATE SKIP LOCKED` Runners)

### Goal
Turn `crates/jobs` into a real `tokio` + `sqlx` PostgreSQL worker (`--once` and continuous daemon with graceful shutdown) implementing OCR queue processing (`fiscal_receipt_drafts WHERE status = 'processing'`), unattached `active_storage_blobs` purging, due-payment installment digest calculation, actionable message auto-apply, and balance recalculation, backed by live PostgreSQL integration tests (`worker_flow.rs`) and `Makefile` worker targets.

---

## Slice 2 — Web Push Subscriptions (`public.subscriptions`), Async OCR Enqueue & Due Reminders API

### Goal
Add `public.subscriptions` schema expectations and CRUD repo (`crates/db/src/repos/push_subscriptions.rs`), expose `/api/v1/push_subscriptions`, `/api/v1/reminders/due_payments`, and `POST /api/v1/fiscal_drafts/ocr_upload` (`202 Accepted`), and verify with live PostgreSQL HTTP tests.

---

## Slice 3 — Single-Binary Embedded SPA (`rust-embed`) & Typed Contract Manifest (`/api/v1/contract`)

### Goal
Embed `web/dist` assets directly inside `finance-web` (`rust-embed`) for single-binary HMG deploys while keeping `SPA_DIST_DIR` override support, and expose `GET /api/v1/contract` with integration coverage.

---

## Slice 4 — Stacked React Toast Notification Shell, Async OCR/Push UI & Vitest Specs

### Goal
Add a global stacked `NotificationProvider` + `ToastStack` component across the React shell, wire due-payment digest / push subscription status and async OCR polling, ensure full EN/PT-BR dictionary coverage, and verify with Vitest, `make test`, and Vite PWA production build.
