# OROCHIMARU-13 — Implementation Slices

## Status

In progress — Group A (`A1–A4`) **Slices 1–3** complete on branch `feature/orochimaru-13`; awaiting `BX/BY`, `C`, `D`, `E` input specs.

| Slice | Scope | Status |
| --- | --- | --- |
| Slice 1 | Group A Rust API & DB Parity (`A1–A4` CRUD/Merge/Stats + Cash/Card filter query params) | Done |
| Slice 2 | Shared DataTable Chrome + `A1` Accounts & `A2` Cards (`#index`, `#new`, `#show`, `#edit` + Ref Merge in `#edit`) | Done |
| Slice 3 | `A3` Categories & `A4` Entities (`#index`, `#new`, `#show`, `#edit`, Subcategory, Merge, Destroy) | Done |
| Future Slices | `BX/BY`, `C1–C4`, `D1–D4`, `E1–E3` (added once user finishes remaining input specs) | Pending |

---

## Slice 1 — Group A Backend Parity (`crates/db` + `crates/web`)
- `user_bank_accounts`: enrich DTO (`bank_name`, `income_total`, `outcome_total`), add `GET/PATCH/DELETE /api/v1/user_bank_accounts/{id}` with transaction/debit-card usage checks.
- `user_cards`: enrich DTO (`card_brand_name`, `current_closing_date`, `current_due_date`), add `GET/DELETE /api/v1/user_cards/{id}` with transaction usage checks.
- `entities`: enrich DTO (`avatar_name`, `card_transactions_count`, `card_transactions_total`, `cash_transactions_count`, `cash_transactions_total`), add `GET/PATCH/DELETE /api/v1/entities/{id}` and strict `POST /api/v1/entities/{id}/merge/preview` + `POST /api/v1/entities/{id}/merge`.
- `cash_transactions` & `card_transactions`: support `user_bank_account_id`, `category_id`, `entity_id` filters so drill-down count links from Data tables filter transactions directly.

## Slice 2 — Shared DataTable Chrome + `A1` Accounts & `A2` Cards
- Build reusable `DataResourceTable` + filter bar + prominent `<h1>` header + far-right `New ...` CTA in `web/src/components/DataResourceTable.tsx`.
- Implement full A1 (`/accounts`, `/accounts/new`, `/accounts/$accountId`, `/accounts/$accountId/edit`) and A2 (`/cards`, `/cards/new`, `/cards/$cardId`, `/cards/$cardId/edit` with Billing References & Merge strictly in `#edit`).
- Wire `?user_bank_account_id`, `?category_id`, `?entity_id`, `?user_card_id` query filtering in `CashTransactionsPage` and `CardTransactionsPage`.

## Slice 3 — `A3` Categories & `A4` Entities
- Implement full A3 (`CategoriesPage`) and A4 (`EntitiesPage`) index DataTables, `#show`, `#edit`, `#new`, Add Subcategory, per-row Merge modals (Category strict merge & Entity strict merge), and Destroy confirmations.
