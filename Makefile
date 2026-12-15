.PHONY: help api web desktop tauri dev dev-web dev-desktop build-web build-desktop build-api build test

help:
	@echo "Targets:"
	@echo "  make api           Run Rust API server (127.0.0.1:3016)"
	@echo "  make web           Run React + Vite web dev server (localhost:5173)"
	@echo "  make desktop       Run Tauri v2 desktop dev app (alias: make tauri)"
	@echo "  make dev           Run API + Web frontend together (alias: make dev-web)"
	@echo "  make dev-desktop   Run API + Tauri desktop frontend together"
	@echo "  make build-web     Build React + PWA bundle into web/dist"
	@echo "  make build-api     Build release Rust API binary"
	@echo "  make build-desktop Build Tauri desktop installers"
	@echo "  make build         Build web/dist and release API binary"
	@echo "  make test          Run Rust workspace, Web Vitest, and Tauri tests"

api:
	cargo run -p finance-web

web:
	npm --prefix web run dev

desktop: tauri

tauri:
	cargo tauri dev

dev: dev-web

dev-web:
	@bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & npm --prefix web run dev & wait'

dev-desktop:
	@bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & cargo tauri dev & wait'

build-web:
	npm --prefix web run build

build-api:
	cargo build --release -p finance-web

build-desktop:
	cargo tauri build

build: build-web build-api

test:
	cargo test --workspace
	cargo clippy --workspace --all-targets -- -D warnings
	npm --prefix web run test
	npm --prefix web run typecheck
	cargo test --manifest-path src-tauri/Cargo.toml
