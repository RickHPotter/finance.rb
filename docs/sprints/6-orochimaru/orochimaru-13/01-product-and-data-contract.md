# OROCHIMARU-13 — Good-Enough Ruby <-> Rust Screen Parity Contract

## Status

In progress — Groups A (`A1–A4`), B (`BX`, `BY`), and C1 (`Cash - Cash Transactions (PIX)`) `#index` + `#new`/`#show`/`#edit` parity implemented per `parity index a.txt`, `parity index b.txt`, and `parity index c.txt` on branch `feature/orochimaru-13` (branched from `feature/orochimaru-12`). Remaining screen groups (`C2–C4`, `D1–D4`, `E1–E3`) will follow as subsequent parity input files are finalized.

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

### Group B — Card Transactions (`BX`, `BY`)
`BX` (`Card - <User-Card>`, `/card-transactions?user_card_id=<id>`) and `BY` (`Card - Search`, `/card-transactions`) share the same installment-grouped UI with two scoped differences:

- **Top chrome**: No page `<h1>` `"Card Transactions"` label at the top; no extra enclosing `<Card>` inside outer `PageCard` (top toolbar card sits above standalone per-period tables); floating **Filtered Total Bookmark** portals into outer `PageCard` `#page_bookmark_slot` (`-top-8 right-2`).
- **Period Grid & Card Switching**: Switching `<User-Card>` tabs or `Search` updates immediately via router search subscription without `Ctrl+R`; always resolves a `default_month_year` per Rails billing reference / latest-month rules; open by default, rendered borderless inside the top toolbar container with **Hide/Show period grid** directly to the left of **Fiscal Import** + **New Card Transaction** (`BX` shows active `<User-Card>`) in the top-right slot (so toggling show/hide keeps the button strip aligned with zero border/padding jump); `←`, `<year>`, `→`, and `All` share uniform `text-lg rounded-sm p-1` sizing; square/slate-tinted month buttons (`bg-slate-100` / `bg-blue-200`) display left intensity bars, Shift-click solo select, and drag range toggling.
- **Keyboard, Row Colours & Selection Ergonomics**: `f` focuses `#search_term`; `p` scrolls smoothly to `#tabs`; `n` scrolls to bottom on card pages (or last paid row on cash); Shift-click on row checkboxes performs contiguous range selection; `BulkActionBar` stays hidden when 0 rows are checked and renders as a single floating centered bar (without a duplicate `Selected sum` floating box) containing `Select all`, `Clear`, upward-opening (`placement="top"`) Subscription selector + `Add to subscription`, and `Allocations` (opening the server-previewed bulk category/entity edit modal with portaled `Select` menus extending over the modal backdrop); `Toggle paid` is rendered on Cash only and omitted on Card. Honours profile preference `row_color_mode` (`row_coloured` default colouring each row by primary category contrast vs `badges_only`). Instant `PT-BR` / `EN` locale switching updates UI immediately.
- **Filters & Sorting**:
  - Toolbar row: `search_term` (matches description and/or comment), `categories` (`MultiSelect` ordered hierarchically parent -> children using localized built-in `category_name` e.g. `LEND REQUEST` / `PEDIDO EMPRÉSTIMO`, without contrast numbers), `entities` (`MultiSelect` with real `/avatars/<avatar_name>` icons), always-visible **Clear** button (disabled until filters are active) directly before the **Advanced Filter** modal trigger (`from_ct_price` / `to_ct_price`, `from_price` / `to_price`, `from_installments_count` / `to_installments_count`, and exchange bound type).
  - Order strip: disabled-looking sorting icon button (`ArrowUpDown`) instead of `"ORDER"` text, alongside stylized `Select` controls for sort field (`card_installment_date` default, `card_transaction_date`, `description`, `price`) and sort direction (`asc` / `desc`).
- **Per-`ref_month_year` DataTables**:
  - Period container header: left badges for month-year (`January 2027`) + period sum (`R$ -3,222.27`); right action button **"Pay Card In Advance"** (`BX` only when credit card + unpaid invoice + open payment window; **never** shown in `BY`).
  - Columns:
    - `<checkbox + installment date/time>` (`format: :shorter`, e.g. `03 Feb` + `HH:MM`) + **Description** (centered header like `A1–A4`; composite transactions show a `Shapes` `Line Items Breakdown` hover/click portal popover before the title and aggregate line-item categories/entities onto row cells/filters; clicking description opens `#edit` `/card-transactions/:id/edit` with `comment` hover tooltip; attached receipts show a `Paperclip` icon after the title linking to `/card-transactions/:id#attachments`; right-aligned `01/02` installment badge at `px-2 py-1` matching category/entity height; prefixed in `BY` by clickable `user_card` badge linking to `BX`).
    - **Categories** (clean `px-2.5 py-1` colour badges without floating WCAG contrast numbers, displaying localized built-in `category_name` via i18n, height-matched `+N` transparent counter, and `EntityPopover`-consistent `document.body` hover portal popover).
    - **Entities** (real `/avatars/<avatar_name>` icons + transparent trigger pill/button and exchange badge without white/beige background fill + hover-triggered `document.body` portal popover at `z-[90]` avoiding sibling row stacking bleed/flicker; entity name links to `#new` prefilled with `entity_id` and active `user_card_id`; exchange summary displays normal-weight unbolded non-link bound-type icon (`CreditCard` for `card_bound`, `RefreshCw` for `standalone`, aligned inline via `leading-none`) before `[amount] (count)` when `exchanges_count > 0`).
    - **Price** (`installment.price`; hover tooltip reveals total `card_transaction.price` when split across installments).
    - **Actions** (blank column header; **Show**, **Duplicate**, **Destroy** icon buttons — no Edit button because Description links to `#edit`).

### Group C — Cash (`C1–C4`)
- **C1 — Cash: Cash Transactions (PIX) (`/cash`, `/cash/new`, `/cash/:id`, `/cash/:id/edit`)**
  - **Shared BX Chrome & Period Grid**: No outer title heading or extra enclosing card inside `PageCard`; floating **Filtered Total Bookmark** portals into `#page_bookmark_slot`; borderless Period Grid defaults open via `GET /api/v1/cash_installments` (`default_month_year`: current calendar month -> earliest upcoming month -> latest past month) with **[Hide/Show period grid] [Fiscal Import] [New Cash Transaction]** right-aligned inside the grid header. Supports `f` (`#search_term`), `p` (`#tabs`), `n` (scrolls to last paid row or bottom via `[data-tx-row][data-paid='true']`), Shift-click contiguous range selection, localized category hierarchy filtering, entity avatars, `row_color_mode` (`row_coloured` default vs `badges_only`), and `PT-BR` / `EN` locale switching.
  - **Cash Filters & Preference Sort**: Permanent disabled-when-clean **Clear** button directly before the **Advanced Filters** modal (`paid_state`: `all` | `paid` | `pending` | `overdue`; `from_ct_price` / `to_ct_price`; `from_price` / `to_price`; `from_installments_count` / `to_installments_count`; `from_date` / `to_date`; `exchange_bound_type`). Order strip uses the disabled `ArrowUpDown` icon button and preselects the server/profile `default_cash_transaction_date_order` (`installment_date` / `transaction_date` / `description` / `price`) with a `"Default"` / `"Padrão"` indicator badge on that preference option even when overridden.
  - **BulkActionBar**: Single floating bar (no duplicate sum box) containing `Select all`, `Clear`, **Toggle paid**, upward **Bank Account + Transfer**, upward **Subscription + Add to subscription**, and **Allocations** (`CashTransaction`).
  - **Per-`ref_month_year` DataTables**: Header shows period label and sum only (no `Pay Card In Advance` button). Unpaid active rows pulse (`animate-pulse`, excluding zeroed `failed_return` rows which strike through). Columns keep `<checkbox + date/time>` (or `%B %Y` for investment rows, with no extra button between checkbox and date), centered **Description** (fixed-width bank account badge present on every row—up to 5 words with full name on hover or `"No account"` / `"Sem conta"` placeholder so descriptions stay vertically aligned—plus `Shapes` `Line Items Breakdown` hover portal, `#edit` link or `/card-transactions?user_card_id=...` / `/piggy-banks`, `Paperclip` `#attachments` link, right-aligned `01/02` badge), localized **Categories** popover, transparent **Entities** popover (`/cash/new?entity_id=...` + bound icon without `/exchanges` link), **Price** (with total tooltip), bordered **Balance** pill, and trailing vertical three-dot (`MoreVertical`) dropdown menu (`Show`, `Pay`/`Mark unpaid`, `Duplicate`, `Delete` when `can_be_destroyed`).

### Pending Screen Groups (to be expanded from upcoming user input files)
- **C2–C4**: Cash (`Budgets`, `Investments`, `Subscriptions`)
- **D1–D4**: Hub (`Balance`, `Contexts`, `HealthCheck`, `Audit`)
- **E1–E3**: Profile (`Me`, `Friendships`, `Conversations`)
