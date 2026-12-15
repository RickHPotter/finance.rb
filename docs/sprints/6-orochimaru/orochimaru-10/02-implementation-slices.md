# OROCHIMARU-10 — Implementation Slices

## Status

Complete — all 3 slices delivered on branch `feature/orochimaru-10`.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | `CurrencyInput`, `DatetimePickerInput`, `MonthYearSelector`, `CalculatorWidget` & `#totalPriceSum` | Done |
| Slice 2 | Cash & Card Ledger Workspace Rebuild (Filter Toolbar, Create/Edit Modal & `BulkActionBar`) | Done |
| Slice 3 | `MobileFloatingNav`, Global Calculator Mounting & Budget/Currency Parity | Done |

---

## Slice 1 — Financial Inputs, Month/Year Selector, Calculator & Selection Sum Bar

### Goal
Build reusable `CurrencyInput`, `DatetimePickerInput`, `MonthYearSelector`, `MonthYearHeader`, `SelectionSumBar`, and `CalculatorWidget` components with full dark-mode support, localization (`en` / `pt-BR`), and comprehensive unit tests.

---

## Slice 2 — Cash & Card Ledger Workspace Rebuild

### Goal
Refactor `CashTransactionsPage` and `CardTransactionsPage` around search/paid-state/MonthYear filtering, modal transaction creation/editing with `CurrencyInput` + date picking, multi-row selection, and `BulkActionBar` batch actions (bulk toggle paid, bulk cash bank-account transfer, attach to subscription).

---

## Slice 3 — Mobile Floating Nav, Global Calculator & Budget Form Parity

### Goal
Mount `CalculatorWidget` inside `AppShell`, add `MobileFloatingNav` (`+` FAB, paperclip Fiscal/Drafts menu, scroll-top/bottom pills) to Cash and Card ledgers, upgrade `BudgetsPage` with `CurrencyInput` + today's default year/month, and verify full frontend + Rust workspace tests.
