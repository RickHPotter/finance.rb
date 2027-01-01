# OROCHIMARU-17 — Production Cutover & Rollback Runbook

## Deployment Topology (Parallel Cutover on Single VPS)

| Runtime | Domain | Kamal Config | Dockerfile | Database | Storage Volume |
| --- | --- | --- | --- | --- | --- |
| Rails (existing prod) | `30fev.com` | `config/deploy.yml` | `Dockerfile` | `financerb-db` / `finance` | `financerb_storage:/rails/storage` |
| Rust + React (new) | `rust.30fev.com` | `config/deploy.rust.yml` | `Dockerfile.rust` | `financerb-homolog-db` / `finance_homolog` | `financerb_homolog_storage:/rails/storage` |
| Homolog (to stop) | `homolog.30fev.com` | `config/deploy.homolog.yml` | `Dockerfile.homolog` | `financerb-homolog-db` / `finance_homolog` | `financerb_homolog_storage:/rails/storage` |

Rust (`rust.30fev.com`) runs against the isolated homolog database (`financerb-homolog-db` / `finance_homolog`) and ActiveStorage disk volume (`financerb_homolog_storage:/rails/storage`) so production (`30fev.com`) remains untouched until final cutover. `config/deploy.yml` stays untouched on Rails so rollback is immediate.

---

## 1. Pre-Cutover Checklist & Backup

1. Ensure `.env.homolog` has `POSTGRES_PASSWORD`, `SECRET_KEY_BASE`, and `KAMAL_REGISTRY_PASSWORD` set (or create `.env.rust` with overrides).
2. Confirm DNS has an `A` record pointing `rust.30fev.com` to `187.77.32.15`.
3. Take a timestamped read-only snapshot of both PostgreSQL and ActiveStorage before touching any container:

```bash
bin/prod-backup
```

This writes `tmp/backups/<timestamp>/db.sql.gz` and `tmp/backups/<timestamp>/storage.tar.gz` locally (gitignored).

---

## 2. Turn Off Homolog

Stop the homolog app container so resources on `187.77.32.15` are freed before launching `rust.30fev.com`:

```bash
bin/kamal-homolog app stop
```

Optional later cleanup (only after verifying you no longer need `finance_homolog`):

```bash
bin/kamal-homolog remove
```

---

## 3. Deploy Rust + React to `rust.30fev.com`

Run `deploy` (not `setup`, since the VPS, Docker, proxy, and DB accessories are already bootstrapped):

```bash
bin/kamal-rust deploy
```

What runs inside the container:
- `bin/rust-entrypoint` verifies `${STORAGE_ROOT}` (`/rails/storage`) exists and is writable by `rails` (`1000:1000`).
- Starts `finance-jobs` (async OCR + orphaned blob cleanup) unless `FINANCE_DISABLE_WORKER=true`.
- Starts `finance-web` (API + embedded `web/dist` SPA) on `0.0.0.0:3000`.
- Kamal proxy checks `GET /up` (verifies PostgreSQL connectivity and that `STORAGE_ROOT` is a present directory).

---

## 4. Post-Deploy Verification

```bash
# 1. Health & readiness probes (expect 200, database: "ok", storage: "ok")
curl -fsS https://rust.30fev.com/up | jq .
curl -fsS https://rust.30fev.com/api/v1/health | jq .
curl -fsS https://rust.30fev.com/api/v1/readiness | jq .

# 2. Container logs & one-off worker pass
bin/kamal-rust logs
bin/kamal-rust worker-once
```

In the browser on `https://rust.30fev.com`:
1. Sign in and verify existing data matches `https://30fev.com`.
2. Open an existing card/cash transaction with an attachment and confirm `GET /api/v1/attachments/{id}` downloads cleanly from `financerb_storage`.
3. Open **Status** (`/status`) and run **HealthCheck** diagnostics.
4. Create/edit a test transaction and verify it appears in **Audits** (`/audits`) and on `https://30fev.com`.

---

## 5. Final Cutover (Promoting Rust to `30fev.com`)

Once `rust.30fev.com` has been validated in parallel:
1. Point `config/deploy.rust.yml` `proxy.host` (and `APP_HOST`) to `30fev.com` (or switch DNS / Kamal proxy routing from Rails to Rust).
2. Stop the Rails web container (`bin/kamal app stop`) once all traffic is on Rust.
3. Keep `config/deploy.yml` and `Dockerfile` intact for emergency rollback.

---

## 6. Rollback to Rails

Because both runtimes share the same PostgreSQL schema and ActiveStorage disk volume:

1. Re-enable/redeploy Rails if stopped:
   ```bash
   bin/kamal app start
   # or if removed:
   bin/kamal deploy
   ```
2. Stop the Rust container if needed:
   ```bash
   bin/kamal-rust app stop
   ```
3. Verify `https://30fev.com/up` returns `200`.
4. Only restore from `tmp/backups/<timestamp>/` if data corruption occurred.

---

## 7. Optional Future Scaling: Object Storage (S3 / Cloudflare R2)

For single-VPS deployment, `LocalBlobStore` backed by `financerb_storage:/rails/storage` is production-ready and keeps 100% drop-in compatibility with Rails ActiveStorage.

If you later scale to multiple stateless replicas:
1. Create a private S3 or Cloudflare R2 bucket with lifecycle rules and an IAM token scoped to that bucket.
2. Sync existing blobs from `financerb_storage` into the bucket preserving the Rails key path (`<key[0..2]>/<key[2..4]>/<key>` or flat `<key>` matching the chosen backend).
3. Add an `object_store::aws::AmazonS3Builder` backend in `crates/fiscal` selected via env (e.g. `STORAGE_BACKEND=s3`, `S3_BUCKET`, `S3_ENDPOINT`, `S3_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`) while keeping `LocalBlobStore` as the default.
4. Keep `active_storage_blobs` / `active_storage_attachments` metadata unchanged and update `service_name` if moving permanently off local disk.
