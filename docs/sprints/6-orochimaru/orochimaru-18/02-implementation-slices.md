# OROCHIMARU-18 — Implementation Slices

## Status

Slices 1–5 completed, verified, and deployed (`v0.3.0`; PR `#125` CI passing). Remaining desktop/Android follow-up tasks are tracked below.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Desktop UX & Self-Updater (`F11` fullscreen + Linux/Windows Tauri v2 updater) | Done (`0573fab9`, `93923e1d`) |
| Slice 2 | UI & Embedded Asset Fixes (shorter footer + percent-decode cat avatars in `spa.rs`) | Done |
| Slice 3 | Shared & Public Ledger Books (`/lalas`, `/shared/:share_token`, `/internal/:entity_public_id`, legacy external routes, `ledger_shares`) | Done |
| Slice 4 | Profile Preference: Region & Time Format (24h vs 12h) | Done |
| Slice 5 | Cross-User Live SSE Invalidation | Done |

## Remaining / Follow-Up Tasks

### 1. Android APK Build & Keystore Sync (Other PC / CI)
- See [03-android-keystore-and-ci-runbook.md](03-android-keystore-and-ci-runbook.md) for copying `~/.config/finance-android/` from the other PC, installing Rust Android targets locally, and wiring the `android-release` job in `.github/workflows/rust_ci.yml`.

### 2. Merge PR #125 & Close Sprint 5 Project
- Merge PR `#125` into `main` (closes `#107`–`#124`) and close `Finance Kanban - Sprint Naruto #5` (Project `#7`, 0 unfinished items remaining).

## Completed Follow-Up Fixes

- **`cash_transactions#index` Investment ordering**: `Investment` rollup `CashTransaction` rows always sort first within each `ref_month_year`, regardless of other transactions' date/time (both `asc` and `desc`).
- **Tauri desktop windowing & UX polish**: Explicit window flags (`resizable`, `maximizable`, `minimizable`, `closable`, `decorations`, `center`), `tauri-plugin-window-state`, `tauri-plugin-single-instance`, window commands (`toggle_maximize`, `minimize_window`, `exit_fullscreen`, `quit_app`), desktop shortcuts (`Escape`, `F5`/`Ctrl+R`, `Alt+Left`/`Right`, `Ctrl+Q`, `Meta+ArrowUp`), and manual "Check for updates" button in the desktop footer.
