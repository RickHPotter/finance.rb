# OROCHIMARU-04 — Shared Exchanges, Piggy Bank & Persistent Financial Auditing: Contract

## Status

Complete — all 5 slices implemented on branch `feature/orochimaru-04` (branched from `feature/orochimaru-03`).

## Goal

Port the highest-risk integrity subsystems—shared `EXCHANGE` / `EXCHANGE RETURN` entity ledgers (`KAKASHI-02`, `KAKASHI-19`), Piggy Bank return projections & IOF reconciliation (`KAKASHI-05`, `KAKASHI-22`), and persistent financial auditing with guarded rollback (`KAKASHI-08`)—onto typed Rust + React with exact `db/structure.sql` constraint parity.

---

## Data & Behavioral Contract

### 1. Persistent Financial Auditing & Guarded Rollback (`KAKASHI-08`)
- Tables: `public.audit_operations` and `public.audit_versions`.
- `audit_operations`:
  - `id` (`uuid`), `actor_id`, `context_id`, `request_id`, `source` (`web` | `api` | `actionable_message` | `admin_repair` | `import` | `background_job` | `rollback` | `console` | `unknown`), `result` (`committed` | `rejected` | `failed`), `parent_operation_id`, `rollback_of_operation_id`, `selected_version_id`, `metadata` (`jsonb`, serialized length `<= 16_384` bytes).
  - Partial unique index `index_audit_operations_on_rollback_idempotency` guarantees idempotent committed rollbacks per `(rollback_of_operation_id, actor_id, metadata->>'preview_digest')`.
- `audit_versions`:
  - `item_type`, `item_subtype`, `item_id`, `event` (`create` | `update` | `destroy`), `object` (`jsonb`, `<= 262_144` bytes), `object_changes` (`jsonb`, `<= 262_144` bytes), `operation_id`, `owner_id`, `context_id`, `mutation_source` (`web` | `api` | `actionable_message` | `admin_repair` | `import` | `background_job` | `rollback` | `console` | `unknown` | `shared_sync` | `projection_sync` | `reference_sync` | `piggy_bank_sync` | `balance_recalculation`), `metadata` (`<= 16_384` bytes).
- **Guarded rollback**: previews target operation versions, detects stale live state or paid-history blocks, computes deterministic `preview_digest`, and compensates dependency groups atomically.

### 2. Shared Exchanges (`KAKASHI-02`, `KAKASHI-19`)
- Tables: `public.entity_transactions`, `public.exchanges`, `public.cash_transactions`, `public.installments`.
- `entity_transactions`: links an `entity_id` to `CashTransaction` / `CardTransaction` (`status`: `'pending' | 'finished'`, `price`, `price_to_be_returned`, `loan_return_percentage`).
- `exchanges`:
  - `exchange_type`: `'non_monetary' | 'monetary'`.
  - `bound_type`: `'standalone' | 'card_bound'` (`card_bound` requires a `credit` `UserCard`).
  - `monetary` exchanges create/sync an `"EXCHANGE RETURN"` projection `CashTransaction` and update `entity_transactions.status` (`finished` once all `non_monetary` or all `monetary` projections are `paid`).
  - Paid projection locks prevent silent mutation/destruction without confirmation (`paid_history_locked`).
- **Friend notifications & actionable messages (`FriendNotifiable`)**:
  - Accepted friendship entities emit `transaction_notification`, `transaction_destroy_notification`, and `paid_state_sync` messages scoped to receiver `context_id` / `scenario_key`, recorded in `public.message_actions` (`apply`, `acknowledge`, `reject`, `revert`) linked to `audit_operation_id`.

### 3. Piggy Bank & IOF Reconciliation (`KAKASHI-05`, `KAKASHI-22`)
- Table: `public.piggy_banks` (`source_cash_transaction_id` unique, `return_cash_transaction_id`, `return_date`, `return_price > 0`, `iof_exempt_on`).
- Automatic `"PIGGY BANK RETURN"` projection (`cash_transaction_type = 'PiggyBank'`) accumulates grouped return projections and locks mutations once paid history exists.
- **IOF Exemption**: defaults to `source_date + 30 days`; `iof_status(reference_date)` evaluates `:not_recorded | :waiting | :available`.
- **Reconciliation (`PiggyBankReconciliation`)**: previews live return group state (`digest`), validates observed valuation against paid/group locks, and applies atomic adjustment.
