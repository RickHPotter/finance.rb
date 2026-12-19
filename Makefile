.PHONY: help api web worker desktop tauri dev dev-web dev-worker dev-desktop build-web build-desktop build-api build test desktop-linux desktop-windows desktop-all

help:
	@echo "Targets:"
	@echo "  make api           Run Rust API server (127.0.0.1:3016)"
	@echo "  make web           Run React + Vite web dev server (localhost:5173)"
	@echo "  make worker        Run Rust background job worker"
	@echo "  make desktop       Run Tauri v2 desktop dev app (alias: make tauri)"
	@echo "  make dev           Run API + Web frontend together (alias: make dev-web)"
	@echo "  make dev-worker    Run API + Job worker + Web frontend together"
	@echo "  make dev-desktop   Run API + Tauri desktop frontend together"
	@echo "  make build-web     Build React + PWA bundle into web/dist"
	@echo "  make build-api     Build release Rust API binary"
	@echo "  make build-desktop Build Tauri desktop installers"
	@echo "  make desktop-linux   Build Linux (.deb, .AppImage) installers (API_URL=...)"
	@echo "  make desktop-windows Build/fetch Windows (.exe, .msi) installers (API_URL=...)"
	@echo "  make desktop-all     Build/fetch Linux and Windows installers (API_URL=...)"
	@echo "  make build         Build web/dist and release API binary"
	@echo "  make test          Run Rust workspace, Web Vitest, and Tauri tests"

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
	bin/desktop-release linux $(API_URL)

desktop-windows:
	bin/desktop-release windows $(API_URL)

desktop-all:
	bin/desktop-release all $(API_URL)

build: build-web build-api

test:
	cargo test --workspace
	cargo clippy --workspace --all-targets -- -D warnings
	npm --prefix web run test
	npm --prefix web run typecheck
	cargo test --manifest-path src-tauri/Cargo.toml
