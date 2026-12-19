# OROCHIMARU-17 — Production Deployment & Cutover: Contract

## Status

Completed (repo config, readiness/CORS hardening, tests, and cutover runbook ready; remote Kamal deploy & cutover executed by user).

## Goal

Prepare and execute production deployment of the Rust + React (`finance-web` + `finance-jobs` + embedded SPA) stack alongside/replacing the Rails production runtime, with zero data loss and full compatibility for existing PostgreSQL data and ActiveStorage disk assets.

## Asset & Attachment Storage (`STORAGE_ROOT` / ActiveStorage Compatibility)

- **Drop-in Rails ActiveStorage Disk compatibility**:
  - Rust reads and writes the exact same `active_storage_blobs` and `active_storage_attachments` tables (`service_name = "local"`) using the Rails Disk sharded directory layout (`<STORAGE_ROOT>/<key[0..2]>/<key[2..4]>/<key>`) and MD5 checksums.
  - Files uploaded by Rails (receipts, fiscal attachments, user profile avatars) can be served by Rust and vice versa.
  - Downloads are gated behind authenticated `GET /api/v1/attachments/{id}` with record ownership checks so private receipts and profile pictures are never exposed publicly on disk.
- **Persistent volume requirement**:
  - Mount a persistent volume in production and set `STORAGE_ROOT` to the same persistent directory Rails uses (e.g., `/rails/storage` or the host storage volume) so container redeploys do not wipe uploaded receipts or profile pictures.
- **Single-node disk vs. multi-replica / object storage (S3 / Cloudflare R2)**:
  - `LocalBlobStore` (`object_store::local::LocalFileSystem`) is production-ready for single-VPS / single-container deployments backed by a persistent volume.
  - If scaling to multiple stateless replicas or moving off local disk to S3 or Cloudflare R2, swap the `object_store` backend to S3/R2 while keeping the same PostgreSQL `active_storage_*` metadata contract and migrating existing blobs from `STORAGE_ROOT`.
- **Follow-up note (Profile Avatars)**:
  - Uploaded `UserProfile` `avatar` attachments currently display on `Profile - Me` (`/profile`). Optionally wire uploaded `UserProfile` avatars into Conversations / Entities / header before or after cutover (currently those views use the static `/avatars/...` set).

## Core Production Deployment Checklist

- **Parallel Cutover Architecture (`rust.30fev.com` alongside `30fev.com`)**:
  - `config/deploy.yml` and `Dockerfile` remain on Rails (`30fev.com`) for zero-risk parallel validation and instant rollback.
  - `config/deploy.rust.yml`, `Dockerfile.rust`, `bin/rust-entrypoint`, and `bin/kamal-rust` deploy the Rust + React stack (`finance-web` + `finance-jobs` + embedded `web/dist` SPA) to `rust.30fev.com` against the isolated homolog DB/storage (`financerb-homolog-db` / `finance_homolog` and `financerb_homolog_storage:/rails/storage`) until final cutover.
  - Homolog (`homolog.30fev.com`) is stopped before launching `rust.30fev.com`. See [`03-production-cutover-and-rollback-runbook.md`](03-production-cutover-and-rollback-runbook.md).
- **Runtime & Environment Contract**:
  - Configure `DATABASE_URL`, `JWT_SECRET`, `STORAGE_ROOT`, `POSTGRES_*`, and `RUST_LOG` securely in production secrets.
  - Run `finance-web` (API + embedded `web/dist` SPA) and `finance-jobs` (async OCR extraction + orphaned `active_storage_blobs` cleanup).
- **Reverse Proxy, TLS & SPA Routing**:
  - Terminate TLS at the reverse proxy, forward `/api/*` and SPA routes to `finance-web`, and verify `/api/v1/health` and `/api/v1/readiness` probes.
- **Database & Cutover Runbook**:
  - Take a pre-cutover PostgreSQL + `STORAGE_ROOT` snapshot, validate against homolog (`bin/dev-refresh-from-homolog` parity), and document rollback steps back to the Rails runtime if needed.
- **Desktop Release Artifacts**:
  - Verify Tauri v2 release bundles (`.deb`, `.AppImage`, `.exe`, `.msi`) from `.github/workflows/rust_ci.yml` `desktop-release` when tagging a release.
