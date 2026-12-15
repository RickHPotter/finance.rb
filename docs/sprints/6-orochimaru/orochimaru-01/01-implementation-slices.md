# OROCHIMARU-01 — Establish the Rust workspace, runtime, and PostgreSQL contract: Implementation Slices

## Status

Complete — all 4 slices delivered and verified (`cargo test --workspace`, `clippy`, `vitest`, `vite build`, `src-tauri`).

## Delivery Strategy

Build the Rust foundation incrementally in four verifiable slices alongside the existing
Rails codebase. Each slice must compile cleanly (`cargo check --workspace`), pass all
workspace tests (`cargo test --workspace`), and pass `cargo clippy --workspace --all-targets`.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Cargo workspace, shared domain primitives, and `.env` config | Done |
| Slice 2 | PostgreSQL `sqlx` pool and schema contract verification | Done |
| Slice 3 | `axum` JSON API foundation, middleware, and health endpoints | Done |
| Slice 4 | TypeScript contract export, React (`web/`) + Tauri (`src-tauri/`) bootstrap | Done |

---

## Slice 1 — Cargo workspace, shared domain primitives, and `.env` config

### Goal
Initialize the Cargo workspace (`crates/domain`, `crates/db`, `crates/web`, `crates/jobs`,
`crates/fiscal`), ignore Rust/Vite build artifacts in `.gitignore`, implement core domain
primitives (`Cents`, `ErrorCode` / `DomainError`, `America/Sao_Paulo` timezone helpers),
and implement `.env` / `AppConfig` loading matching `config/database.yml` conventions.

### Acceptance
- `cargo check --workspace`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets` pass.
- `Cents` supports checked arithmetic, `i32` PostgreSQL integer-cents conversion, and JSON serialization without floats.
- `AppConfig` resolves `finance_development`, `finance_test`, and `finance_homolog` / `finance_production` identically to `config/database.yml`.

---

## Slice 2 — PostgreSQL `sqlx` pool and schema contract verification

### Goal
Connect `crates/db` to PostgreSQL via `sqlx::PgPool` and verify at test/compile time that
core tables and column types (`users`, `contexts`, `cash_transactions`, `card_transactions`,
`user_cards`, `categories`, `line_items`, `financial_audits`) match `db/structure.sql`.

---

## Slice 3 — `axum` JSON API foundation, middleware, and health endpoints

### Goal
Stand up the `axum` HTTP server in `crates/web` with `tower-http` tracing, request IDs,
compression, CORS, JWT/Bearer auth extractor scaffold, structured `ApiError` JSON responses,
and `GET /api/v1/health` (liveness + PostgreSQL readiness).

---

## Slice 4 — TypeScript contract export, React (`web/`) + Tauri (`src-tauri/`) bootstrap

### Goal
Configure `ts-rs` / OpenAPI type export from Rust DTOs, scaffold `web/` (Vite + React + TS +
Tailwind + shadcn/ui + `vite-plugin-pwa`) and `src-tauri/` (Tauri v2 for Windows & Linux),
and verify the dev workflow and builds.
