set dotenv-load := true

default:
  @just --list

dev-api:
  cargo run -p finance-web

dev-web:
  npm --prefix web run dev

dev-tauri:
  cargo run --manifest-path src-tauri/Cargo.toml

build-web:
  npm --prefix web run build

test-rust:
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings

test-web:
  npm --prefix web run test
  npm --prefix web run typecheck

test-tauri:
  cargo test --manifest-path src-tauri/Cargo.toml

ci-rust: test-rust test-web test-tauri
