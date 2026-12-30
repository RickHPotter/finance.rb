.PHONY: help api web worker desktop tauri dev dev-web dev-worker dev-desktop \
	build-web build-desktop build-api build test migrate \
	desktop-linux desktop-windows desktop-android desktop-all desktop-publish \
	kamal kamal-homolog kamal-rust deploy-rust deploy-homolog \
	prod-backup homolog-refresh refresh-from-prod dev-refresh-homolog dev-refresh-prod

help:
	@echo "Development Targets:"
	@echo "  make api                 Run Rust API server (127.0.0.1:3016)"
	@echo "  make web                 Run React + Vite web dev server (localhost:5173)"
	@echo "  make worker              Run Rust background job worker"
	@echo "  make desktop             Run Tauri v2 desktop dev app (alias: make tauri)"
	@echo "  make dev                 Run API + Web frontend together (alias: make dev-web)"
	@echo "  make dev-worker          Run API + Job worker + Web frontend together"
	@echo "  make dev-desktop         Run API + Tauri desktop frontend together"
	@echo "  make build-web           Build React + PWA bundle into web/dist"
	@echo "  make build-api           Build release Rust API binary"
	@echo "  make build-desktop       Build Tauri desktop installers"
	@echo "  make build               Build web/dist and release API binary"
	@echo "  make test                Run Rust workspace, Web Vitest, and Tauri tests"
	@echo "  make migrate             Run pending Rust SQLx database migrations"
	@echo ""
	@echo "Desktop Release Targets:"
	@echo "  make desktop-linux       Build Linux (.deb, .AppImage) [API_URL=...] [PUBLISH=vX.Y.Z]"
	@echo "  make desktop-windows     Build/fetch Windows (.exe) [LOCAL=1] [API_URL=...] [PUBLISH=vX.Y.Z]"
	@echo "  make desktop-android     Build Android APK locally [API_URL=...] [PUBLISH=vX.Y.Z]"
	@echo "  make desktop-all         Build/fetch Linux + Windows + Android [LOCAL=1] [API_URL=...] [PUBLISH=vX.Y.Z]"
	@echo "  make desktop-publish     Upload dist/desktop/*/* to GitHub Release TAG=vX.Y.Z"
	@echo ""
	@echo "Deploy & Ops Targets:"
	@echo "  make deploy-rust         Build/publish Linux + Windows + Android APK then deploy rust.30fev.com"
	@echo "                           [RELEASE_MODE=new|amend] [RELEASE_TAG=vX.Y.Z] [API_URL=...] [SKIP_DESKTOP_RELEASE=1]"
	@echo "  make deploy-homolog      Deploy Rails homolog environment"
	@echo "  make kamal               Run Kamal for prod (CMD='logs')"
	@echo "  make kamal-homolog       Run Kamal for homolog (CMD='app stop')"
	@echo "  make kamal-rust          Run Kamal for rust (CMD='logs')"
	@echo "  make prod-backup         Snapshot production DB + ActiveStorage locally"
	@echo "  make homolog-refresh     Refresh homolog DB from production"
	@echo "  make refresh-from-prod   Refresh both local dev and homolog DBs from production"
	@echo "  make dev-refresh-homolog Refresh local dev DB + storage from homolog"
	@echo "  make dev-refresh-prod    Refresh local dev DB + storage from production"

api:
	cargo run -p finance-web

web:
	npm --prefix web run dev

worker:
	cargo run -p finance-jobs

desktop: tauri

tauri:
	cargo tauri dev

dev: dev-web

dev-web:
	@bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & npm --prefix web run dev & wait'

dev-worker:
	@bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & cargo run -p finance-jobs & npm --prefix web run dev & wait'

dev-desktop:
	@bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & cargo tauri dev & wait'

build-web:
	npm --prefix web run build

build-api:
	cargo build --release -p finance-web

build-desktop:
	cargo tauri build

desktop-linux:
	bin/desktop-release linux $(if $(PUBLISH),--publish $(PUBLISH)) $(API_URL)

desktop-windows:
	bin/desktop-release windows $(if $(LOCAL),--local) $(if $(PUBLISH),--publish $(PUBLISH)) $(API_URL)

desktop-android:
	bin/desktop-release android $(if $(PUBLISH),--publish $(PUBLISH)) $(API_URL)

desktop-all:
	bin/desktop-release all $(if $(LOCAL),--local) $(if $(PUBLISH),--publish $(PUBLISH)) $(API_URL)

desktop-publish:
	bin/desktop-release publish $(TAG)

deploy-rust:
	RELEASE_MODE="$(RELEASE_MODE)" RELEASE_TAG="$(RELEASE_TAG)" SKIP_DESKTOP_RELEASE="$(SKIP_DESKTOP_RELEASE)" API_URL="$(API_URL)" bin/kamal-rust deploy

deploy-homolog:
	bin/kamal-homolog deploy

kamal:
	kamal $(CMD)

kamal-homolog:
	bin/kamal-homolog $(CMD)

kamal-rust:
	bin/kamal-rust $(CMD)

prod-backup:
	bin/prod-backup

homolog-refresh:
	bin/homolog-refresh --force

refresh-from-prod: dev-refresh-prod homolog-refresh

dev-refresh-homolog:
	bin/dev-refresh-from-homolog --force

dev-refresh-prod:
	bin/dev-refresh-from-prod --force

build: build-web build-api

migrate:
	cargo run -p finance-web -- --migrate

test:
	cargo test --workspace
	cargo clippy --workspace --all-targets -- -D warnings
	npm --prefix web run test
	npm --prefix web run typecheck
	cargo test --manifest-path src-tauri/Cargo.toml
