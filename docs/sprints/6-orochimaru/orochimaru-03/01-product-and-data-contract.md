# OROCHIMARU-03 — Core Financial Ledger, Cards, Installments & Safety Rules: Contract

## Status

In progress — **Slice 1** complete on branch `feature/orochimaru-03` (branched from `feature/orochimaru-02`).

## Goal

Port the core financial ledger (`CashTransaction`, `CardTransaction`, `Installment`,
`UserCard`, `UserBankAccount`, `Reference`, `Budget`, and `MonthlyAnalysis`) from Ruby on
Rails to typed Rust (`crates/domain`, `crates/db`, `crates/web`) with exact behavioral
parity against `db/structure.sql` and all JIRAIYA-04 / KAKASHI safety invariants.

---

## Data & Behavioral Contract

### 1. Monetary Representation & Database Types
- All monetary columns in `db/structure.sql` (`price`, `starting_price`, `balance`,
  `credit_limit`, `min_spend`, `value`, `starting_value`, `remaining_value`) are signed
  32-bit PostgreSQL `integer` cents.
- Domain math operates strictly on `finance_domain::Cents(i64)` with checked arithmetic
  and checked `i32` conversion at the SQL boundary. Floating-point money is forbidden.

### 2. Cards, Bank Accounts & Billing References (`NARUTO-05`, `UserCard`, `UserBankAccount`)
- `user_cards.card_kind`: `'credit' | 'prepaid' | 'debit'` (DB check constraint).
  - `credit`: requires `due_date_day` (1..=31), `days_until_due_date` (>= 0), `min_spend`,
    `credit_limit`; `user_bank_account_id` must be `NULL`.
  - `debit`: requires `user_bank_account_id` owned by the same user; credit-only fields are `NULL`.
  - `prepaid`: credit-only fields and `user_bank_account_id` must be `NULL`.
  - Changing `card_kind` on a `UserCard` that already has `card_transactions` or
    `cash_transactions` is rejected (`422` `card_kind_locked_by_usage`).
- Billing reference date (`UserCard#calculate_reference_date`):
  - For a `credit` card and transaction date `d`, find the next `due_date` on `due_date_day`
    strictly after `d`, compute `closing_date = due_date - days_until_due_date`, and advance
    one more month if `closing_date <= d`.
  - `references` rows are uniquely scoped per `(user_card_id, context_id, month, year)`.

### 3. Transactions, Installments & JIRAIYA-04 Safety Rules
- `cash_transactions` + `installments` (`installment_type = 'CashInstallment'`, `cash_transaction_id`).
- `card_transactions` + `installments` (`installment_type = 'CardInstallment'`, `card_transaction_id`).
- Non-credit (`prepaid` / `debit`) `CardTransaction`s must have exactly 1 installment (`number = 1`)
  and cannot use `CARD ADVANCE` or switch across card kinds.
- **Safety rules (`HasFinancialSafetyRules` / `HasFinancialSafetyGuards`)**:
  - `paid_history`: true if any installment has `paid = true`.
  - Editing installment structure or allocations after payment is blocked unless within safe
    future-unpaid bounds (`proposed_dates > latest_paid_installment_date`) or explicit
    `historical_correction_confirmation` / subscription-bypass cases.
  - Destroying a transaction with `paid_history` is blocked unless allowed by cash subscription
    bypass or explicit historical confirmation.

### 4. Reference Merge (`KAKASHI-11`, `KAKASHI-21`)
- Merging one `Reference` into another within the same `(user_card_id, context_id)` moves
  card installments according to the chosen reallocation policy while preserving paid history
  and updating linked card-payment cash projections.

### 5. Budgets & Monthly Analysis (`KAKASHI-06`, `KAKASHI-16`)
- `budgets`: `value <= 0`, `starting_value`, `remaining_value`, `inclusive`,
  `first_installment_only`, allocations via `budget_categories` / `budget_entities`,
  context-scoped uniqueness, and synthesized `[ Categories ] && / || ( Entities )` description.
- `MonthlyAnalysis`: aggregates signed income vs. expense totals for a `(context_id, year, month)`
  grouped by category and entity.
