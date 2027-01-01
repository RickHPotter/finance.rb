# OROCHIMARU-05 — Implementation Slices

## Status

Complete — all 5 slices verified (`make test` + Vite production build).

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Two-level `Category` hierarchy, contrast validation, `subtree_ids`, and strict merge (`KAKASHI-18`, `NARUTO-01`) | Done |
| Slice 2 | Polymorphic `LineItem` breakdown, `product`/`discount` rules, and allocation routing (`NARUTO-02`) | Done |
| Slice 3 | `LineItem` friend splits, `friend_notification_intent`, and exchange sync (`NARUTO-02`) | Done |
| Slice 4 | `Subscription` (`finance_subscriptions`) CRUD, transaction attach/sync, and bulk refresh (`NARUTO-04`) | Done |
| Slice 5 | React UI (Category Hierarchy & Merge, Composite LineItem Editor, Subscriptions Manager) | Done |

---

## Slice 1 — Two-level `Category` hierarchy, contrast validation, and strict merge (`KAKASHI-18`, `NARUTO-01`)

### Goal
Establish `CategoryColours::Contrast` and category hierarchy domain rules in `crates/domain`, extend category CRUD (`parent_category_id`, `text_colour_mode`, `text_colour`, cascade deactivation, `subtree_ids`) and strict stale-safe `CategoryMerge` preview/apply in `crates/db`, expose `/api/v1/categories/{id}` and `/api/v1/categories/{id}/merge/{preview,}` routes with `ts-rs` DTOs, and verify with unit + live PostgreSQL integration tests.

---

## Slice 2 — Polymorphic `LineItem` breakdown, `product`/`discount` rules, and allocation routing (`NARUTO-02`)

### Goal
Port `LineItem` CRUD attached to `CashTransaction` / `CardTransaction`, single-discount constraint, leaf-category guard, parent total sync, and monthly analysis per-line-item routing.

---

## Slice 3 — `LineItem` friend splits, `friend_notification_intent`, and exchange sync (`NARUTO-02`)

### Goal
Port `LineItem` `EntityTransaction` / `Exchange` linkage, `friend_notification_intent` (`loan` / `reimbursement`), and friend notification triggers on line-item mutations.

---

## Slice 4 — `Subscription` (`finance_subscriptions`) CRUD, transaction attach/sync, and bulk refresh (`NARUTO-04`)

### Goal
Port `Subscription` lifecycle (`expense` / `income`, `active` / `paused` / `finished`), `main_category` family invariants, transaction attach/detach/sync, and bulk balance refresh.

---

## Slice 5 — React UI (`Categories & Merge`, `LineItems`, `Subscriptions`)

### Goal
Build React views/components and Vitest specs for managing category hierarchies and merges, editing composite line items on cash/card transactions, and managing recurring subscriptions.
