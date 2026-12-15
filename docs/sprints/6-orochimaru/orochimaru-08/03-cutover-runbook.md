# OROCHIMARU-08 — HMG Cutover & Rollback Runbook

## Scope & Isolation Guarantees

- **Target environment**: **HMG (`homolog.30fev.com`)** exclusively, backed by existing PostgreSQL database `finance_homolog` (`financerb-homolog-db`) and volume `financerb_homolog_storage:/rails/storage`.
- **Production untouched**: `config/deploy.yml` (`finance_production` on `30fev.com`) and `.github/workflows/continuous_integration.yml` stay on Rails 8.1 until full PROD sign-off.
- **Zero-migration parity**: `finance-web` and `finance-jobs` validate `db/structure.sql` schema contract on startup and authenticate existing Devise `$2a$12$...` `bcrypt` users without modifying any existing rows.

---

## 1. Pre-Cutover Verification

Run all local checks before deploying to HMG:

```bash
just ci-rust
just test-parity
cargo build --release --locked -p finance-web -p finance-jobs
```

Verify `.env.homolog` contains the required Kamal variables (`KAMAL_REGISTRY_PASSWORD`, `POSTGRES_PASSWORD`, `SECRET_KEY_BASE` — used automatically by `AppConfig` as `jwt_secret`), and confirm `config/deploy.homolog.yml` specifies:

- `builder.dockerfile: Dockerfile.homolog`
- `BIND_HOST: 0.0.0.0` and `PORT: 3000`
- `STORAGE_ROOT: /rails/storage`
- `APP_ENV: homolog` / `RAILS_ENV: homolog`
- `POSTGRES_DATABASE: finance_homolog`

---

## 2. Schema Mirror & Backup Safety

1. Take a pre-cutover logical backup of `finance_homolog` on the HMG server before deploying:
   ```bash
   ssh root@<hmg-host> 'docker exec financerb-homolog-db pg_dump -U postgres -Fc finance_homolog > /root/finance_homolog_pre_orochimaru.dump'
   ```
2. Verify any Rails schema migrations pending on `finance_homolog` have already been applied cleanly so `verify_schema_contract` passes on startup.

---

## 3. Deploy Rust Single-Binary Container to HMG

```bash
bin/kamal-homolog deploy
```

What happens inside the container (`Dockerfile.homolog` + `bin/homolog-entrypoint`):

1. `web/dist` (React + shadcn/ui + Workbox PWA) is compiled and embedded into `/usr/local/bin/finance-web` via `rust-embed`.
2. `bin/homolog-entrypoint` starts `/usr/local/bin/finance-jobs` (async OCR / reminders worker with `tesseract-ocr` `por+eng` + `poppler-utils`) alongside `/usr/local/bin/finance-web` on `0.0.0.0:3000` running as UID/GID `1000:1000` (`rails`).
3. Kamal proxy polls `GET /up` on port `3000`, which checks PostgreSQL connectivity (`SELECT 1`) and switches traffic to the Rust container once `200 OK { "status": "ready", "database": "ok" }` returns.

---

## 4. Post-Deploy Smoke Checklist

- `curl -fsS https://homolog.30fev.com/up` returns `{"status":"ready","database":"ok"}`.
- Sign in at `https://homolog.30fev.com` using an existing Rails-created user (`bcrypt` parity + `/api/v1/auth/me` context resolution).
- Inspect an existing attachment stored under `financerb_homolog_storage:/rails/storage` (`<ab>/<cd>/<key>` ActiveStorage layout).
- Verify cash/card ledger filters, billing reference rollover, and monthly analysis totals against historical records.
- Queue a sample receipt OCR / NF-e XML draft and verify background completion via `bin/kamal-homolog logs`.

---

## 5. Instant Rollback Procedure

If an anomaly is observed on HMG:

```bash
bin/kamal-homolog rollback <previous-rails-version>
```

Because no destructive schema changes are made on cutover, rolling back to the prior Rails HMG container restores Rails serving `finance_homolog` and `financerb_homolog_storage` immediately.

---

## 6. Sprint 7 Handoff

With `OROCHIMARU-01` through `OROCHIMARU-08` complete on `homolog.30fev.com`, Sprint 7 resumes product delivery directly on the Rust + React + Tauri v2 stack starting with **NARUTO-06 (Consolidated Balance Dashboard)**.
