# OROCHIMARU-05 — Category Hierarchy, Composite LineItems & Subscriptions: Contract

## Status

Complete — all 5 slices implemented on branch `feature/orochimaru-05` (branched from `feature/orochimaru-04`).

## Goal

Port the expressive domain models from `NARUTO-01`, `NARUTO-02`, and `NARUTO-04` onto typed Rust + React with exact `db/structure.sql` constraint parity.

---

## Data & Behavioral Contract

### 1. Category Hierarchy, Colour Contrast & Strict Merge (`KAKASHI-18`, `NARUTO-01`)
- Table: `public.categories` (`parent_category_id`, `colour`, `text_colour_mode` = `'automatic' | 'manual'`, `text_colour`, `built_in`, `active`).
- **Two-level hierarchy**:
  - Top-level parents (`parent_category_id IS NULL`) and direct subcategories (`parent_category_id` -> top-level parent).
  - Prohibits depth > 2 (`cannot_be_self`, `cannot_be_child_of_child`, `cannot_have_parent_when_has_children`).
  - Built-in categories cannot have a parent; built-in categories cannot act as parents except `SUBSCRIPTION_FAMILY_PARENT_NAMES` (`SUBSCRIPTION`, `SALARY`, `SALARIO`, `OTHER`, `OTHER INCOME`).
  - Scoped uniqueness on `(user_id, parent_category_id, category_name)` (`NULLS NOT DISTINCT`).
  - Active state invariant: a subcategory cannot be active while its parent is inactive; deactivating a parent cascades `active = false` to all children.
- **Colour Contrast (`CategoryColours::Contrast`)**:
  - Hex `#rrggbb` (3-digit hex expanded to 6-digit lowercase).
  - Automatic mode selects `#000000` or `#ffffff` maximizing WCAG relative luminance ratio; manual mode enforces ratio `>= 4.5:1`.
- **Strict Merge (`CategoryMerges`)**:
  - Rejects `source == destination`, `source_has_children`, inactive/built-in categories, `subscription_owned_category`, or `cross_context_allocation`.
  - Previews exact `transfer` vs `collapse` (duplicate `(category_id, transactable)` / `(category_id, budget_id)`) plan with SHA-256 `digest` and applies atomically under lock with full `AuditOperation` + `AuditVersion` recording and balance/budget recalculation.

### 2. Composite `LineItem` Breakdown (`NARUTO-02`)
- Table: `public.line_items` (`transactable_type`, `transactable_id`, `description`, `price`, `item_kind` = `'product' | 'discount'`, `friend_notification_intent` = `'loan' | 'reimbursement'`).
- Enforces `index_line_items_one_discount_per_transaction` (`item_kind = 'discount'` unique per parent transaction), leaf-category only (`!category.parent?`), sign parity with parent (`product` matches parent sign; `discount` opposes parent sign, and parent total matches net sum), and per-line-item allocation routing in monthly analysis.
- Line-item entity splits support `friend_notification_intent` and replayable friend notifications.

### 3. `Subscription` (`NARUTO-04`)
- Table: `public.finance_subscriptions` (`user_id`, `context_id`, `description`, `price`, `comment`, `status` = `'active' | 'paused' | 'finished'`, `subscription_kind` = `'expense' | 'income'`, `main_category_id`, `cash_transactions_count`, `card_transactions_count`).
- `subscription_kind` is immutable after create; `income` subscriptions only accept `CashTransaction` attachments.
- Attaching/detaching/syncing transactions propagates `main_category`, recomputes `price` & counters, and restricts deletion while attached transactions exist (`transactions_count > 0`).
