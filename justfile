set dotenv-load := true

default:
  @just --list

dev-api:
  cargo run -p finance-web

dev-worker:
  cargo run -p finance-jobs

dev-web:
  npm --prefix web run dev

dev-tauri:
  cargo tauri dev

dev-all:
  bash -c 'trap "kill 0" EXIT INT TERM; cargo run -p finance-web & cargo run -p finance-jobs & npm --prefix web run dev & wait'

build-web:
  npm --prefix web run build

build-api: build-web
  cargo build --release -p finance-web -p finance-jobs

build-desktop: build-web
  cargo tauri build

test-rust:
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings

test-parity:
  cargo test -p finance-web --test parity_suite

test-web:
  npm --prefix web run test
  npm --prefix web run typecheck

test-tauri:
  cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
  cargo test --manifest-path src-tauri/Cargo.toml

ci-rust: build-web test-rust test-web test-tauri
