# OROCHIMARU-14 — `#forms` (`#new` & `#edit`) Parity: Contract

## Status

Planned — scoped from `parity index d.txt` (`D3` follow-up) on branch `feature/orochimaru-13`.

## Goal

Achieve Rails UI & behavioral parity across all `#new` and `#edit` form screens (`Data`, `Card`, `Cash`, `Hub`, `Profile`), ensuring consistent `CurrencyInput` sign/numeric rules, 24-hour `DatetimePickerInput` controls, reactive card/cash date & billing-reference behavior, chain workflows, and field validation feedback.

---

## Scope & Behavioral Contract
1. **Data (`A1–A4`)**: Bank Accounts, User Cards (credit limit `forceIncome`, closing/due dates), Categories (`ColourPickerField` + WCAG 4.5:1), Entities (`avatar` picker).
2. **Card (`BX`)**: `#new` & `#edit` card transactions (installment count, billing-reference recalculation, composite line items, attachments).
3. **Cash (`C1–C4`)**: `#new` & `#edit` cash transactions (cash vs card-payment behavior), Budgets (`forceExpense`), Investments (next-day duplicate + chain controls), Subscriptions (lifecycle & category/entity sync).
4. **Profile (`E1`)**: Settings & Preferences form parity.
