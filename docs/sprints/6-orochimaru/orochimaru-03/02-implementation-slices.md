# OROCHIMARU-03 — Implementation Slices

## Status

Complete — All 6 slices implemented on branch `feature/orochimaru-03`.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Domain ledger & safety rules, billing-cycle math, and banks/cards/accounts API | Done |
| Slice 2 | `CashTransaction` & `CashInstallment` CRUD, paid-state rules, and date propagation | Done |
| Slice 3 | `CardTransaction`, `CardInstallment`, billing references, and invoice projection | Done |
| Slice 4 | `UserCard` reference merge and installment reallocation (`KAKASHI-11`, `KAKASHI-21`) | Done |
| Slice 5 | `Budget` matching and `MonthlyAnalysis` reporting (`KAKASHI-06`, `KAKASHI-16`) | Done |
| Slice 6 | React Ledger UI (Transactions, Cards/Accounts, Budgets, Monthly Analysis) | Done |

---

## Slice 1 — Domain ledger & safety rules, billing-cycle math, and banks/cards/accounts API

### Goal
Implement core pure domain primitives (`CardKind`, `calculate_reference_date`, integer-cent
`split_installments`, and JIRAIYA-04 safety predicates) in `crates/domain`, plus PostgreSQL
repositories and REST endpoints for `banks`, `cards`, `user_bank_accounts`, `user_cards`,
and `references`.

### Acceptance
- Unit tests verify billing-cycle date boundaries, exact-sum installment splitting, and JIRAIYA-04
  safety predicates.
- Live PostgreSQL HTTP tests verify `user_bank_accounts` and `user_cards` (`credit` / `prepaid` /
  `debit`) creation, validations, `card_kind` immutability once used, and billing reference
  calculation.

---

## Slice 2 — `CashTransaction` & `CashInstallment` CRUD, paid-state rules, and date propagation

### Goal
Port cash transaction creation, installment generation, date propagation to unpaid installments,
paid toggles, bank balance updates, and JIRAIYA-04 paid-history guards.

---

## Slice 3 — `CardTransaction`, `CardInstallment`, billing references, and invoice projection

### Goal
Port credit/prepaid/debit card transaction CRUD, billing-reference creation, linked `CARD PAYMENT`
invoice cash transaction projection, and non-credit single-installment guards.

---

## Slice 4 — `UserCard` reference merge and installment reallocation (`KAKASHI-11`, `KAKASHI-21`)

### Goal
Port `Reference` merge and installment reallocation across billing buckets while preserving paid
history and card-bound projections.

---

## Slice 5 — `Budget` matching and `MonthlyAnalysis` reporting (`KAKASHI-06`, `KAKASHI-16`)

### Goal
Port `Budget` creation/matching/remaining-value calculation and single-month income/expense
breakdown endpoints.

---

## Slice 6 — React Ledger UI (Transactions, Cards/Accounts, Budgets, Monthly Analysis)

### Goal
Deliver React + shadcn/ui pages for Cash Transactions, Card Transactions, Cards & Bank Accounts,
Budgets, and Monthly Analysis wired to `ts-rs` API types with Vitest tests.
