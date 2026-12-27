# Parity Audit Report — Rails (`finance_development`) vs Rust (`finance_homolog`)

**Date:** 2026-12-27
**Environments compared (read-only):**
- **Reference (Rails):** Local PostgreSQL `finance_development`
- **Target (Rust + React):** Homolog PostgreSQL `finance_homolog` (`187.77.32.15`, container `financerb-homolog-db`)

**Branch under test:** `feature/orochimaru-17`

> **Status:** Complete (Part I + Part II verified read-only). This document is structured as a handoff for a fixing session — every bug includes exact DB evidence, exact file/line references, root cause, expected Rails behavior, and recommended fix direction. **Part II produced zero new Rust bug categories** (it confirmed `BUG-02`, `BUG-06` extended to delete, `BUG-07`, `BUG-09`, and `BUG-11`, with 100% installment parity and zero orphaned rows).

---

## Executive Summary

### What Matched 100%
- **All `18,453` installment balances** match to the cent (`SUM(balance) = 1,965,516,583`).
- **All `18,453` installment prices** match to the cent (`SUM(price) = -54,191,934`).
- **All table row counts match** except `references` (`525` Rails vs `522` Rust — explained in Bug #9).
- **Entity merge (`CASA NOVO MUNDO` `#291` → `HOME SWEET HOME` `#287`)** matches completely in both join rows (`26` Card, `45` Cash, `1` BudgetEntity) and cached rollup counters (`26 / -424,988 / 45 / -3,510,080`).
- **Category merge (`TRIP` `#32` → `TRANSPORT` `#7`)** merged the **join rows** accurately (`843` Card, `69` Cash, `1` LineItem, `12` BudgetCategories), even though cached rollup counters are stale (Bug #2).
- **Parent `CardTransaction` timezone conversion** worked accurately: `11:35` BRT → `2026-12-27 14:35:00` UTC in both DBs.

### Summary Table of Bugs Found (Part I)

| ID | Severity | Area | Summary |
| --- | --- | --- | --- |
| **BUG-01** | Medium | Entities UI/API | Entity avatar picker shows `people/1.png` on create, but saves `people/0.png` if unchanged |
| **BUG-02** | High | Category Merge | `category_merges.rs` does not refresh destination `categories` rollup counters after merge |
| **BUG-03** | High | Card Tx Form UI | New card transaction installment draft uses billing due date (`2027-02-03`) & fallback time `12:00` instead of tx date/time (`2026-12-27T11:35`) |
| **BUG-04** | High | Card Invoice Date/TZ | Auto-created invoice `CashInstallment.date` stores naive UTC `23:59:59` (renders `20:59` in `-03:00`) instead of BRT end-of-day (`+1d 02:59:59.999999`); invoice `CashTransaction.date` also differs |
| **BUG-05** | Low | Card Invoice Description | Invoice description uses `02/2027` instead of Rails' `FEB <27>` (`%b <%y>` uppercase) |
| **BUG-06** | High | Audits (Card Tx) | `create_card_transaction` does not snapshot/audit the auto-created invoice `CashTransaction`, `CashInstallment`, or its `CategoryTransaction`/`EntityTransaction` links; `Reference` is in a separate `audit_operation` |
| **BUG-07** | High | Audits (Destroy & Merges) | All `destroy` audit versions have `object_changes = NULL`; category/entity merge destroys write minimal manual `object` JSON (not full row snapshots) and omit join-table versions & counts |
| **BUG-08** | Medium | Audits (Category Create) | `create_category` writes flat JSON into `object_changes` instead of `[null, value]` tuples |
| **BUG-09** | Medium | References Lifecycle | Creating/updating a `UserCard` in Rust does not eagerly create/sync `Reference` rows like Rails (`525` vs `522` rows) |
| **BUG-10** | Medium | Cash Tx Default `paid` | `create_cash_transaction` defaults `paid` via `now_utc >= ts_utc` (`true` for `#10602`), whereas Rails defaults non-investment cash transactions to `false` |
| **BUG-11** | Low | Audits (Metadata/Conventions) | `item_subtype` is `NULL` for non-STI models in Rust; `context_id` is `NULL` on master-data ops except `delete_category` (`1`); `source` is `"api"` vs `"web"` |

### Not Rust Bugs (Confirmed Test-Input Differences / Rails Quirks)
- **`cash_transactions#10602` bank account:** Rails saved `user_bank_account_id = 2` (`99PAY`), Rust saved `17` (`bank to be used then deleted`). Explains the `99PAY` (`638 / -232,106` vs `637 / -231,106`) and `#17` (`0 / 0` vs `1 / -1,000`) counter diffs.
- **`user_cards#27` `days_until_due_date`:** Rails audit `#35654` only changed `due_date_day: [3, 6]` (leaving `days_until_due_date = 7`), whereas Rust audit `#35650` changed both `due_date_day: [3, 6]` and `days_until_due_date: [7, 6]`.
- **`installments#48999` `starting_price = +2000` (Rails) vs `-2000` (Rust):** Explains the entire `4,000` difference in `SUM(starting_price)` (`67,652,627` vs `67,648,627`). This is a Rails quirk in `app/models/concerns/cash_transactable.rb:195` (`price: full_price * -1` on initial create, then updated to `price: -2000` without updating `starting_price`). Rust storing `-2000` for both is cleaner; do **not** replicate Rails' wrong sign unless exact historical noise is desired.
- **`installments#49000` `date = 2026-12-28 02:35:00` UTC (`23:35` BRT) in Rust vs `2026-12-27 14:35:00` UTC (`11:35` BRT) in Rails:** Caused by manually editing the installment's time from the broken `12:00` default (BUG-03) and submitting `23:35` BRT (`11:35 PM` instead of `11:35 AM`). `brasilia_naive_to_utc_naive` itself worked correctly (parent `card_transactions#21398` saved `14:35:00` UTC).

---

## Part I — Parity Steps Executed

1. Created `"bank to be used and kept"`, `"bank to be used then deleted"`, and `"bank to be deleted"` (`UserBankAccount`).
2. Edited `"bank to be used and kept"` (`agencyNumber` and `accountNumber` → `123` / `123`). Deleted `"bank to be deleted"`.
3. Created `"user card to be used and kept"`, `"user card to be used then deleted"`, and `"user card to be deleted"` (`UserCard`).
4. Edited `"user card to be used and kept"` (`closingDate` and `dueDate`). Deleted `"user card to be deleted"`.
5. Created `"category to be used and kept"`, `"category to be used then deleted"`, and `"category to be deleted"` (`Category`).
6. Edited `"category to be used then deleted"` (parent → `"category to be used and kept"`). Deleted `"category to be deleted"`.
7. Created `"entity to be used and kept"`, `"entity to be used then deleted"`, and `"entity to be deleted"` (`Entity`).
8. Edited `"entity to be used and kept"` (`avatar_name` → `people/11.png`). Deleted `"entity to be deleted"`.
9. Merged category `TRIP` (`#32`) → `TRANSPORT` (`#7`). Merged entity `CASA NOVO MUNDO` (`#291`) → `HOME SWEET HOME` (`#287`).
10. Created `"card transaction to be deleted"` (`CardTransaction#21398`, `-2000`, `user_card_id = 28`, `category_id = 227`, `entity_id = 297`).
11. Created `"cash transaction to be deleted"` (`CashTransaction#10602`, `-1000`, `category_id = 227`, `entity_id = 297`; `user_bank_account_id = 2` in Rails, `17` in Rust).

---

## Detailed Findings & Proofs

### BUG-01: Entity avatar picker displays `people/1.png` on create, saves `people/0.png`

**User report:**
> When creating entity, an avatar is shown in the picker but if I dont change it and save the way it is, then another is saved instead. Misleading.

**DB evidence (both Rails and Rust):**
```text
id  | entity_name                   | avatar_name
296 | entity to be used and kept    | people/11.png   (later updated from people/0.png)
297 | entity to be used then deleted| people/0.png
(298 deleted; audit object had avatar_name: "people/0.png")
```
Rust audit versions `#35656`, `#35657`, `#35658` all show `"avatar_name": [null, "people/0.png"]`, then `#35660` shows `"avatar_name": ["people/0.png", "people/11.png"]`.

**Root cause:**
1. `web/src/lib/avatars.ts:8`:
   ```ts
   export const DEFAULT_AVATAR = "people/1.png";
   ```
2. `web/src/routes/EntitiesPage.tsx:219-226`:
   ```ts
   const created = await createEntityApi({ entity_name: entityName.trim() });
   const targetAvatarName = avatarTab === "preset" ? avatarName : DEFAULT_AVATAR;
   if (targetAvatarName !== DEFAULT_AVATAR || !active) {
     await updateEntityApi(created.id, {
       avatar_name: targetAvatarName,
       active,
     });
   }
   ```
   When the user leaves the shown avatar untouched, `targetAvatarName === DEFAULT_AVATAR`, so `updateEntityApi` is skipped entirely.
3. `crates/db/src/repos/budgets.rs:228-232`:
   ```rust
   let default_avatar = if friendship_id.is_some() {
       "default"
   } else {
       "people/0.png"
   };
   ```

**Suggested fix:**
- Either pass `avatar_name` directly on `POST /api/v1/entities` (`CreateEntityRequest` → `create_entity_for_user`), **or** align `DEFAULT_AVATAR` and the backend default, and never skip persisting the displayed avatar on create.
- Check whether `people/0.png` exists in `web/public/avatars/people/` (it's not in `AVATAR_TABS[0].files`, which starts at `1.png` — so `people/0.png` is also unselectable in the picker!). Passing `avatar_name: "people/1.png"` (or accepting `avatar_name` in `createEntityApi`) fixes the mismatch immediately.
- Also note: the current create flow does a separate `PATCH` right after `POST` when a non-default avatar is selected, creating 2 `audit_operations` instead of 1. Supporting `avatar_name` and `active` directly in `POST /api/v1/entities` keeps creation atomic and matches Rails' single audit operation.

---

### BUG-02: Category merge (`TRIP` → `TRANSPORT`) leaves stale rollup counters

**User report:**
> When merging category, the totals did seemed wrong on the rust version like the merge did not merge the values. Merging entity, tho, seems correct.

**DB evidence:**
Underlying join rows **matched identically**:
```text
=== category_transactions for TRANSPORT(7), 226, 227 ===
(Rails and Rust are identical)
category_id | transactable_type | count
7           | CardTransaction   | 843
7           | CashTransaction   | 69
7           | LineItem          | 1
227         | CardTransaction   | 1
227         | CashTransaction   | 1

=== budget_categories for TRANSPORT(7), 226, 227 ===
(Rails and Rust are identical: 12 rows on category_id = 7)
```

Cached rollup counters on `categories#7` (`TRANSPORT`) **diverged**:
```text
RAILS: 7 | TRANSPORT | card_count=844 | card_total=-1410255 | cash_count=69 | cash_total=-246505
RUST:  7 | TRANSPORT | card_count=842 | card_total=-1384240 | cash_count=63 | cash_total=-145196
```

Entity merge (`HOME SWEET HOME` `#287`) **matched identically**:
```text
RAILS: 287 | HOME SWEET HOME | card_count=26 | card_total=-424988 | cash_count=45 | cash_total=-3510080
RUST:  287 | HOME SWEET HOME | card_count=26 | card_total=-424988 | cash_count=45 | cash_total=-3510080
```

**Root cause:**
- `crates/db/src/repos/category_merges.rs:191-282` (`execute_merge_tx`) deletes collapsed `category_transactions`, updates transferred `category_transactions`, deletes collapsed `budget_categories`, updates transferred `budget_categories`, deletes the source category, and calls `recalculate_context_balances_tx` — it **never** recomputes `card_transactions_count`, `card_transactions_total`, `cash_transactions_count`, `cash_transactions_total` on `categories` for `plan.destination_id`.
- By contrast, `crates/db/src/repos/entities.rs:517-570` (`refresh_entity_aggregates_tx`) is called on line `628` during entity merge.

**Suggested fix:**
- Add a `refresh_category_aggregates_tx(tx, user_id, category_id)` helper mirroring `refresh_entity_aggregates_tx` (counting both direct `CardTransaction`/`CashTransaction` allocations and `LineItem`-scoped allocations, matching Rails' `TRANSPORT` values: `844 / -1410255 / 69 / -246505`).
- Call `refresh_category_aggregates_tx(tx, user_id, plan.destination_id)` inside `execute_merge_tx` in `crates/db/src/repos/category_merges.rs`.
- Consider also checking the `HealthCheck` / repair routines so any already-merged categories (like `TRANSPORT` on `finance_homolog`) get repaired cleanly.

---

### BUG-03: Card transaction installment draft uses billing due date (`2027-02-03`) & fallback time `12:00`

**User report:**
> When creating cardTransaction, its installments displayed a date of 02/03/2027 which makes absolutely no sense, meanwhile the correct Ruby version was basing off the transaction.date of today (12/27/2026). The time was also incorrect, default 12:00 instead of currentTime 11:35. To avoid problems in the audit, I manually changed it to match the ruby on rails version.

**DB evidence:**
```text
card_transactions#21398:
  RAILS: date=2026-12-27 14:35:00 | month=2 | year=2027 | price=-2000
  RUST:  date=2026-12-27 14:35:00 | month=2 | year=2027 | price=-2000

installments#49000 (CardInstallment):
  RAILS: date=2026-12-27 14:35:00 | month=2 | year=2027 | price=-2000
  RUST:  date=2026-12-28 02:35:00 | month=2 | year=2027 | price=-2000
```
*(Notice `2026-12-28 02:35:00` UTC = `2026-12-27 23:35:00` BRT = `11:35 PM` instead of `11:35 AM`, introduced during manual editing of the broken default.)*

**Root cause:**
1. `web/src/components/transaction-form/TransactionInstallmentsSection.tsx:215-224`:
   ```ts
   const firstDue = useBillingRef
     ? calculateCardBillingDueDate(date, dueDateDay, daysUntilDueDate)
     : null;

   return Array.from({ length: count }, (_, idx) => {
     ...
     const shifted = firstDue
       ? addMonthsToIso(firstDue.date, idx, dueDateDay)
       : addMonthsToIso(date, idx);
     return {
       key: `draft-${num}`,
       number: num,
       date: shifted.date,
       month: shifted.month,
       year: shifted.year,
       ...
     };
   });
   ```
   Two bugs happen simultaneously here:
   - The **billing period** (`month`/`year`) correctly comes from `firstDue` (`02/2027`), **but** the **installment `date`** should come from `addMonthsToIso(date, idx)` (the purchase date, e.g., `2026-12-27T11:35`), matching Rails (`CardInstallment.date = card_transaction.date + idx.months`).
   - `calculateCardBillingDueDate` returns a date-only string (`"2027-02-03"`, no `"T"`). That causes `splitDateAndTime` (`TransactionInstallmentsSection.tsx:37-44`) to fall back to `"12:00"`.
2. Also check `CardTransactionsPage.tsx` initial `date` state for `view === "new"` to ensure it includes the current local `HH:MM` (not date-only) when initializing the form, so both the parent transaction and draft installments default to current local time.
3. Also note: check `TransactionInstallmentsSection.tsx:39-43` fallback — if a date string lacks time, prefer inheriting the parent transaction's time rather than hardcoding `"12:00"`.

**Suggested fix:**
- Decouple `CardInstallment` draft **`date`** from billing **`month`/`year`**:
  - `date`: `addMonthsToIso(date, idx).date` (preserving the transaction's `HH:MM` time).
  - `month` / `year`: from `firstDue` shifted by `idx` months (when `useBillingRef` is true), otherwise from `shifted`.
- Ensure the `new` card transaction form initializes `date` with current local date **and** time (`YYYY-MM-DDTHH:MM`).
- Update `web/src/components/transaction-form/TransactionInstallmentsSection.test.ts` to assert that `date` tracks the tx date/time while `month`/`year` track the billing reference cycle.

---

### BUG-04: Auto-created invoice `CashInstallment` & `CashTransaction` timezone bug (`20:59` vs `23:59`)

**User report:**
> The invoice created by the cardTransaction has a date problem, I think. The rust version had a time of 20:59 instead of the correct ruby-on-rails version of 23:59.

**DB evidence:**
```text
cash_transactions#10601 (auto-created card invoice):
  RAILS: date=2027-02-03 03:00:00           (2027-02-03T00:00:00.000-03:00)
  RUST:  date=2027-02-03 23:59:59           (renders 20:59:59 in -03:00)

installments#48999 (CashInstallment for invoice #10601):
  RAILS: date=2027-02-04 02:59:59.999999    (2027-02-03T23:59:59.999-03:00)
  RUST:  date=2027-02-03 23:59:59           (renders 20:59:59 in -03:00)
```

**Root cause:**
- `crates/db/src/repos/card_transactions.rs:2035-2037` (`find_or_create_unpaid_projection_cash_tx`):
  ```rust
  let due_ts = due_date
      .and_hms_opt(23, 59, 59)
      .unwrap_or_else(|| due_date.and_hms_opt(12, 0, 0).unwrap_or_default());
  ```
  It never converts from `America/Sao_Paulo` (`-03:00`) to UTC with `brasilia_naive_to_utc_naive(...)`. Because Postgres stores naive UTC timestamps, `2027-02-03 23:59:59` gets interpreted by the frontend/browser in BRT (`-03:00`) as **`2027-02-03 20:59:59`**.
- Note also Rails' convention:
  - `cash_transactions.date` = `due_date.beginning_of_day` in `America/Sao_Paulo` (`2027-02-03 03:00:00` UTC = `00:00 -03:00`)
  - `cash_installments.date` = `due_date.end_of_day` in `America/Sao_Paulo` (`2027-02-04 02:59:59.999999` UTC = `2027-02-03 23:59:59.999 -03:00`; see `app/models/concerns/cash_transactable.rb:202`, `app/models/user_card.rb:155-156`, `app/models/reference.rb:72`).

**Suggested fix:**
- Wrap invoice `due_ts` in `brasilia_naive_to_utc_naive(due_date.and_hms_opt(23, 59, 59)...)` (or `and_hms_micro_opt(23, 59, 59, 999_999)` for exact parity with Rails `end_of_day`).
- For `cash_transactions.date` on the invoice, decide whether to match Rails (`beginning_of_day` in BRT → `03:00:00` UTC) or keep `end_of_day` in BRT (`+1d 02:59:59.999999` UTC). Either way, convert via `brasilia_naive_to_utc_naive(...)`!
- Audit all other `and_hms_opt(23, 59, 59)` / `and_hms_opt(0, 0, 0)` sites across `crates/db/src/repos/` for the same missing `brasilia_naive_to_utc_naive` conversion (e.g., `crates/db/src/repos/cash_transactions.rs:1158`).

---

### BUG-05: Invoice description format differs (`02/2027` vs `FEB <27>`)

**DB evidence:**
```text
cash_transactions#10601.description:
  RAILS: CARD PAYMENT [ user card to be used then deleted - FEB <27> ]
  RUST:  CARD PAYMENT [ user card to be used then deleted - 02/2027 ]
```

**Root cause:**
- `crates/db/src/repos/card_transactions.rs:256-258`:
  ```rust
  pub fn format_invoice_description(card_name: &str, month: i32, year: i32) -> String {
      format!("CARD PAYMENT [ {card_name} - {month:02}/{year} ]")
  }
  ```
- Rails (`app/models/ref_month_year.rb:35`) formats `I18n.l(Date.new(@year, @month), format: "%b <%y>").upcase` → `FEB <27>`.

**Suggested fix:**
- Update `format_invoice_description` to produce `CARD PAYMENT [ {card_name} - {MON} <{YY}> ]` (note: update the unit test at `crates/db/src/repos/card_transactions.rs:3530` which currently asserts `"CARD PAYMENT [ Nubank - 03/2026 ]"`).

---

### BUG-06: `create_card_transaction` audit omits the auto-created invoice graph

**DB evidence:**
- **Rails op `42f3d77a-53db-4097-b58c-057f4dfa3fa5`** (`11` audit versions in 1 operation):
  - `CardTransaction#21398` (`create`, `web`)
  - `CashTransaction#10601` (`create`, `projection_sync`)
  - `CashTransaction#10601` (`update`, `projection_sync` — comment)
  - `CashTransaction#10601` (`update`, `projection_sync` — comment)
  - `Installment/CashInstallment#48999` (`create`, `projection_sync`)
  - `Installment/CashInstallment#48999` (`update`, `projection_sync`)
  - `CategoryTransaction#33619` (`create`, `projection_sync`)
  - `EntityTransaction#33884` (`create`, `projection_sync`)
  - `Installment/CardInstallment#49000` (`create`, `web`)
  - `CategoryTransaction#33620` (`create`, `web`)
  - `EntityTransaction#33885` (`create`, `web`)
- **Rust op `0237734b-b036-441f-925f-26f7e33b70d7`** (`4` audit versions):
  - `CardTransaction#21398` (`create`)
  - `CategoryTransaction#33620` (`create`)
  - `EntityTransaction#33885` (`create`)
  - `Installment/CardInstallment#49000` (`create`)
  - **MISSING:** `CashTransaction#10601`, `Installment/CashInstallment#48999`, `CategoryTransaction#33619`, `EntityTransaction#33884`!
  - Plus `Reference#1544` was placed in its own separate `audit_operation` (`9c4b2f6e`).

**Root cause:**
- `crates/db/src/repos/audits.rs:422-470` (`snapshot_card_tx_graph_tx`) snapshots `CardTransaction`, `CardInstallment`s, `LineItem`s, and `CardTransaction`/`LineItem`-scoped `CategoryTransaction`/`EntityTransaction` rows, but does **not** snapshot the touched projection `CashTransaction` rows, their `CashInstallment` rows, or their `CategoryTransaction`/`EntityTransaction` allocations.
- Because `create_card_transaction` (and card update/destroy!) relies on `snapshot_card_tx_graph_tx` + `record_graph_diff_audit_tx`, invoice mutations are completely absent from the audit log (breaking rollback completeness for card transactions).

**Suggested fix:**
- Extend the audit diffing in `card_transactions.rs` (create/update/delete) to snapshot `before`/`after` for every `cash_id` in `touched_cash_ids` (the projection `CashTransaction`, its `CashInstallment`, and its `CategoryTransaction`/`EntityTransaction` links) inside the same `audit_operation`.
- Note: also check `ensure_built_in_category_tx` / `ensure_entity_tx` in `card_transactions.rs:2074-2130` — if they create a new built-in category/entity, include those in the audit too.

---

### BUG-07: Destroy & merge audits have `object_changes = NULL` and incomplete `object` snapshots

**DB evidence (Rust `audit_versions` for all 6 `destroy` events on 2026-12-27):**
```text
id    | item_type       | item_id | event   | object_changes | object
35644 | UserBankAccount | 18      | destroy | NULL           | full row JSON
35649 | UserCard        | 29      | destroy | NULL           | full row JSON
35654 | Category        | 228     | destroy | NULL           | full row JSON
35659 | Entity          | 298     | destroy | NULL           | full row JSON
35661 | Category        | 32      | destroy | NULL           | {"id": 32, "category_name": "TRIP"}
35662 | Entity          | 291     | destroy | NULL           | {"id": 291, "merged_into": 287}
```
*(In contrast, Rails logs full `[old_value, null]` pairs in `object_changes` on every `destroy`, AND logs join-table destroys like `CategoryTransaction#13199` on merge, AND logs merge counts in `audit_operations.metadata`.)*

**Root cause:**
1. `crates/db/src/repos/audits.rs:675-682`: sets `object_changes: None` for every `AuditEventKind::Destroy` emitted by `record_graph_diff_audit_tx`.
2. `crates/db/src/repos/category_merges.rs:258-274`: constructs minimal `object: Some(json!({ "id": plan.source_id, "category_name": source_name }))` instead of calling `snapshot_row_tx` before deletion; does not audit collapsed/transferred `category_transactions` or `budget_categories`; sets `object_changes: None`.
3. `crates/db/src/repos/entities.rs:630-646`: constructs minimal `object: Some(json!({ "id": source_id, "merged_into": destination_id }))` instead of calling `snapshot_row_tx` before deletion; does not audit transferred `entity_transactions` or collapsed/transferred `budget_entities`; sets `object_changes: None`.
4. `crates/db/src/repos/categories.rs:489-510` (`delete_category`): sets `object_changes: None` (though `object` does have the full row snapshot).

**Impact:**
- Rollback of a category merge (`#32` → `#7`) or entity merge (`#291` → `#287`) **cannot faithfully recreate** the deleted source record (`colour`, `parent_category_id`, `active`, `avatar_name`, `entity_name`, `public_id`, etc. are all missing from `object`) or restore reassigned/deleted join rows.
- Audit UI diff views show no removed fields on `destroy` events.

**Suggested fix:**
1. In `crates/db/src/repos/audits.rs:675-682`, populate `object_changes` for `Destroy` events with `{ col: [old_val, null], ... }` (matching Rails).
2. In `category_merges.rs` and `entities.rs`, capture `snapshot_row_tx` of the source category/entity and affected join rows **before** mutating, record full `object` + `object_changes` for the destroyed source and affected join rows (or use `record_graph_diff_audit_tx`), and populate merge summary counts in `audit_operations.metadata` (`transaction_reassign_count`, `transaction_dedup_count`, `budget_reassign_count`, `budget_dedup_count`).

---

### BUG-08: `create_category` audit writes flat JSON into `object_changes`

**DB evidence (Rust `audit_versions` `#35651–#35653`):**
```json
{
  "id": 226,
  "colour": "#8b5cf6",
  "category_name": "category to be used and kept",
  "parent_category_id": null
}
```
Expected format (Rails and all other Rust repos):
```json
{
  "id": [null, 226],
  "colour": [null, "#8b5cf6"],
  "category_name": [null, "category to be used and kept"],
  "parent_category_id": [null, null]
}
```

**Root cause:**
- `crates/db/src/repos/categories.rs:278-283` manually passes a flat `json!({...})` object to `record_simple_audit_tx` instead of using `record_graph_diff_audit_tx(&mut tx, user_id, None, "create_category", &[], &after_snap)`.

**Suggested fix:**
- Replace `record_simple_audit_tx` in `create_category` with `record_graph_diff_audit_tx` (same pattern used by `update_category`, `create_user_card`, `create_user_bank_account`, and `create_entity_for_user`).

---

### BUG-09: `UserCard` create/update does not eagerly create/update `Reference` rows

**DB evidence:**
- Total `references` count: **`525` (Rails) vs `522` (Rust)**.
- Rails created:
  - `Reference#1544` (`card 27`, `2/2027`, closing `2027-01-27`, due `2027-02-03`) on card create
  - `Reference#1545` (`card 28`, `2/2027`, closing `2027-01-27`, due `2027-02-03`) on card create
  - `Reference#1546` (`card 29`, `2/2027`, closing `2027-01-27`, due `2027-02-03`) on card create, then destroyed on card destroy
  - `Reference#1547` (`card 27`, `1/2027`, closing `2026-12-30`, due `2027-01-06`) on card update
  - *(Note: Rails also created `Reference#1548` on `card 1` at `14:07:41` during page navigation.)*
- Rust created only **1** reference (`#1544` for `card 28`) lazily when `CardTransaction#21398` was created.

**Root cause:**
- `crates/db/src/repos/cards_and_banks.rs` (`create_user_card` at line `637`, `update_user_card` at line `722`) does not call `find_or_create_reference_for_date` or recalculate unpaid card payments/references when payment date settings change.

**Suggested fix:**
- Decide whether eager `Reference` creation on `create_user_card` is desired for parity. On `update_user_card`, **definitely** ensure parity with Rails' `after_update :update_references_and_payments` (`app/models/user_card.rb:139-144`) so editing `due_date_day` / `days_until_due_date` updates references and unpaid card payment dates across contexts.

---

### BUG-10: `create_cash_transaction` defaults `paid = true` when `now_utc >= ts_utc`

**DB evidence:**
```text
cash_transactions#10602 (date = 2026-12-27 14:48:00 UTC, created at 14:50:40 UTC):
  RAILS: paid = f   (installments#49001: paid = f)
  RUST:  paid = t   (installments#49001: paid = t)
```

**Root cause:**
- Rails `app/models/cash_transaction.rb:827-831`:
  ```ruby
  def set_paid
    return if [ false, true ].include?(paid)
    self.paid = cash_transaction_type == "Investment"
  end
  ```
- Rust `crates/db/src/repos/cash_transactions.rs:318-324` & `471-475`:
  ```rust
  pub fn default_paid_for_timestamp(
      ts_utc: NaiveDateTime,
      explicit: Option<bool>,
      now_utc: NaiveDateTime,
  ) -> bool {
      explicit.unwrap_or(now_utc >= ts_utc)
  }
  ```
  When creating a cash transaction dated even 2 minutes in the past without an explicit `paid` flag, Rust marks it **paid**.

**Suggested fix:**
- Verify intended product rule (whether past-dated cash transactions should auto-mark paid, or match Rails' `CashTransaction#set_paid` which defaults non-investment cash transactions to `false` unless the user toggles paid). Keep `CashInstallment` and `CashTransaction` consistent with Rails and update the React form to explicitly pass `paid` if user intent should control it.

---

### BUG-11: Minor audit metadata/column parity differences

Observed across all 2026-12-27 audit rows:
- **`item_subtype`:** Rust stores `NULL` for non-STI models (`UserBankAccount`, `UserCard`, `Category`, `Entity`, `CardTransaction`, `CashTransaction`, `CategoryTransaction`, `EntityTransaction`, `Reference`); Rails stores the model class name. (STI `Installment` stores `CardInstallment` / `CashInstallment` in both.)
- **`context_id`:** Rust leaves `context_id = NULL` on master-data operations (`UserBankAccount`, `UserCard`, `Category` create/update, `Entity` create/update/delete), **except** `delete_category` (`crates/db/src/repos/categories.rs:472`) which sets `context_id: Some(context_id)`.
- **`source` / `metadata`:** Rust uses `source = "api"` and `{"action": "..."}` metadata; Rails uses `source = "web"` (and `"projection_sync"` for auto-generated invoice rows) with `{}` or foreign-key metadata like `{"bank_id": 191}`.

---

## Verification Queries (Read-Only)

Run these against both `finance_development` and `finance_homolog` after fixing:

```sql
-- 1. Balance & installment checksums
SELECT count(*) AS total_installments,
       sum(coalesce(balance, 0)) AS sum_balance,
       sum(price) AS sum_price,
       sum(starting_price) AS sum_starting_price
FROM installments;

-- 2. Rollup counters on merged category (TRANSPORT) and entity (HOME SWEET HOME)
SELECT id, category_name, card_transactions_count, card_transactions_total,
       cash_transactions_count, cash_transactions_total
FROM categories WHERE id = 7;

SELECT id, entity_name, card_transactions_count, card_transactions_total,
       cash_transactions_count, cash_transactions_total
FROM entities WHERE id = 287;

-- 3. Auto-created invoice date/description & installment dates
SELECT id, description, date, month, year, starting_price, price, paid
FROM cash_transactions WHERE id IN (10601, 10602) ORDER BY id;

SELECT id, installment_type, date, month, year, starting_price, price, paid, balance
FROM installments WHERE id IN (48999, 49000, 49001) ORDER BY id;

-- 4. Verify destroy audit versions have full snapshots & object_changes
SELECT id, item_type, item_id, event, object IS NOT NULL AS has_obj,
       object_changes IS NOT NULL AS has_changes, object
FROM audit_versions
WHERE event = 'destroy' AND created_at >= '2026-12-27 13:00'
ORDER BY id;
```

---

## Part II — Deletions & Cleanup Verification

### Steps Executed
11. Deleted `"card transaction to be deleted"` (`CardTransaction#21398`, along with auto-created invoice `CashTransaction#10601`).
11. Deleted `"cash transaction to be deleted"` (`CashTransaction#10602`).
12. Deleted `"bank to be used then deleted"` (`UserBankAccount#17`).
12. Deleted `"user card to be used then deleted"` (`UserCard#28` + its `Reference`).
12. Deleted `"category to be used then deleted"` (`Category#227`).
12. Deleted `"entity to be used then deleted"` (`Entity#297`).
12. Deleted `"user card to be used then deleted"` (`Entity#299`).

### What Matched 100% in Part II
- **All `18,450` installments match identically** across `id`, `balance`, `paid`, `price`, and `starting_price` (**zero diff lines**).
  - The `4,000` `SUM(starting_price)` diff from Part I vanished cleanly once `installments#48999` was deleted.
- **Zero orphaned records** remain in either DB: `card_transactions#21398`, `cash_transactions#10601`, `cash_transactions#10602`, `installments#48999–49001`, `references` for `user_card_id = 28`, and all related `category_transactions` / `entity_transactions` are completely removed.
- **All row counts match** except `references` (`524` Rails vs `521` Rust — carried over from **BUG-09**).
- **`CARD PAYMENT` (`categories#1`) counters decremented accurately in both DBs:** `329 / -36,507,874` → `328 / -36,505,874`.
- **Same number of `audit_operations`:** `7` in Rails, `7` in Rust.
- **All 14 Rust `destroy` audit versions have full `object` snapshots** (`has_obj = true`), including `Reference#1544`, `UserBankAccount#17`, `UserCard#28`, `Category#227`, `Entity#297`, `Entity#299`, and transaction children. (Only merge destroys from Part I had minimal `object` JSON.)

### Bonus Finding (Rails Bug, NOT Rust Bug): `99PAY` cached total stale in Rails
After deleting `cash_transactions#10602` (`-1000`, which was assigned to `99PAY` / `user_bank_account_id = 2` in Rails):
```text
Live query (both DBs):   count=637 | sum(price)=-231106
RUST cached (#2 99PAY):  count=637 | cash_transactions_total=-231106  ✅ exact match
RAILS cached (#2 99PAY): count=637 | cash_transactions_total=-232106  ❌ stale by -1000
```
Rails decremented `cash_transactions_count` (`638` → `637`) but did not remove `-1000` from `cash_transactions_total`. Rust's counter sync (`#17` → `0 / 0`, `#2` → `637 / -231106`) is accurate.

### Live vs Cached Proof for `TRANSPORT` (`categories#7`, reinforces BUG-02)
```text
Live CardTransaction (both DBs):  count=843 | sum(price)=-1409565  (+ 1 LineItem = 844 / -1410255)
Live CashTransaction (both DBs):  count=69  | sum(price)=-246505
RAILS cached (#7 TRANSPORT):      card=844 / -1410255 | cash=69 / -246505  ✅ matches live + LineItem
RUST cached (#7 TRANSPORT):       card=842 / -1384240 | cash=63 / -145196  ❌ stale (BUG-02)
```

### Part II Audit Comparison (Reinforces BUG-06, BUG-07, BUG-11)
**Version count:** `18` (Rails) vs `14` (Rust) — **exact difference of `4` versions.**

| Step / Op | Rails Versions | Rust Versions | Gap |
| --- | --- | --- | --- |
| Delete `CardTransaction#21398` | `8` (`CardTransaction`, `CardInstallment`, `CategoryTransaction#33620`, `EntityTransaction#33885`, **plus invoice `CashTransaction#10601`, `CashInstallment#48999`, `CategoryTransaction#33619`, `EntityTransaction#33884`**) | `4` (`CardTransaction`, `CardInstallment`, `CategoryTransaction#33620`, `EntityTransaction#33885`) | **BUG-06**: Auto-deleted projection invoice graph is completely unaudited on delete too |
| Delete `CashTransaction#10602` | `4` | `4` | Parity on row set (`object_changes = NULL` in Rust) |
| Delete `UserBankAccount#17` | `1` | `1` | Parity on row set (`object_changes = NULL` in Rust) |
| Delete `UserCard#28` | `2` (`UserCard#28`, `Reference#1545`) | `2` (`UserCard#28`, `Reference#1544`) | `Reference` audit has `context_id = NULL` in Rust vs `1` in Rails (**BUG-11**) |
| Delete `Category#227` | `1` (`context_id = NULL`) | `1` (`context_id = 1`) | Inverted `context_id` convention (**BUG-11**) |
| Delete `Entity#297` | `1` | `1` | Parity on row set (`object_changes = NULL` in Rust) |
| Delete `Entity#299` (card entity) | `1` | `1` | Parity on row set (`object_changes = NULL` in Rust) |

**Other repeated audit diffs from Part I:**
- **BUG-07:** All `14` Rust `destroy` versions in Part II have `object_changes = NULL` (`has_obj = true`, `has_changes = false`), whereas all `18` Rails `destroy` versions have full `[old_value, null]` `object_changes`.
- **BUG-11:** `item_subtype = NULL` for non-STI models in Rust (Rails stores class name); `source = "api"` vs `"web"` / `"projection_sync"`.

### Remaining Non-Audit Diffs After Part II (All Carried Over From Part I)
1. `references` total rows: `524` (Rails) vs `521` (Rust) — **BUG-09** (eager vs lazy `Reference` creation).
2. `categories#7` (`TRANSPORT`) cached counters — **BUG-02** (`category_merges.rs` missing rollup refresh).
3. `user_cards#27` `days_until_due_date`: `7` (Rails) vs `6` (Rust) — Part I test input difference.
4. `user_bank_accounts#2` (`99PAY`) cached `cash_transactions_total`: `-232106` (Rails, **stale**) vs `-231106` (Rust, **accurate**).

### Bottom Line for the Fixing Session
No new bug categories surfaced in Part II — every Rust issue matches the Part I list (`BUG-01` through `BUG-11`), with **`BUG-06`** explicitly extended to cover **`delete_card_transaction`** (and `update_card_transaction`) in addition to `create_card_transaction`, so the auto-created/updated/deleted invoice `CashTransaction` graph is always audited in the same `audit_operation`.

