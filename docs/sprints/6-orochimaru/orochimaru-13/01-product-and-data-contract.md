# OROCHIMARU-13 — Good-Enough Ruby <-> Rust Screen Parity Contract

## Status

In progress — Group A (`A1`, `A2`, `A3`, `A4`) `#index` parity implemented and refined per `parity index a.txt` on branch `feature/orochimaru-13` (branched from `feature/orochimaru-12`). Remaining screen groups (`BX/BY`, `C1–C4`, `D1–D4`, `E1–E3`) will be expanded as subsequent parity input files are finalized.

## Goal

Bring every screen across the React + Rust application to "good enough parity" with Rails: structured, dense-but-clean tabular index screens, second-row domain filters, hover details, drill-down transaction count links, full Show/Edit/New/Delete flows, and Rails-accurate layout structure without archaic styling clutter.

---

## Screen Task Breakdown

### Group A — Data (`A1`, `A2`, `A3`, `A4`)
Shared structure across all four screens:
1. Prominent top-row `<h1>` page header (`Bank Accounts`, `Cards`, `Categories`, `Entities`) + far-right `New <Resource>` action link.
2. Second-row filter toolbar (`name` substring `ILIKE`, `status`: `all` | `active` | `inactive`, plus card kind filter on `A2`). Shared stylized `<Select>` and `<MultiSelect>` components match `<Input>` height, border token (`border-border`), radius, and focus ring cleanly.
3. Structured DataTable layout with clean columns, badges, centered primary description headers & cells across `A1–A4`, hover details, clickable transaction count links filtering Cash/Card Transactions, and icon action buttons (**Show**, **Edit**, **Destroy**, plus **Add Subcategory** / **Merge** where applicable).

- **A1 — Data: Accounts (`/accounts`, `/accounts/new`, `/accounts/:id`, `/accounts/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Bank` (centered header & rows; `bank_name - name`; hover reveals `agency_number` / `account_number`), `Status` (`Badge`), `Count` (links to `/cash?user_bank_account_id=<id>`), `Spent` (`cash_transactions_total`; hover reveals `income_total` / `outcome_total`), Actions (`Show`, `Edit`, `Destroy`).
- **A2 — Data: Cards (`/cards`, `/cards/new`, `/cards/:id`, `/cards/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`), `card_kind` (`all` | `credit` | `prepaid` | `debit`).
  - Table columns: `Type` (`credit` / `prepaid` / `debit` badge column before Card), `Card` (centered header & rows; `card_brand_name - name`), `Status` (`Badge`), `Count` (links to `/card-transactions?user_card_id=<id>`), `Spent` (`card_transactions_total`), `Closing` (Rails `:shorter` date, e.g. `03 Feb` / `03 de fev`), `Due` (Rails `:shorter` date), Actions (`Show`, `Edit`, `Destroy`).
  - **Billing References & Merge** section MUST live strictly inside `/cards/:id/edit` (never on `#index` `/cards`).
- **A3 — Data: Categories (`/categories`, `/categories/new`, `/categories/:id`, `/categories/:id/edit`)**
  - Header contains only `"New category"` (no unnecessary top `"Strict Category Merge"` button).
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Category` (centered header & rows; colour badge + optional `Child #<parent_id>` badge, no floating contrast ratio numbers; parent rows `x` immediately followed by all of their children), `Status` (`Badge`), `Card Count` (links to `/card-transactions?category_id=<id>`), `Card Spent`, `Cash Count` (links to `/cash?category_id=<id>`), `Cash Spent`, Actions (`Show`, `Edit`, `Add Subcategory`, `Merge`, `Destroy`).
- **A4 — Data: Entities (`/entities`, `/entities/new`, `/entities/:id`, `/entities/:id/edit`)**
  - Filter: `name` (`ilike`), `status` (`all` | `inactive` | `active`).
  - Table columns: `Icon` (real entity avatar image served from `/avatars/<avatar_name>` with icon fallback), `Entity` (centered header & rows), `Status` (`Badge`), `Card Count` (links to `/card-transactions?entity_id=<id>`), `Card Spent`, `Cash Count` (links to `/cash?entity_id=<id>`), `Cash Spent`, Actions (`Show`, `Edit`, `Merge`, `Destroy`).

### Pending Screen Groups (to be expanded from upcoming user input files)
- **BX / BY**: Card (`<User-Card>`, `Search`)
- **C1–C4**: Cash (`Cash Transactions (PIX)`, `Budgets`, `Investments`, `Subscriptions`)
- **D1–D4**: Hub (`Balance`, `Contexts`, `HealthCheck`, `Audit`)
- **E1–E3**: Profile (`Me`, `Friendships`, `Conversations`)
