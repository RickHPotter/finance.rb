# Installation & Startup Guide

This branch (`feature/orochimaru-17`) adds a full **Rust + React + Tauri** implementation alongside the existing **Ruby on Rails** app. Very little changed in the Rails app compared to `main` (mostly `Dockerfile.homolog`, `Gemfile.lock`, `db/structure.sql`, deployment/ops scripts, and CI workflows). Both stacks share the same PostgreSQL schema (`db/structure.sql`) and local ActiveStorage directory (`storage/`).

---

## Architecture & Ports

| Component | Stack | Default URL / Port | Source |
| --- | --- | --- | --- |
| Rust API server (`finance-web`) | Rust, Axum, SQLx | `http://127.0.0.1:3016` | `crates/web` |
| Rust background worker (`finance-jobs`) | Rust, Tokio, SQLx | — (polls every 15s) | `crates/jobs` |
| React + Vite PWA (`web/`) | React 19, Vite 6, TypeScript | `http://localhost:5173` (proxies `/api` → `:3016`) | `web/` |
| Desktop / Android shell | Tauri v2 | Loads `http://localhost:5173` in dev, `web/dist` in build | `src-tauri/` |
| Legacy Rails web app | Rails 8.1, Hotwire, Phlex | `http://localhost:3000` (or `$PORT`) | `app/` |

> **Important:** `finance-web` embeds `web/dist` at compile time via `rust-embed` (`crates/web/src/spa.rs`). Build the React bundle (`npm --prefix web run build`) **before** building or running `finance-web` for the first time.

---

## 1. Prerequisites

### Required for Rust + React
- **PostgreSQL** (16 or 17) running locally
- **Rust toolchain** (stable, Rust 2024 edition — requires a recent stable such as `1.101+` via [rustup](https://rustup.rs); older toolchains like `1.91.1` fail on `Option::map_or_default`)
- **Node.js** (22 recommended; matches Docker and CI) and **npm**
- **make** (or optionally **just** if you prefer `justfile` targets)

### Optional: OCR & PDF Receipt Import (`finance-jobs`)
Required only if you process scanned receipts or PDFs through the background worker:

```bash
# Ubuntu / Debian
sudo apt-get install -y poppler-utils tesseract-ocr tesseract-ocr-por tesseract-ocr-eng
```

### Optional: Tauri v2 Desktop (Linux)
```bash
# Ubuntu / Debian
sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
cargo install tauri-cli --version "^2" --locked
```

### Optional: Tauri v2 Android APK
- JDK 17+ (`JAVA_HOME`)
- Android SDK Command-Line Tools (`ANDROID_HOME`) and Android NDK (`ANDROID_NDK_HOME`)
- Rust Android targets:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
  ```

### Optional: Legacy Ruby on Rails Stack
- **Ruby** `4.0.10` (see `.ruby-version`) and **Bundler**
- **Yarn** (for `yarn build` / esbuild asset watching)
- **PostgreSQL** (16 or 17)

---

## 2. Environment Configuration

If `.env` does not exist yet, copy `.env.example` and fill in your local PostgreSQL credentials:

```bash
cp .env.example .env
```

Environment variables read by the Rust binaries (`crates/db/src/config.rs`):

| Variable | Default | Notes |
| --- | --- | --- |
| `APP_ENV` / `RAILS_ENV` | `development` | `development`, `test`, `homolog`, or `production`. Automatically appends `_development` / `_test` to `POSTGRES_DATABASE` to match `config/database.yml`. |
| `BIND_HOST` | `127.0.0.1` | Bind address for `finance-web`. |
| `PORT` | `3016` | Listening port for `finance-web` (matches Vite proxy). |
| `DATABASE_URL` | — | Optional full Postgres URL; overrides `POSTGRES_*` variables when set. |
| `POSTGRES_HOST` | `127.0.0.1` | PostgreSQL host. |
| `POSTGRES_PORT` | `5432` | PostgreSQL port. |
| `POSTGRES_USERNAME` | *(required)* | PostgreSQL user. |
| `POSTGRES_PASSWORD` | `""` | PostgreSQL password. |
| `POSTGRES_DATABASE` | *(required)* | Base database name (e.g. `finance` → `finance_development`). |
| `JWT_SECRET` | dev fallback | Falls back to `SECRET_KEY_BASE`. Required in `homolog`/`production`; dev/test falls back to an insecure placeholder. |
| `STORAGE_ROOT` | `storage` | ActiveStorage-compatible blob root (`tmp/storage` in `test`). |
| `RUST_LOG` | `info,finance_web=debug,sqlx=warn` | Tracing filter for logs. |
| `SPA_DIST_DIR` | `web/dist` | Optional filesystem path to serve the built SPA from instead of the embedded bundle. |
| `APP_HOST` | — | Added to allowed CORS origins in `homolog`/`production`. |
| `CORS_ALLOWED_ORIGINS` | — | Comma-separated extra CORS origins in `homolog`/`production`. |
| `VITE_API_BASE_URL` | `""` | Frontend API base URL (leave unset in dev so Vite proxies `/api`; set for Tauri/Android builds targeting a remote server). |

---

## 3. Database Setup

Both Rails and Rust expect the same PostgreSQL schema defined in `db/structure.sql`. Both `finance-web` and `finance-jobs` verify required tables and columns on startup (`verify_schema_contract`).

### Option A: Using Rails (creates dev, queue, cache, cable, and test databases)
```bash
bundle install
bin/rails db:prepare
```

### Option B: Directly with `psql` (no Ruby required)
```bash
set -a && source .env && set +a
createdb -h "${POSTGRES_HOST:-127.0.0.1}" -U "$POSTGRES_USERNAME" "${POSTGRES_DATABASE}_development"
PGPASSWORD="$POSTGRES_PASSWORD" psql -h "${POSTGRES_HOST:-127.0.0.1}" -U "$POSTGRES_USERNAME" \
  -d "${POSTGRES_DATABASE}_development" -v ON_ERROR_STOP=1 -f db/structure.sql
```

For running Rust tests, also create and load `${POSTGRES_DATABASE}_test`:
```bash
createdb -h "${POSTGRES_HOST:-127.0.0.1}" -U "$POSTGRES_USERNAME" "${POSTGRES_DATABASE}_test"
PGPASSWORD="$POSTGRES_PASSWORD" psql -h "${POSTGRES_HOST:-127.0.0.1}" -U "$POSTGRES_USERNAME" \
  -d "${POSTGRES_DATABASE}_test" -v ON_ERROR_STOP=1 -f db/structure.sql
```

---

## 4. Install & Build (Rust + React)

```bash
# 1. Install frontend dependencies and build web/dist (required before compiling finance-web)
npm --prefix web ci
npm --prefix web run build

# 2. Build Rust API and background worker (debug build; faster for dev)
cargo build -p finance-web -p finance-jobs
```

For a release build of the web bundle and API binary:
```bash
make build
# Or to include the release worker binary too (if `just` is installed):
just build-api
```

---

## 5. Starting Everything (Rust + React)

### Development Mode (Recommended)

Run the Rust API + React Vite dev server together:
```bash
make dev
```

Or run the Rust API + background job worker + React Vite dev server together:
```bash
make dev-worker
```

Open:
- Frontend (Vite with hot reload): `http://localhost:5173`
- API health check: `http://127.0.0.1:3016/api/v1/health`
- API readiness (DB + storage): `http://127.0.0.1:3016/api/v1/readiness`

### Individual Services

```bash
make api      # cargo run -p finance-web  (127.0.0.1:3016)
make web      # npm --prefix web run dev  (localhost:5173)
make worker   # cargo run -p finance-jobs (polls every 15s)
```

Run a single worker pass and exit:
```bash
cargo run -p finance-jobs -- --once
```

### Single-Binary Mode (No Vite Dev Server)
After running `npm --prefix web run build`, `finance-web` serves the built SPA directly:
```bash
cargo run -p finance-web
# Open http://127.0.0.1:3016
```

### With `just` or `foreman`
If you have `just` installed:
- `just dev-all` — API + worker + web
- `just dev-api` / `just dev-worker` / `just dev-web` / `just dev-tauri`

If you have `foreman` installed:
- `foreman start -f Procfile.rust.dev`

---

## 6. Starting the Legacy Ruby on Rails App

```bash
bundle install
yarn install          # requires yarn
bin/rails db:prepare
bin/dev               # runs Procfile.dev: Rails, bin/jobs, Tailwind watch, esbuild watch
```

Note: `bin/dev` defaults `PORT` to `3000`. If `.env` sets `PORT=3016`, pass `PORT=3000 bin/dev` when running alongside the Rust API.

---

## 7. Desktop & Mobile (Tauri v2)

After installing the optional Tauri prerequisites:

```bash
# Development
make dev-desktop      # runs finance-web + cargo tauri dev
make desktop          # runs cargo tauri dev only

# Release installers
make build-desktop    # cargo tauri build
make desktop-linux    # .deb + .AppImage into dist/desktop/linux/
make desktop-android  # Android APK into dist/desktop/android/
make desktop-windows  # dispatches CI or uses --local via LOCAL=1
```

See `bin/desktop-release --help` for `API_URL` and `--publish` options.

---

## 8. Running with Docker

`Dockerfile.rust` builds `web/dist`, compiles release `finance-web` and `finance-jobs` binaries, and bundles `poppler-utils` and `tesseract-ocr` (`por` + `eng`):

```bash
docker build -f Dockerfile.rust -t finance-rust .
docker run --rm -p 3000:3000 \
  -e APP_ENV=production \
  -e POSTGRES_HOST=host.docker.internal \
  -e POSTGRES_DATABASE=finance_development \
  -e POSTGRES_USERNAME=postgres \
  -e POSTGRES_PASSWORD=your_password \
  -e SECRET_KEY_BASE=change-me-to-a-long-secret \
  -v "$(pwd)/storage:/rails/storage" \
  finance-rust
```

Production deployment uses Kamal (`config/deploy.rust.yml`, `bin/kamal-rust`). See `docs/sprints/6-orochimaru/orochimaru-17/03-production-cutover-and-rollback-runbook.md` for the cutover and rollback runbook.

---

## 9. Running Tests & Checks

```bash
# Everything (Rust tests, Clippy, Web Vitest, TypeScript check, Tauri tests)
make test

# Individual suites
npm --prefix web run typecheck
npm --prefix web run test
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --manifest-path src-tauri/Cargo.toml

# Legacy Rails
bin/rspec
bin/ci
```

Note: Rust integration tests expect `finance_test` (with `db/structure.sql` loaded) and `APP_ENV=test` (or `.env.test`).

---

## 10. Troubleshooting

- **`error[E0658]: use of unstable library feature 'result_option_map_or_default'`:** Your Rust toolchain is too old. Run `rustup update stable`.
- **`rust-embed` compile error on `../../web/dist`:** Run `npm --prefix web run build` before `cargo build` or `cargo run -p finance-web`.
- **Schema contract verification failed on startup:** Your local database is missing tables or columns from `db/structure.sql`. Run `bin/rails db:prepare` or load `db/structure.sql` into `${POSTGRES_DATABASE}_development`.
- **OCR fails in `finance-jobs`:** Install `poppler-utils`, `tesseract-ocr`, `tesseract-ocr-por`, and `tesseract-ocr-eng`.
- **Tauri Linux build fails (`webkit2gtk-4.1` / `appindicator3` not found):** Install `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.
- **Port `3016` or `5173` already in use:** Stop the existing process or override `PORT` in `.env` (if changing `PORT`, also update the proxy target in `web/vite.config.ts`).
- **`yarn: command not found` (Rails only):** Install Yarn (e.g. `corepack enable` or `npm install -g yarn`) before running `bin/dev` or `yarn build`.
