# Sprint 7 Backlog — Ideas

## 1. Profile Preference: Region & Time Format (24h vs 12h)
- **Context**: In `orochimaru-13`, `DatetimePickerInput` (`showTime`) uses a 24-hour `HH:MM` text input (`23:59`) matching Rails `Views::Shared::DatetimeInput` because native `<input type="time">` renders 12-hour AM/PM in `en-US` browser locales and blocks direct `23:59` entry.
- **Why deferred**: While Rails and Rust share the PostgreSQL schema contract (`user_preferences`), adding a new preference column (`region` or `time_format`) is out of scope for the current parity sprint.
- **Proposed Sprint 7 work**:
  - Add `time_format` (`"24h"` / `"12h"`) or `region` (`"br"` / `"us"` / `"iso"`) to `user_preferences` (defaulting to `"24h"`).
  - Expose it in `/settings` (`Profile - Me` preferences) and propagate it to `DatetimePickerInput`, date/time table formatters, and `CurrencyInput` decimal separator defaults.

## 2. Cross-User Live SSE Invalidation
- **Context**: Today only Conversations subscribes to `/api/v1/conversations/stream` for real-time cross-user updates. When a friend creates, edits, or pays a shared transaction (`CashTransaction` / `CardTransaction` / actionable message / shared paid-state sync), the other user's open ledger tabs only update on window focus (after `staleTime`) or by re-clicking the active tab.
- **Why deferred**: Cross-user live invalidation is outside the current parity pass, and its runtime cost on both host and client is negligible when reusing the existing Tokio broadcast SSE channel.
- **Proposed Sprint 7 work**:
  - Reuse the **single** per-tab `/api/v1/conversations/stream` SSE connection (no extra streams per page).
  - Emit lightweight JSON invalidation pings (e.g., `cash_changed`, `card_changed`, `conversation_changed`) to the affected friend's user channel when shared writes, actionable messages, or paid-state syncs commit.
  - Subscribe at the app shell level and call `queryClient.invalidateQueries` only for the specific affected query keys (e.g., `cash_installments`, `card_installments`, `conversations`, `due-payments`) so open `#new`/`#edit` forms keep their local draft state without disruption.

## 3. Web Push (VAPID) Delivery in `finance-jobs --due-payments`
- **Context**: `finance-jobs --due-payments` already sends localized EN/PT-BR HTML + plain-text email digests via SMTP, and push subscription CRUD plus `/api/v1/reminders/due_payments` are already implemented in Rust.
- **Why deferred**: Email reminders cover the production cutover; VAPID Web Push dispatch is not a blocker for migrating off Rails.
- **Proposed Sprint 7 work**:
  - Add VAPID key configuration (`VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT`) to `AppConfig` and `.kamal/secrets`.
  - Dispatch Web Push payloads (and clean up expired subscriptions) alongside the email digest inside `finance-jobs --due-payments`.

## 4. Self-Updating Desktop Apps (Tauri Updater)
- **Context**: Today desktop installers (`.deb`, `.AppImage`, `.exe`) and the Android APK are published to GitHub Releases manually via `make deploy-rust`, and users must download and reinstall each new version.
- **Proposed Sprint 7 work**:
  - Add `tauri-plugin-updater` and `tauri-plugin-process` to `src-tauri` (plus JS bindings in `web/`).
  - Generate a Tauri signing keypair, store `TAURI_SIGNING_PRIVATE_KEY` (and optional password) securely, and add the public key + GitHub Releases `latest.json` endpoint to `src-tauri/tauri.conf.json`.
  - Update `bin/desktop-release` (and `.github/workflows/rust_ci.yml`) to emit signed updater artifacts (`.sig`) and upload `latest.json` alongside each release.
  - Check for updates on desktop startup (and/or from Settings) and prompt the user to install and relaunch.

## 5. Retire Legacy Rails App & Files
- **Context**: Automatic Rails CI (`.github/workflows/continuous_integration.yml`) has been switched to manual `workflow_dispatch` now that Rust parity and scheduled jobs (`--daily-backup`, `--due-payments`) are complete.
- **Why deferred**: Keep legacy Rails files intact as a fallback until the Rust production deployment on `30fev.com` runs cleanly for a few days.
- **Proposed Sprint 7 work**:
  - Remove `app/`, `config/routes.rb`, `Gemfile*`, Rails `Dockerfile`, `.github/workflows/continuous_integration.yml`, and Rails-only scripts/rake tasks once production stability is confirmed.
