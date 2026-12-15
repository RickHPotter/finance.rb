# OROCHIMARU-08 — Implementation Slices

## Status

Complete — all 4 slices delivered on branch `feature/orochimaru-08`.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Kamal `/up` Health Route & Golden-Fixture Parity Suite (`parity_suite.rs`) | Done |
| Slice 2 | Single-Binary HMG Container (`Dockerfile.homolog`, `bin/homolog-entrypoint`, `deploy.homolog.yml`) | Done |
| Slice 3 | Rust CI Workflow (`.github/workflows/rust_ci.yml`), `justfile` & Hybrid Dev Tooling | Done |
| Slice 4 | Cutover Runbook, `SPRINT_6.md` Final Sign-Off & Full Verification | Done |

---

## Slice 1 — Kamal `/up` Health Route & Golden-Fixture Parity Suite (`parity_suite.rs`)

### Goal
Add root `/up` healthcheck endpoint in `crates/web` matching Kamal proxy expectations and implement `crates/web/tests/parity_suite.rs` verifying Devise `bcrypt` parity, installment splits, billing-reference rollover, category/line-item monthly analysis parity, Piggy Bank/audit rollback, fiscal XML calculations, and ActiveStorage disk sharding against live PostgreSQL.

---

## Slice 2 — Single-Binary HMG Container (`Dockerfile.homolog`, `bin/homolog-entrypoint`, `deploy.homolog.yml`)

### Goal
Create `Dockerfile.homolog` (building `web/dist`, `finance-web` with embedded SPA, and `finance-jobs` on Debian with `tesseract-ocr` + `poppler-utils`), add `bin/homolog-entrypoint` for dual-process lifecycle, point `config/deploy.homolog.yml` at `Dockerfile.homolog` (`finance_homolog` + `financerb_homolog_storage:/rails/storage`), and test HMG config parsing parity.

---

## Slice 3 — Rust CI Workflow (`.github/workflows/rust_ci.yml`), `justfile` & Hybrid Dev Tooling

### Goal
Add `.github/workflows/rust_ci.yml` covering Cargo test/clippy, Vitest/TypeScript/Vite build, and Tauri checks (plus release packaging workflow targets), and provide `justfile` + `Procfile.rust.dev` alongside Rails CI without touching PROD `deploy.yml`.

---

## Slice 4 — Cutover Runbook, `SPRINT_6.md` Final Sign-Off & Full Verification

### Goal
Document HMG deployment cutover & rollback checklist, update `SPRINT_6.md` and `OROCHIMARU-08` docs to Complete, run release compile + full `make test` + Vite production build verification, and commit cleanly.
