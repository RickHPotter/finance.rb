# OROCHIMARU-10 — Ledger Workspace, Month/Year Scroller, Bulk Actions & Mobile FAB: Contract

## Status

In progress — initialized on branch `feature/orochimaru-10` (branched from `feature/orochimaru-09`).

## Goal

Upgrade the Cash and Card transaction workspaces, financial form inputs, and global shell utilities in `web/src/` so they match the Rails interactive workflow (`Views::CashTransactions::Index`, `Views::CardTransactions::Index`, `Views::Shared::MonthYearSelector`, `Views::Shared::MonthYearHeader`, `Views::Shared::BulkActionBar`, `Views::Static::Calculator`, and `Views::Shared::MobileFloatingNav`).

---

## UI & Behavioral Contract

### 1. Financial Inputs & Month/Year Selector
- `CurrencyInput`: Human-readable decimal input (`-123.45` / `123,45`) paired with an Expense/Income sign toggle pill that emits exact integer `Cents` (`i64`) — no raw cent typing required.
- `DatetimePickerInput`: Styled date selector defaulting to today's date (`YYYY-MM-DD`) with quick `Today` button and dark-mode styling.
- `MonthYearSelector` & `MonthYearHeader`: Year switcher (`←`, `year`, `→`, `All`), 12-month grid with colored count-intensity indicators (`>99` red, `>50` orange, `>25` yellow, `>0` green, `0` zinc), and summary header pills showing active period + formatted total (`#priceSum`).

### 2. Calculator & Live Selection Sum (`Views::Static::Calculator` + `#totalPriceSum`)
- Floating bottom-right calculator trigger mounted when authenticated, opening a dark-mode calculator dialog with keyboard support (`Enter`, `C`, `DEL`) and calculation tape history.
- Floating sticky `#totalPriceSum` banner displaying the live summed total of user-selected transaction rows.

### 3. Ledger Workspaces, Bulk Actions & Mobile Floating Nav
- `CashTransactionsPage` and `CardTransactionsPage` replace exposed inline forms with:
  - Collapsible search, paid-state (`All` / `Paid` / `Unpaid`), and `MonthYearSelector` filter toolbar.
  - Create / Edit modal sheet triggered by `New Transaction` (desktop) or the `+` FAB (mobile).
  - Row selection checkboxes connected to `BulkActionBar` (bulk mark paid/unpaid, bulk bank-account transfer on cash transactions, bulk add to subscription).
- `MobileFloatingNav` (`md:hidden`) provides scroll-to-top / scroll-to-bottom triggers, paperclip menu linking to Fiscal Import & Saved Drafts, and the `+` FAB.
