# SUMMARY

<!--toc:start-->
- [SUMMARY](#summary)
  - [INTRODUCTION](#introduction)
  - [CHARACTER CHOICE: OROCHIMARU](#character-choice-orochimaru)
  - [LOCKED ARCHITECTURE DECISIONS](#locked-architecture-decisions)
  - [SPRINT VI: OROCHIMARU](#sprint-vi-orochimaru)
    - [OROCHIMARU-01: Establish the Rust workspace, runtime, and PostgreSQL contract](#orochimaru-01-establish-the-rust-workspace-runtime-and-postgresql-contract)
    - [OROCHIMARU-02: Port authentication, contexts, friendships, and RBAC boundaries](#orochimaru-02-port-authentication-contexts-friendships-and-rbac-boundaries)
    - [OROCHIMARU-03: Port the core financial ledger, cards, installments, and safety rules](#orochimaru-03-port-the-core-financial-ledger-cards-installments-and-safety-rules)
    - [OROCHIMARU-04: Port shared exchanges, Piggy Bank, and persistent financial auditing](#orochimaru-04-port-shared-exchanges-piggy-bank-and-persistent-financial-auditing)
    - [OROCHIMARU-05: Port category hierarchy, composite line items, and subscriptions](#orochimaru-05-port-category-hierarchy-composite-line-items-and-subscriptions)
    - [OROCHIMARU-06: Port attachments, fiscal XML import, and OCR-assisted entry](#orochimaru-06-port-attachments-fiscal-xml-import-and-ocr-assisted-entry)
    - [OROCHIMARU-07: Rebuild the frontend in React, typed API contract, and Rust job worker](#orochimaru-07-rebuild-the-frontend-in-react-typed-api-contract-and-rust-job-worker)
    - [OROCHIMARU-08: Parity verification, shadow testing, and HMG cutover](#orochimaru-08-parity-verification-shadow-testing-and-hmg-cutover)
  - [IMPLEMENTATION ROADMAP & BATCHES](#implementation-roadmap--batches)
  - [DEFERRED TO SPRINT 7](#deferred-to-sprint-7)
  - [CONCLUSION](#conclusion)
<!--toc:end-->

## INTRODUCTION

Sprint 5 (`NARUTO`) closes with seven of eight tickets delivered (`NARUTO-01` through
`NARUTO-05`, `NARUTO-07`, and `NARUTO-08`), leaving the Rails 8.1 application with a rich
household finance domain: two-level category hierarchies, composite line-item
transactions, documentary attachments, Brazilian NF-e/NFC-e fiscal XML import,
OCR-assisted receipt entry, income subscriptions, and pre-paid/debit card separation.

Rather than adding new product surface in Sprint 6, **Sprint 6 is a foundational
breakthrough and architectural rework: rewriting `finance.rb` from Ruby on Rails to
Rust**.

The goal of Sprint 6 is not to redesign the product or alter financial semantics—it is
to shed the Ruby/Rails runtime skin and reincarnate the exact same financial domain,
PostgreSQL schema, and audit guarantees on a compiled, strongly-typed Rust API core
(`axum` + `sqlx`) paired with a **React + TypeScript** frontend replacing Hotwire/Phlex.
Because Sprint 6 is dedicated entirely to this rewrite, the remaining Sprint 5 feature
ticket (`NARUTO-06`: Consolidated Balance Dashboard) is intentionally postponed to
**Sprint 7**, where it will be built natively on the new Rust + React foundation.

## CHARACTER CHOICE: OROCHIMARU

Sprint 6 is named after **Orochimaru** — the Sannin of forbidden transformation,
rebirth, and shedding one's old vessel.

Orochimaru's defining trait is **reincarnation without losing the soul**: shedding a
worn body and transferring the complete mind, memories, and techniques into a stronger
vessel. That maps directly to this sprint:

- **Old vessel**: Ruby 4 / Rails 8.1 (`finance.rb`), which carried the domain from Sprint 0
  through Sprint 5.
- **New vessel**: Rust, bringing compile-time type safety, fearless concurrency,
  predictable memory usage, and native-speed XML/OCR/ledger processing.
- **Preserved soul**: The PostgreSQL schema (`db/structure.sql`), financial invariants
  (KAKASHI-02 / JIRAIYA-04 safety rules, KAKASHI-08 audit & rollback), and user workflows
  remain intact.

## LOCKED ARCHITECTURE DECISIONS

1. **Workspace & retirement path**: Build the Rust + React + Tauri stack inside this
   repository (e.g. `crates/`, `web/`, `src-tauri/`) alongside Rails during the parity
   and HMG rollout phase so `db/structure.sql` and Rails reference fixtures remain
   co-located. Once parity and cutover are complete, all Ruby/Rails code is purged.
2. **Backend stack**: `axum` + `sqlx` (compile-time checked SQL against the existing
   PostgreSQL schema) + `tokio` + `serde`, with `ts-rs` / `utoipa` generating
   TypeScript API contracts. No Loco/SeaORM.
3. **Frontend & Desktop stack**: React + TypeScript + Vite + **shadcn/ui** (Radix +
   Tailwind CSS) + TanStack Query + TanStack Router + **`vite-plugin-pwa`** (iOS/desktop
   PWA), packaged with **Tauri v2** from Sprint 6 targeting **Windows and Linux**
   desktop apps.
4. **Authentication**: **JWT / Bearer tokens** (access + refresh tokens) so Web, iOS
   PWA, and Tauri desktop apps (Windows & Linux) authenticate uniformly without
   cross-origin cookie constraints. Password verification remains compatible with
   existing Rails `bcrypt` hashes.
5. **Single-binary HMG topology**: `axum` serves the built React `dist/` assets
   directly (`tower-http::services::ServeDir` / `rust-embed`) so HMG deploys as a
   single binary/container via Kamal (`homolog.30fev.com`).
6. **Database split & schema mirror policy**: PROD (Rails) and HMG (Rust) run against
   **separate databases** (`finance_production` vs. `finance_homolog`), while keeping an
   **identical schema structure**. Any schema tweak required during the Rust rewrite
   must be mirrored in Rails (`db/structure.sql`) so parity tests continue to match
   until Rails is retired.
7. **Storage & OCR**:
   - HMG attachments currently use local disk (`active_storage.service = :local`,
     `financerb_homolog_storage:/rails/storage`). Rust uses `object_store`
     (`LocalFileSystem`) compatible with the existing ActiveStorage blob key layout.
   - OCR moves away from shelling out to the `tesseract` CLI toward a Rust-native
     approach (`ocrs` pure-Rust neural OCR evaluated against `spec/fixtures/files/ocr_naruto_08`
     for `por+eng` receipt accuracy, with `leptess` FFI as fallback if needed).

## SPRINT VI: OROCHIMARU

### OROCHIMARU-01: Establish the Rust workspace, runtime, and PostgreSQL contract

Goal: stand up the Rust Cargo workspace, HTTP server, configuration/env loading,
observability, and compile-time-checked PostgreSQL access against the existing
`finance.rb` database schema without breaking existing migrations or data.

Planned scope:

- initialize Cargo workspace (e.g. `crates/domain`, `crates/db`, `crates/web`,
  `crates/jobs`, `crates/fiscal`)
- connect to PostgreSQL via `sqlx` (compile-time query verification against the
  existing `db/structure.sql` schema—explicitly avoiding Rails-style ORMs like
  Loco/SeaORM so agents work directly with typed SQL)
- establish HTTP JSON API foundation (`axum` + `tower` middleware for tracing, request
  IDs, compression, CORS, and JWT/Bearer auth extractors)
- generate TypeScript types/OpenAPI schema from Rust DTOs (`ts-rs` or `utoipa`) so the
  React frontend and Rust backend stay contract-locked
- mirror `.env` configuration (`POSTGRES_*`, `SECRET_KEY_BASE` / session secret,
  port, log level) and health-check endpoints
- define shared monetary (`Cents` newtype over `i64`—no floating-point money),
  datetime/timezone, and error types

### OROCHIMARU-02: Port authentication, contexts, friendships, and RBAC boundaries

Goal: replicate user accounts, sessions, `Context` isolation, friendships, and
per-context authorization so every downstream financial query is strictly scoped.

Planned scope:

- port user authentication, password hashing verification (compatible with existing
  Rails `bcrypt` / `has_secure_password` digests so existing users log in seamlessly),
  and JWT/Bearer token issuance + refresh flow (shared across Web, PWA, and Tauri
  desktop)
- port `Context` switching and strict tenant/context isolation middleware/extractors
- port user profiles, preferences, locale (`en` / `pt-BR`) i18n lookup, and
  friendships (`KAKASHI-12`)
- port conversation lifecycle and notifications (`KAKASHI-13`)

### OROCHIMARU-03: Port the core financial ledger, cards, installments, and safety rules

Goal: port all cash transactions, card transactions, installments, billing-cycle
references, user cards (`credit`, `pre_paid`, `debit`), bank accounts, and budgets with
exact behavioral parity.

Planned scope:

- port `CashTransaction` and `CashInstallment` CRUD, paid-state rules, and date
  propagation
- port `CardTransaction` and `CardInstallment` CRUD, billing-reference calculation,
  and `UserCard` kind separation (`NARUTO-05`)
- port `UserCard` reference merge and installment reallocation logic (`KAKASHI-11`,
  `KAKASHI-21`)
- port `Budget`, `BudgetCategory`, and `MonthlyAnalysis` calculations (`KAKASHI-06`,
  `KAKASHI-16`)
- enforce all JIRAIYA-04 financial safety rules and paid-history immutability guards at
  the domain/type level

### OROCHIMARU-04: Port shared exchanges, Piggy Bank, and persistent financial auditing

Goal: port the highest-risk integrity subsystems—shared user exchanges, Piggy Bank
linked cash flows/valuation, and persistent financial auditing with guarded rollback.

Planned scope:

- port shared `EXCHANGE` / `EXCHANGE RETURN` creation, updates, counterpart sync, and
  internal/external entity ledgers (`KAKASHI-02`, `KAKASHI-19`)
- port Piggy Bank flows, linked cash movements, and IOF valuation reconciliation
  (`KAKASHI-05`, `KAKASHI-22`)
- port `FinancialAudit` event recording and guarded rollback adapters (`KAKASHI-08`) for
  every auditable entity

### OROCHIMARU-05: Port category hierarchy, composite line items, and subscriptions

Goal: port the expressive domain structures introduced in `NARUTO-01`, `NARUTO-02`, and
`NARUTO-04`.

Planned scope:

- port two-level `Category` parent/child hierarchy, `subtree_ids`, scoped uniqueness,
  cascade deactivation, and merge flows (`KAKASHI-18`, `NARUTO-01`)
- port polymorphic `LineItem` breakdown on `CashTransaction` and `CardTransaction`,
  including per-line-item categories, entities, friend repayments, and monthly analysis
  routing (`NARUTO-02`)
- port `Subscription` (expense and `income` / salary kinds), bulk edits, and
  transaction synchronization (`NARUTO-04`)

### OROCHIMARU-06: Port attachments, fiscal XML import, and OCR-assisted entry

Goal: port documentary evidence storage, Brazilian NF-e (model 55) and NFC-e
(model 65) XML parsing, duplicate-document detection, and OCR-assisted receipt drafts.

Planned scope:

- port attachment storage compatible with the existing HMG local-disk ActiveStorage
  volume (`financerb_homolog_storage:/rails/storage`) via `object_store`
  (`LocalFileSystem`), plus content-type and byte-size validation (`NARUTO-03`)
- port NF-e / NFC-e XML parser (`quick-xml`), protocol checks, discount/freight
  line-item reconciliation, and duplicate fiscal-key detection (`NARUTO-03`, `NARUTO-07`)
- replace `tesseract` CLI shelling with a Rust-native OCR pipeline (`ocrs` pure-Rust
  OCR evaluated against `spec/fixtures/files/ocr_naruto_08` for `por+eng` accuracy,
  with `leptess` FFI as fallback), preserving uncertainty review and user confirmation
  before saving (`NARUTO-08`)

### OROCHIMARU-07: Rebuild the frontend in React, typed API contract, and Rust job worker

Goal: replace Hotwire (Turbo/Stimulus), Phlex, `foreman`, and `solid_queue` with a
React + TypeScript SPA, typed Rust JSON endpoints, and a native Rust background job
worker.

Planned scope:

- build the React + TypeScript frontend (Vite + **shadcn/ui** + Tailwind CSS +
  TanStack Query + TanStack Router) consuming the typed Rust JSON API (`ts-rs` /
  `utoipa` generated types)
- embed/serve the built React `dist/` assets directly from `axum` so HMG deploys as
  one single binary/container
- add **Tauri v2** (`src-tauri/`) targeting **Windows and Linux** desktop builds
  using the same React SPA + JWT API client
- configure **`vite-plugin-pwa`** (Workbox) for iOS Safari ("Add to Home Screen") and
  desktop PWA support (`manifest.webmanifest`, service worker, offline asset caching,
  and Web Push), served from `axum`
- replace Turbo Frames/Streams, Stimulus controllers, and Phlex components with React
  routes, client state/query caching (e.g. TanStack Query), and stacked notification
  toasts
- replace `solid_queue` (`bin/jobs`) with a Rust PostgreSQL-backed job worker (`apalis`
  or `tokio` + `FOR UPDATE SKIP LOCKED`) for reminders, balance recalculation, and
  async OCR/import tasks
- move `en` and `pt-BR` UI copy to frontend i18n dictionaries while the Rust API returns
  structured error/status codes instead of rendered prose
- replace `foreman` + `bin/rails tailwindcss:watch` with Cargo watch + Vite dev server
  (or `justfile` / `mprocs`)

### OROCHIMARU-08: Parity verification, shadow testing, and HMG cutover

Goal: prove the Rust rewrite produces identical financial calculations, HTTP contracts,
and audit logs against the Rails reference implementation, then replace the Rails HMG
(`homolog`) deployment with the new Rust application backed by the existing HMG database.

Planned scope:

- build golden-fixture parity suite comparing Rails vs. Rust outputs across ledger
  balances, monthly analysis, billing references, fiscal XML imports, and audit
  rollbacks
- verify zero-downtime compatibility with existing PostgreSQL databases (existing
  `bcrypt` hashes, `financerb_homolog_storage` ActiveStorage blobs, `db/structure.sql`)
- mirror any required schema adjustments in Rails (`db/structure.sql`) while PROD stays
  on Rails so parity tests remain valid across both codebases
- **HMG-first rollout**: dismiss the current Rails HMG (`homolog`) deploy in favour of
  the new Rust-based app and point it at the existing HMG database (`finance_homolog`);
  keep production on Rails (`finance_production`) initially, and target subsequent Rust
  deploys exclusively to HMG until parity and stability are proven
- update `Procfile.dev`, `bin/dev`, `bin/ci`, Kamal config (`config/deploy.homolog.yml`),
  and single-binary Docker build for the HMG Rust target, plus Windows/Linux Tauri
  desktop release artifacts

## IMPLEMENTATION ROADMAP & BATCHES

```text
Batch 1: Foundation & Identity
├── OROCHIMARU-01: Cargo workspace, Axum, SQLx against db/structure.sql
└── OROCHIMARU-02: Auth (bcrypt parity), Contexts, Friendships, i18n

Batch 2: Financial Core & Integrity
├── OROCHIMARU-03: Cash/Card transactions, Installments, Cards, Budgets
└── OROCHIMARU-04: Shared Exchanges, Piggy Bank, FinancialAudit & Rollback

Batch 3: Expressive Domain & Document Pipelines
├── OROCHIMARU-05: Category Hierarchy, Composite LineItems, Subscriptions
└── OROCHIMARU-06: Attachments, NF-e/NFC-e XML Parser, OCR Pipeline

Batch 4: UI, Jobs & Cutover
├── OROCHIMARU-07: React + TS Frontend, Typed API & Rust Job Worker
└── OROCHIMARU-08: Rails-vs-Rust Golden Parity Suite & HMG Cutover

Batch 5: Rails UI/UX Parity (Visual & Interaction Cutover)
├── OROCHIMARU-09: App Shell, Dark Mode, Iosevka Typography & 2-Tier Tabs
├── OROCHIMARU-10: Ledger Workspace, Month/Year Scroller, Bulk Actions & Mobile FAB
├── OROCHIMARU-11: Interactive Balances, Breakdown Charts & Trend Widgets
└── OROCHIMARU-12: Domain Dialogs, Customization Pickers & Secondary Screens
```

## DEFERRED TO SPRINT 7

- **NARUTO-06 (Consolidated Balance Dashboard)**: Postponed from Sprint 5, skipping
  Sprint 6 (`OROCHIMARU`), to be implemented natively on the Rust codebase in **Sprint 7**
  once the rewrite and parity cutover are complete.

## CONCLUSION

`OROCHIMARU` is a deliberate pause on new product features in order to make a
structural leap. By preserving the existing PostgreSQL schema, `bcrypt` credentials,
and ActiveStorage blobs while replacing the Ruby/Rails + Hotwire stack with a typed
Rust API (`axum` + `sqlx`) and a React + TypeScript frontend, the application sheds
runtime overhead and gains compile-time guarantees across every monetary calculation,
audit record, API contract, and parser. Once `OROCHIMARU-08` passes parity verification, the existing Rails HMG deploy is retired in
favour of the Rust binary running against the HMG database, with subsequent Rust
deploys targeting only HMG while production remains on Rails until ready for full
cutover. Sprint 7 then picks up `NARUTO-06` and future features directly on the Rust
stack.

## SPRINT 6 STATUS

| Feature | Scope | Status |
| --- | --- | --- |
| `OROCHIMARU-01` | Rust workspace (`domain`, `db`, `web`, `jobs`, `fiscal`), `sqlx` schema contract & `ts-rs` | Done |
| `OROCHIMARU-02` | Devise `bcrypt` parity, JWT auth, `Context` isolation, friendships & notifications | Done |
| `OROCHIMARU-03` | Cash/card ledger, installments, closing-date rollover, reference merges & budgets | Done |
| `OROCHIMARU-04` | Shared exchanges, Piggy Bank IOF valuation & `FinancialAudit` rollback | Done |
| `OROCHIMARU-05` | Category subtree hierarchy, polymorphic `LineItem` routing & subscriptions | Done |
| `OROCHIMARU-06` | ActiveStorage local sharding, NF-e/NFC-e XML parser & `tesseract` OCR draft pipeline | Done |
| `OROCHIMARU-07` | React + shadcn/ui + PWA frontend, Tauri v2 Windows/Linux shell & `finance-jobs` worker | Done |
| `OROCHIMARU-08` | Kamal `/up` parity suite, `Dockerfile.homolog` single binary, `.github/workflows/rust_ci.yml` & HMG cutover runbook | Done |
| `OROCHIMARU-09` | App shell, dark/homolog theme, Iosevka typography, Rails Auth & 2-tier dynamic tabs | In Progress |
| `OROCHIMARU-10` | Ledger workspace, Month/Year scroller, currency/date inputs, bulk action bar & mobile FAB | Pending |
| `OROCHIMARU-11` | Interactive balance dashboard, trend/extremes charts & monthly breakdown visualizations | Pending |
| `OROCHIMARU-12` | Domain pickers, merge previews, Piggy Bank reconciliation, subscription drawers & PIX donate | Pending |

Production (`config/deploy.yml`, `finance_production`) remains untouched on Rails 8.1;
all HMG deploys (`config/deploy.homolog.yml`, `finance_homolog`) target the Rust + React
single-binary container (`Dockerfile.homolog`).
