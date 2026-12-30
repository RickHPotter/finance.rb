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
