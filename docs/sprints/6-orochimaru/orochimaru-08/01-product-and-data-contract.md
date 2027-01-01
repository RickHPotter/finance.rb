# OROCHIMARU-08 — Parity Verification, Shadow Testing & HMG Cutover: Contract

## Status

Complete — all 4 implementation slices delivered on branch `feature/orochimaru-08` and verified against live PostgreSQL, Rust workspace Clippy, Vitest/TypeScript/Vite build, release compilation, and Tauri v2 checks.

## Goal

Prove functional and numerical parity between the Rails 8.1 reference implementation and the Rust + React stack across auth, ledger math, billing references, monthly analysis, shared exchanges, Piggy Bank, audit rollbacks, ActiveStorage sharding, and fiscal XML parsing — then retire the Rails HMG (`homolog`) deploy in favour of the single-binary Rust container (`finance-web` + `finance-jobs`) backed by `finance_homolog` and `financerb_homolog_storage:/rails/storage`, while keeping production (`config/deploy.yml`) on Rails.

---

## Data & Behavioral Contract

### 1. Golden-Fixture Parity Verification (`parity_suite`)
- End-to-end Rust integration suite executed against the Rails `db/structure.sql` test schema verifying identical outcomes for:
  - **Authentication & Devise parity**: `bcrypt` verification (`$2a$12$...`), JWT access/refresh token claims, and `/api/v1/auth/me` context resolution.
  - **Ledger & billing reference parity**: multi-installment exact integer-cent splits, `JIRAIYA-04` paid history mutation guards, credit-card billing reference closing-date rollover (`before` / `on` / `after`), and adjacent reference merging.
  - **Hierarchy, LineItems & Monthly Analysis parity**: two-level category subtree rollup, `product`/`discount` line-item allocation routing, and exact `income`/`outcome`/`net` bucket equality.
  - **Integrity & Fiscal parity**: shared `EXCHANGE` propagation, `AuditOperation` diff & guarded rollback conflict protection, all 5 `fiscal_naruto_07/*.xml` adjustment rules (`vDesc`, `vFrete`, `difference_cents`), and `<ab>/<cd>/<key>` ActiveStorage MD5 disk layout.

### 2. Kamal & Homolog Cutover (`config/deploy.homolog.yml` + `Dockerfile.homolog`)
- `finance-web` exposes `/up` at root (backed by live PostgreSQL readiness + liveness) so Kamal's default `healthcheck.path: /up` succeeds on port `3000`.
- `AppConfig` accepts HMG environment variables cleanly (`RAILS_ENV=homolog`, `SECRET_KEY_BASE`, `POSTGRES_*`, `PORT=3000`, `BIND_HOST=0.0.0.0`, `STORAGE_ROOT=/rails/storage`).
- `Dockerfile.homolog` builds `web/dist`, embeds it into `finance-web`, compiles `finance-jobs`, installs `tesseract-ocr` (`por` + `eng`) + `poppler-utils`, and launches both processes via `bin/homolog-entrypoint`.
- **PROD isolation**: `config/deploy.yml` and `.github/workflows/continuous_integration.yml` remain unchanged for Rails production (`finance_production`), while subsequent Rust deployments target only `homolog.30fev.com` (`finance_homolog`).
