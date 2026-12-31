# OROCHIMARU-18 — Post-Cutover Polish, Shared Books & Live Sync: Contract

## Status

In Progress — Slice 1 (Desktop UX & Self-Updater) is done and pushed; Slices 2–5 are pending.

## Goal

Deliver the immediate post-cutover desktop/web improvements, restore shared & public ledger books (`/lalas`, `/shared/:share_token`, `/internal/:entity_public_id`, legacy external routes), fix embedded cat avatars and footer height, and pull forward the two deferred UX/sync items from Sprint 7 (Region & Time Format preferences, Cross-User Live SSE Invalidation).

## Scope

### Slice 1 — Desktop UX & Self-Updater (Done)
- Added `F11` fullscreen toggle command (`toggle_fullscreen`) and keyboard handler (`0573fab9`).
- Implemented Tauri v2 self-updater for Linux (`.AppImage`) and Windows (NSIS `.exe`) with `check_for_update` / `install_update`, `DesktopUpdateController`, `bin/generate-updater-manifest`, `bin/desktop-release` signing integration, and `.github/workflows/rust_ci.yml` manifest publishing (`93923e1d`).
- Closes former Sprint 7 Idea #4 (*Self-Updating Desktop Apps*).

### Slice 2 — UI & Embedded Asset Fixes (Pending)
- **Shorter footer**: Reduce vertical height/padding of `web/src/components/AppFooter.tsx` while preserving controls and readability.
- **Missing cat avatars in `/entities/new`**: `crates/web/src/spa.rs` looks up `uri.path()` directly in `EmbeddedSpaAssets::get(...)` without percent-decoding `%20`, causing avatar filenames containing spaces (e.g., `avatars/cats/animal (1).png`) to fall back to `index.html`. Percent-decode the request path before embedded asset lookup (with safe path validation) and add regression tests.

### Slice 3 — Shared & Public Ledger Books (Pending)
- Port Rails `app/controllers/ledgers/*` and `ledger_shares` functionality to Rust + React:
  - `/lalas` (public alias book)
  - `/shared/:share_token` (token-gated external shared book)
  - `/internal/:entity_public_id` (authenticated internal entity book)
  - `/:user_slug/external/:entity_slug` (legacy external compatibility routes)
  - `ledger_shares` create / rotate / revoke actions on Entities.
- Preserve existing `ledger_shares` PostgreSQL schema, `token_digest` SHA-256 verification, revocation semantics, and `access_count` tracking.

### Slice 4 — Profile Preference: Region & Time Format (24h vs 12h) (Pending)
- Moved from Sprint 7 Idea #1.
- Add `time_format` (`"24h"` / `"12h"`) or `region` (`"br"` / `"us"` / `"iso"`) to `user_preferences` (defaulting to `"24h"`).
- Expose the preference in `/settings` (`Profile - Me`) and propagate it to `DatetimePickerInput`, date/time table formatters, and `CurrencyInput` decimal separator defaults.

### Slice 5 — Cross-User Live SSE Invalidation (Pending)
- Moved from Sprint 7 Idea #2.
- Reuse the single per-tab `/api/v1/conversations/stream` SSE connection.
- Emit lightweight JSON invalidation pings (`cash_changed`, `card_changed`, `conversation_changed`) to affected friend channels when shared writes, actionable messages, or paid-state syncs commit.
- Subscribe at the app shell level and invalidate only the affected React Query keys so open `#new`/`#edit` forms keep their local draft state.
