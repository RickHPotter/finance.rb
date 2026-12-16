# Sprint 7 Backlog — Ideas

## 1. Profile Preference: Region & Time Format (24h vs 12h)
- **Context**: In `orochimaru-13`, `DatetimePickerInput` (`showTime`) uses a 24-hour `HH:MM` text input (`23:59`) matching Rails `Views::Shared::DatetimeInput` because native `<input type="time">` renders 12-hour AM/PM in `en-US` browser locales and blocks direct `23:59` entry.
- **Why deferred**: While Rails and Rust share the PostgreSQL schema contract (`user_preferences`), adding a new preference column (`region` or `time_format`) is out of scope for the current parity sprint.
- **Proposed Sprint 7 work**:
  - Add `time_format` (`"24h"` / `"12h"`) or `region` (`"br"` / `"us"` / `"iso"`) to `user_preferences` (defaulting to `"24h"`).
  - Expose it in `/settings` (`Profile - Me` preferences) and propagate it to `DatetimePickerInput`, date/time table formatters, and `CurrencyInput` decimal separator defaults.
