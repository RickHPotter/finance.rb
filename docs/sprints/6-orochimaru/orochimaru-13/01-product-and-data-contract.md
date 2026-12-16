# OROCHIMARU-13 — Good-Enough Ruby <-> Rust Screen Parity Contract

## Status

In progress — Group A (`A1`, `A2`, `A3`, `A4`) initialized from `user input a.txt` on branch `feature/orochimaru-13` (branched from `feature/orochimaru-12`). Remaining screen groups (`BX/BY`, `C1–C4`, `D1–D4`, `E1–E3`) will be appended as subsequent input files are finalized.

## Goal

Bring every screen across the React + Rust application to "good enough parity" with Rails: structured, dense-but-clean tabular index screens, second-row domain filters, hover details, drill-down transaction count links, full Show/Edit/New/Delete flows, and Rails-accurate layout structure without archaic styling clutter.

---

## Screen Task Breakdown

### Group A — Data (`A1`, `A2`, `A3`, `A4`)
Shared structure across all four screens:
1. Prominent top-row `<h1>` page header (`Bank Accounts`, `Cards`, `Categories`, `Entities`) + far-right `New <Resource>` action link.
2. Second-row filter toolbar (`name` substring `ILIKE`, `status`: `all` | `active` | `inactive`, plus card kind filter on `A2`).
3. Structured DataTable layout with clean columns, badges, hover details, clickable transaction count links filtering Cash/Card Transactions, and icon action buttons (**Show**, **Edit**, **Destroy**, plus **Add Subcategory** / **Merge** where applicable).

- **A1 — Data: Accounts (`/accounts`, `/accounts/new`, `/accounts/:id`, `/accounts/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Bank` (`bank_name - name`; hover reveals `agency_number` / `account_number`), `Status` (`Badge`), `Count` (links to `/cash?user_bank_account_id=<id>`), `Spent` (`cash_transactions_total`; hover reveals `income_total` / `outcome_total`), Actions (`Show`, `Edit`, `Destroy`).
- **A2 — Data: Cards (`/cards`, `/cards/new`, `/cards/:id`, `/cards/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`), `card_kind` (`all` | `credit` | `prepaid` | `debit`).
  - Table columns: `Card` (`card_brand_name - name` + kind badge), `Status` (`Badge`), `Count` (links to `/card-transactions?user_card_id=<id>`), `Spent` (`card_transactions_total`), `Closing` (`current_closing_date`), `Due` (`current_due_date`), Actions (`Show`, `Edit`, `Destroy`).
  - **Billing References & Merge** section MUST live strictly inside `/cards/:id/edit` (never on `#index` `/cards`).
- **A3 — Data: Categories (`/categories`, `/categories/new`, `/categories/:id`, `/categories/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Category` (colour badge + hierarchy), `Status` (`Badge`), `Card Count` (links to `/card-transactions?category_id=<id>`), `Card Spent`, `Cash Count` (links to `/cash?category_id=<id>`), `Cash Spent`, Actions (`Show`, `Edit`, `Add Subcategory`, `Merge`, `Destroy`).
- **A4 — Data: Entities (`/entities`, `/entities/new`, `/entities/:id`, `/entities/$id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Icon` (entity avatar/icon), `Entity`, `Status` (`Badge`), `Card Count` (links to `/card-transactions?entity_id=<id>`), `Card Spent`, `Cash Count` (links to `/cash?entity_id=<id>`), `Cash Spent`, Actions (`Show`, `Edit`, `Merge`, `Destroy`).

### Pending Screen Groups (to be expanded from upcoming user input files)
- **BX / BY**: Card (`<User-Card>`, `Search`)
- **C1–C4**: Cash (`Cash Transactions (PIX)`, `Budgets`, `Investments`, `Subscriptions`)
- **D1–D4**: Hub (`Balance`, `Contexts`, `HealthCheck`, `Audit`)
- **E1–E3**: Profile (`Me`, `Friendships`, `Conversations`)
