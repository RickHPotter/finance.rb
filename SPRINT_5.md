# SUMMARY

<!--toc:start-->
- [SUMMARY](#summary)
  - [INTRODUCTION](#introduction)
  - [SPRINT V: NARUTO](#sprint-v-naruto)
    - [NARUTO-01: Create category hierarchy](#naruto-01-create-category-hierarchy)
    - [NARUTO-02: Add bulk and composite transactions](#naruto-02-add-bulk-and-composite-transactions)
    - [NARUTO-03: Attach documents and import Brazilian fiscal receipts](#naruto-03-attach-documents-and-import-brazilian-fiscal-receipts)
    - [NARUTO-04: Extend subscriptions with salary support and bulk operations](#naruto-04-extend-subscriptions-with-salary-support-and-bulk-operations)
    - [NARUTO-05: Add pre-paid and debit card support](#naruto-05-add-pre-paid-and-debit-card-support)
    - [NARUTO-06: Consolidate card and account balance dashboard](#naruto-06-consolidate-card-and-account-balance-dashboard)
    - [NARUTO-07: Harden fiscal import for NF-e and monetary accuracy](#naruto-07-harden-fiscal-import-for-nf-e-and-monetary-accuracy)
    - [NARUTO-08: Read screenshots and photographed documents with OCR](#naruto-08-read-screenshots-and-photographed-documents-with-ocr)
  - [IMPLEMENTATION ROADMAP & BATCHES](#implementation-roadmap--batches)
  - [IDEAS](#ideas)
    - [Query language for advanced filtering](#query-language-for-advanced-filtering)
  - [CONCLUSION](#conclusion)
<!--toc:end-->

## INTRODUCTION

Sprint 4 leaves the application with a strong audit and rollback foundation, a
consistent component stack, and several domain expansions: Piggy Bank linked cash
flows, monthly analysis, persistent financial auditing, a health-check workspace,
conversation lifecycle, explicit friendships, readable category colours, correct Turbo
navigation, editable allocations, hardened ledgers, predictable selectors and merges,
and Piggy Bank net-value reconciliation.

The next sprint should use that infrastructure deliberately rather than building around
it. Naruto focuses on making the core financial record more expressive in four
dimensions: categories gain structural depth through parent/child grouping; a single
real-world purchase can be described as one transaction with multiple named line items;
transactions can carry documentary evidence such as receipts, NF-e XML, and
orçamentos, with fiscal-receipt import into line items; and the financial
instrument set expands to include recurring income
(salary as subscription), pre-paid and debit cards, and a consolidated view of the
user's full liquid position. Follow-up features harden NF-e imports and monetary
accuracy, then add OCR-assisted entry from screenshots and photographed documents.

None of these capabilities require reopening Sprint 4's exchange, rollback, or
reference merge work. They compose cleanly on top of it.

## SPRINT V: NARUTO

### NARUTO-01: Create category hierarchy

Status: closed per user confirmation. Category hierarchy, selection, filtering,
grouped display, and status cascade have been manually verified.

Goal: let users organise categories into a two-level parent/child hierarchy so a
family of related spending can be grouped without polluting the flat list.

A parent category is a presentational label (e.g. "HSH" for Home Sweet Home). Its
children are the selectable leaves used on transactions (e.g. "HSH - ASSETS",
"HSH - SUPPLIES", "HSH - LABOUR"). Transactions are always tagged to leaf categories;
the parent is a grouping label only.

Locked V1 direction:

- add `parent_category_id bigint` (nullable, FK, indexed) to `categories`; a
  category without a parent remains a standalone top-level category
- enforce a maximum depth of two through a model validation: a parent cannot itself
  have a parent
- block self-reference with a DB check constraint and a model validation
- child categories are named cleanly without parent prefix (e.g. `LABOUR`, not `HSH - LABOUR`)
- category name uniqueness is scoped to `(user_id, parent_category_id)` using
  `NULLS NOT DISTINCT`, allowing different parents to each have a child with the same name (e.g. `SUPPLIES`)
- direct transactions on parent categories are fully permitted (for niche one-offs and smooth transition)
- child categories render with a compound visual badge: `[ HSH [ LABOUR ] ]`
- both parent and child categories are selectable in transaction forms; typing parent name matches
  both the parent and all its subcategories
- filtering by a parent category encompasses the parent's transactions plus all its subcategories'
  transactions (`category.subtree_ids`); filtering by a child category selects only that child
- deactivating a parent cascades to deactivate all its children
- built-in system categories were flat in NARUTO-01; NARUTO-04 later makes only its
  four subscription-family built-ins eligible as directly selectable parents of
  custom children, while unrelated built-ins remain flat
- the `FinancialAuditable` skip list on `Category` requires no change; the new
  foreign key column carries no financial counter

Coverage:

- model specs: scoped uniqueness, self-reference validation, depth-limit validation,
  parent direct transactions, cascade deactivation, subtree_ids and rollups
- component specs: `CategoryBadge` compound visual for subcategories
- request specs: create child with clean name, scoped uniqueness, parent and child transactions,
  hierarchical search filtering
- factory: `:child_category` trait setting `parent_category_id`

References:

- [product and data contract](docs/sprints/5-naruto/naruto-01/01-product-and-data-contract.md)
- [implementation slices](docs/sprints/5-naruto/naruto-01/02-implementation-slices.md)
- [decisions and test matrix](docs/sprints/5-naruto/naruto-01/03-decisions-and-test-matrix.md)

### NARUTO-02: Add bulk and composite transactions

Status: closed per user confirmation. The original split-purchase scope was extended to cover per-line-item
friend repayments and exchange notifications. The transaction breakdown and that
friend-aware extension belong to NARUTO-02; NARUTO-03 only adds receipt/document
handling and the fiscal-document import workflow that can prefill these line
items. The implementation history and current verification limits are recorded in the
[NARUTO-02 implementation status](docs/sprints/5-naruto/naruto-02/02-implementation-slices.md).

Goal: let one `CashTransaction` or `CardTransaction` carry multiple named line items,
each with its own description, price, category, and optional entity, so a single
real-world purchase that spans multiple categories (an Amazon order, a supermarket
trip, a home supply run) can be described as one financial record.

The parent transaction is the payment record; the line items are the semantic
breakdown. Simple transactions (no line items) are untouched.

Locked V1 direction:

- new polymorphic `line_items` table with `transactable_type` / `transactable_id`
  referencing `CashTransaction` or `CardTransaction`
- `LineItem` includes `CategoryTransactable`, `EntityTransactable`, and
  `FinancialAuditable`; each line item therefore has its own `category_transactions`
  and `entity_transactions` rows through the same polymorphic join tables already used
  by `CashTransaction` and `CardTransaction`
- parent transaction price must equal the sum of line item prices; validated on save
- one or more active line items activate composite mode; zero line items keep the
  transaction simple. The form presents a "Split Purchase" tab. This replaces the
  earlier two-item minimum so a one-product fiscal receipt can retain its item row.
- split purchase is available for exchange requests and `BORROW RETURN` transactions,
  which may allocate across multiple entities; it is unavailable for `EXCHANGE RETURN`
  projections and other system-managed transaction types
- when a transaction is composite, the parent's own category/entity join records are
  deprecated; reporting and rollback route through line items
- a line item's category is optional; when set, it must be a leaf category
- card installments carry only price and date; the breakdown lives on the parent
  transaction and does not propagate to installments
- a rollback adapter `Audit::Rollback::Adapters::LineItem` is required; attaching
  composite mode is a financial mutation and must be recoverable
- the subscription `subscription_id` FK remains on the parent transaction;
  a composite transaction may be linked to a subscription
- each line item can hold its own repayment allocation and, for cash friend exchanges,
  its own loan/reimbursement intent and exchange schedule; details are edited in the
  shared entity repayment modal and notifications are grouped by friend and intent
- changing a line-item price refreshes its repayment amount and unpaid exchange
  schedule using the saved return percentage; changes that conflict with paid exchanges
  are rejected rather than silently rewriting paid history

Coverage:

- model specs: price-sum validation, one-item composite mode, optional leaf-category
  validation, cascade of audit versions
- request specs: create composite cash transaction, create composite card transaction,
  reject mismatched price sum
- service specs: rollback adapter for LineItem create, update, destroy

References:

- [product and data contract](docs/sprints/5-naruto/naruto-02/01-product-and-data-contract.md)
- [implementation slices](docs/sprints/5-naruto/naruto-02/02-implementation-slices.md)
- [decisions and test matrix](docs/sprints/5-naruto/naruto-02/03-decisions-and-test-matrix.md)

Explicitly out of scope:

- multi-context line items
- CSV import of composite transactions
- three or more nesting levels for line items
- parsing fiscal receipts (NARUTO-03 owns that workflow; its prefill target is this line-item form)

### NARUTO-03: Attach documents and import Brazilian fiscal receipts

Status: **closed on 2026-10-28 per user confirmation.** NARUTO-03 V2 attachment
hardening and the supported V3 fiscal-import flow are complete. Fiscal-document
duplicate protection was moved to NARUTO-07.

Cash/card index pages open an import modal where authorized XML, Goiás signed QR,
Paraná NFC-e key/QR, PDF text, or a readable image QR can prefill an unsaved
transaction with line items. Imported uploads can be retained as transaction receipts;
category/entity defaults can be applied to all rows and exceptions edited individually.
Goiás key-only lookup remains unavailable because its public page requires a browser
challenge. The supported cash/card import flows have been manually exercised. Duplicate
fiscal-document protection, NF-e support, and monetary reconciliation are NARUTO-07
work; OCR of screenshots and documents moves to NARUTO-08. Broader state coverage is
optional; see
the [NARUTO-03 status and plans](docs/sprints/5-naruto/naruto-03/01-product-and-data-contract.md).

Goal: allow any `CashTransaction`, `CardTransaction`, or `LineItem` to carry one or
more file attachments as documentary evidence, and convert a supported Brazilian cupom
fiscal into reviewable line items in a cash or card transaction draft.

`ActiveStorage` is configured and its tables already exist. V1 added model declarations,
validators, and cash/card upload and display UI. Attachment security and durable
production storage were addressed in the NARUTO-03 V2 plan below.

Locked V1 direction:

- `has_many_attached :receipts` on `CashTransaction`, `CardTransaction`, and `LineItem`
- accepted content types: PDF, JPEG, PNG, HEIC, XML, ZIP
- maximum 10 MiB per file of any accepted type (including every picture), five files
  per record; enforced by model-level validators on all three hosts
- direct upload to ActiveStorage from the browser; no full-page reload
- per-file upload progress rendered by Stimulus in the browser
- attachment delete is audited in the parent transaction's `AuditVersion` metadata
  rather than as a standalone rollback-capable operation; attachments are documentary
  evidence, not financial mutations
- rolling back a transaction does not remove its attachments
- a paperclip icon badge appears on transaction index rows that have attachments
- expanded transaction detail shows a file list with download links and a delete action
- V2 authorizes receipt downloads and direct uploads and identifies deletions by
  attachment; the user confirmed its release checks complete on 2026-10-28

Fiscal document import depends on NARUTO-02's transaction line-item form. The
`naruto-03-v2` branch implements the first supported paths: uploaded authorized XML,
Goiás signed QR URL, Paraná NFC-e key/QR, PDF text extraction, and image/camera QR
scanning. These create a reviewable cash/card draft; a short cupom number alone is not
a lookup key. Source limitations and the completed flow are recorded in
`05-v3-brazilian-fiscal-import-plan.md` (the V3 label is the completed supported-source
phase, not the branch name). Duplicate protection moved to NARUTO-07.

Coverage:

- model specs: file type rejection, byte size rejection, max-count enforcement
- request specs: upload, download, delete on cash and card transactions

References:

- [product and data contract](docs/sprints/5-naruto/naruto-03/01-product-and-data-contract.md)
- [implementation slices](docs/sprints/5-naruto/naruto-03/02-implementation-slices.md)
- [decisions and test matrix](docs/sprints/5-naruto/naruto-03/03-decisions-and-test-matrix.md)
- [V2 attachment hardening plan](docs/sprints/5-naruto/naruto-03/04-v2-development-plan.md)
- [V3 Brazilian fiscal import plan](docs/sprints/5-naruto/naruto-03/05-v3-brazilian-fiscal-import-plan.md)

Explicitly out of scope for the current attachment and fiscal-import plan:

- bank statement PDF parsing
- NF-e model 55 expansion and document-level monetary accuracy (NARUTO-07)
- OCR of screenshots, photos, printed cupoms, NF-e, NFC-e, and orçamentos (NARUTO-08)

### NARUTO-04: Extend subscriptions with salary support and bulk operations

Status: closed per user confirmation. The
salary/OTHER families, subscription kind/main-category forms, atomic bulk operations,
and rollback hardening are implemented with focused specs. Manual testing has passed
including the SALARIO income-subscription flow after fixing an accidental
duplicate-category lookup and the PWA index styling review. The signed-total,
cash-only income, immutable-kind, category-choice, and atomic bulk-edit decisions are
locked. See the
[NARUTO-04 product contract](docs/sprints/5-naruto/naruto-04/01-product-and-data-contract.md)
and [implementation slices](docs/sprints/5-naruto/naruto-04/02-implementation-slices.md).

Goal: extend the existing `Subscription` (`finance_subscriptions`) model with three
improvements: salary as a first-class subscription kind, bulk status and allocation
changes, and verified rollback audit coverage.

Before NARUTO-04, subscriptions could already contain positive or negative linked transactions,
but had no explicit income/expense kind. Salary, freelance retainers, and rental income
belong in the same recurring workflow and need that distinction. Bulk edit allows pausing
or finishing a set of subscriptions in one audited action. Rollback audit verification
confirms the existing adapter covers every mutation path before new paths are added.

Current direction:

- add `subscription_kind varchar NOT NULL DEFAULT 'expense'` and `main_category_id`
  to `finance_subscriptions`; existing records backfill main `SUBSCRIPTION` while their
  current category join remains the optional **additional** category
- preserve signed cash/card transaction and installment prices; `Subscription#price`
  remains the derived signed sum, not an always-positive amount
- monthly analysis continues to classify actual installment signs; kind describes
  recurring intent and must not invert or double-count cash flow
- add localized salary built-ins, preserving existing `SALARY`/`SALARIO` category IDs
  and allocations and creating a locale-appropriate category only where missing
- add built-in parent categories `OTHER` and `OTHER INCOME`; `SUBSCRIPTION`, salary,
  and both OTHER parents are directly selectable and permit user-created children,
  without adding general category income/expense flags
- the create/edit form offers SUBSCRIPTION (Expense), SALARY (Income), OTHER (Expense),
  and OTHER (Income) as **main-category families**, each showing its custom children;
  the existing category input remains one optional **additional** category of any kind
- new income cash entries default positive; income subscriptions are cash-only and
  kind cannot change after creation, while same-kind category changes can update
  linked transaction allocations
- the selected main category replaces automatic `SUBSCRIPTION` tagging on linked
  transactions; selecting a child attaches that child only, plus any additional
  category (e.g. Netflix: main SUBSCRIPTION, additional LEISURE)
- bulk edit: selection on desktop rows and PWA cards, with localized actions when one
  or more subscriptions are selected
- supported bulk fields: `status`, **additional category**, `entity`; bulk does not
  change main category or kind
- bulk additional-category/entity actions replace allocations with an explicit clear action;
  invalid mixed-state status transitions reject the entire selection
- all selected records update atomically through existing validation/sync paths, with
  one request-scoped audit operation and one operation-level rollback action; no
  `operation_kind` database column exists
- extend the existing `spec/services/audit/rollback/subscription_adapter_spec.rb`
  to cover create, update, destroy, bulk edit, and the new `subscription_kind` field

Coverage:

- model specs: enum validation, price-direction semantics, bulk update isolation
- request specs: create income subscription, bulk status change, bulk category change
- service specs: rollback adapter for all mutation paths including `subscription_kind`
  and bulk edit

References:

- [product and data contract](docs/sprints/5-naruto/naruto-04/01-product-and-data-contract.md)
- [implementation slices](docs/sprints/5-naruto/naruto-04/02-implementation-slices.md)

Explicitly out of scope:

- automatic recurring transaction generation on a schedule
- salary split across multiple bank accounts
- start/end date enforcement or proration

### NARUTO-05: Add pre-paid card support

Status: prepaid manually exercised; broader manual acceptance remains. Debit is deferred: it is no longer offered when creating cards because purchases do not check or deduct the bank balance. Existing debit records and their backend behavior remain accessible for compatibility; this does not constitute supported debit balance tracking. Full `bin/ci` passed after the financial fixes, before later UI changes. No HMG/PROD claim.

Goal: introduce a `card_kind` enum on `UserCard` so not every card is assumed to be a
credit card with a billing cycle. This covers VA (Vale Alimentação) and VR (Vale
Refeição) benefit cards, gift cards, transport cards, and any pre-loaded
card where spending is direct rather than billed.

Currently recording a transaction on a VA/VR card causes the application to create
`Reference` billing records that are financially meaningless for a pre-paid instrument.
This ticket eliminates that assumption and is the prerequisite for the consolidated
balance dashboard in NARUTO-06.

Locked V1 direction:

- add `card_kind varchar NOT NULL DEFAULT 'credit'` to `user_cards` with string-backed
  enum values `credit`, `prepaid`, and `debit`; all existing user cards default to
  `credit` with no data migration required
- `days_until_due_date`, `due_date_day`, and `credit_limit` become nullable; validated
  as required only `if: :credit?`
- `min_spend` is also credit-only: nullable and nil for prepaid/debit, required for credit
- `find_or_create_reference_for` and `calculate_reference_date` are guarded with
  `if: credit?`; all call sites must guard before calling
- `prepaid` and `debit` cards do not generate `Reference` records or invoice cash
  transactions; each purchase has exactly one `CardInstallment` tracking purchase
  date/month/year, and the invoice-cash projection callbacks must be bypassed
- add `user_bank_account_id bigint` (nullable, FK referencing `user_bank_accounts`) to
  `user_cards` for the `debit` variant; require an account owned by the same user for
  debit, but do not deduct from its balance or create a linked cash transaction in V1
- block changing a card's kind once it has any transaction or Reference in any
  context; existing credit cards remain credit and keep their billing history
- the card form offers Credit / Pre-paid; existing debit cards retain their account
  selector for compatibility, but new debit cards are not offered in the form
- `Audit::Rollback::Adapters::UserCard` is updated to handle `card_kind` without
  breaking existing credit card rollbacks

Future-dated prepaid/debit purchases are planned entries: they start unpaid and need
explicit confirmation to become paid; passing their date does not auto-complete them.
Today/past purchases keep the existing date-based paid default.

Coverage:

- model specs: kind-conditional validation, reference creation guard, nullable billing
  fields on non-credit cards
- request specs: create pre-paid card, create debit card, create transaction on each,
  confirm no Reference is generated

References:

- [product and data contract](docs/sprints/5-naruto/naruto-05/01-product-and-data-contract.md)
- [implementation slices and acceptance matrix](docs/sprints/5-naruto/naruto-05/02-implementation-slices.md)

Explicitly out of scope:

- pre-paid card top-up recording convention (deferred to NARUTO-05 V2)
- debit card support, including available-balance checks and bank balance deduction (deferred to NARUTO-06)
- automatic card reload / top-up modelling

### NARUTO-06: Consolidate card and account balance dashboard

Status: **postponed to Sprint 7** (skipping Sprint 6, which is dedicated to the
Rust rewrite in [SPRINT_6.md](SPRINT_6.md)).

Goal: present recorded bank balances, available credit, and pre-paid spending in one
screen, grouping active credit cards, pre-paid cards, and bank accounts under their
respective sections. V1 cannot answer exact liquid funds: pre-paid remaining value
and debit purchases' bank-balance effects are not yet reconciled.

Locked V1 direction:

- add `cofrinho_reserve_cents integer` (nullable) to `user_cards`; this is the amount
  the user mentally sets aside from their credit limit as a permanent buffer (e.g.,
  R$ 2 000 never spent); nullable means not set
- model validation: `cofrinho_reserve_cents <= credit_limit` when both are present
- `UserCard#used_credit(context:)`: sum of unpaid `CardInstallment.price` for the card
  and context; computed at request time, not cached
- `UserCard#net_available_credit(context:)`: `credit_limit - used_credit - cofrinho_reserve_cents.to_i`
- `Logic::BalanceDashboard` presenter assembles all three sections for the current
  context and computes portfolio totals
- portfolio totals: total net credit available (sum of all credit cards' net available)
  and recorded bank balance (sum of active bank-account balances); any combined
  credit-plus-bank indicator must not be called liquid funds or owned money
- V1 scopes the dashboard to `current_context` only; an all-context aggregate toggle
  is deferred
- pre-paid cards show spending total only in V1; top-up tracking is deferred until the
  top-up recording convention is defined in NARUTO-05 V2
- bank balances do not yet incorporate NARUTO-05 debit-card purchases; establish a
  posting/reconciliation policy before presenting them as an exact liquid position
- `GET /balance` route, `BalanceController#index`, Phlex view `Views::Balance::Index`
- the `cofrinho_reserve_cents` field is editable from the user card edit form with a
  currency-masked input
- "Reserve" in English, "Cofrinho" in pt-BR for the `cofrinho_reserve_cents` label

Requires: NARUTO-05 (for `card_kind` distinction in the pre-paid section).

Coverage:

- model specs: `used_credit`, `net_available_credit`, cofrinho validation
- presenter spec: credit / pre-paid / bank sections with stubbed data, portfolio totals
- request spec: balance dashboard access, context isolation, cofrinho update

References:

- [product and data contract](docs/sprints/5-naruto/naruto-06/01-product-and-data-contract.md)

Explicitly out of scope:

- live bank API / Open Finance integration
- multi-currency consolidation
- investment and piggy bank balances (they have their own pages)
- historical balance trend chart

### NARUTO-07: Harden fiscal import for NF-e and monetary accuracy

Status: **closed on 2026-11-12 following user manual acceptance.** This extends
NARUTO-03's supported NFC-e/cupom import and implements duplicate-document protection.
NARUTO-03 remains closed.
Create discounts as dedicated first line items through Add Discount
or fiscal import, with fixed DISCOUNT category and no entity, while preserving product
amounts; warn on a duplicate completed transaction in the current context and
allow an explicit intentional repeat. For a saved-receipt duplicate, offer to open the
existing receipt or explicitly save another. Reports retain original product-category
amounts and show discounts separately under DISCOUNT. Source-identified freight is a
separate charge line. Deleted records do not trigger duplicate warnings; other charge
semantics require fixture-based investigation.

Goal: harden the existing basic authorized-XML parser for NF-e (model 55) documents
and investigate the fiscal fields and document-level adjustments needed to represent
NF-e and NFC-e transactions accurately. The parser accepts model-55 and model-65
`nfeProc` documents and checks the supplied protocol as described in the contract.
The user successfully imported a real NF-e XML; automated model-55 fixtures are synthetic.
Use supplied XML; evaluate broader DANFE PDF support and
state-specific public consultation separately. A 44-digit
key alone is not a promise of automatic XML or product-row retrieval: the official
NF-e consultation has a browser challenge, and distribution of XML has separate
authorization requirements.

The analysis must inventory quantities, units, unit prices, product totals, discounts,
freight, insurance, other charges, taxes, payments, and issuance/cancellation status;
identify which fields belong on the transaction, each `LineItem`, or provenance-only
metadata; and explain how item totals reconcile with the payable amount. Do not
silently alter product prices or invent a balancing item. Present any discrepancy for
review. Preserve the original document and source/provenance metadata. The
reported Goiás NFC-e case has R$119.95 in products, R$10.00 in discounts, and R$109.95
payable; the discount must be captured and explained automatically. Define duplicate
checks for saved drafts and completed cash/card transactions using the fiscal key,
with a clear policy for intentional repeats and user/context scope.

Coverage: synthetic model-55 XML fixtures, malformed/unsupported documents, item and
document totals with discounts/charges, status and date handling, cash/card prefill,
attachments, and rejection or review of unresolved differences.
The user accepted the remaining limitations: real Goiás adjustment and other complex
examples can be investigated when available; Paraná adjustment extraction and other
unrecognized charges are not normalized. Unsigned old drafts and old transactions
have no trusted fiscal identity for duplicate matching. OCR is NARUTO-08 work.

References: [product contract](docs/sprints/5-naruto/naruto-07/01-product-and-data-contract.md),
[implementation slices](docs/sprints/5-naruto/naruto-07/02-implementation-slices.md), and
[field inventory](docs/sprints/5-naruto/naruto-07/03-field-inventory-and-reconciliation.md).

### NARUTO-08: Read screenshots and photographed documents with OCR

Status: delivered; complete across Slices 0 through 4.

Goal: speed up transaction creation from screenshots and photos, not only fiscal
receipts. Support reviewable extraction from ordinary purchase screenshots,
orçamentos, NF-e, NFC-e, and printed cupoms where no usable XML or online lookup is
available. OCR is an assistive draft source, never an authoritative transaction save.

Investigate a privacy-preserving, bounded OCR pipeline with confidence signals and
clear review of uncertain descriptions, dates, totals, and line items. Reuse structured
XML/QR/lookup data when available and compare it with OCR rather than silently choosing
one source. In particular, faded cupom ink may defeat OCR while a QR code works—or
damage the QR while printed text remains legible. Try both routes where possible and
show the user which data was recovered and which still needs manual correction.

Coverage: screenshots, clear/faded cupoms, unreadable QR, conflicting OCR/structured
values, multi-item documents, privacy/security limits, and user correction before save.

Reference: [OCR-assisted transaction entry development plan](docs/sprints/5-naruto/naruto-08/01-product-and-data-contract.md).

## IMPLEMENTATION ROADMAP & BATCHES

The eight tickets are grouped into five development batches based on their dependencies
and risk profile. Batches 1 and 2 establish the foundational data model changes that
subsequent batches build on. Batch 3 is fully independent and can start any time.

```
Batch 1: Data Model Foundations (start here — unblocks everything else)
├── NARUTO-01: Category Hierarchy
│   ├── Migration: add parent_category_id to categories with scoped uniqueness
│   ├── Model validations: no self-reference, max-depth-1, parent can receive tx
│   ├── HasActive cascade: deactivating parent deactivates children
│   └── Specs: model + request
└── NARUTO-05: Pre-paid / Debit Card Support
    ├── Migration: add card_kind, nullable billing fields, user_bank_account_id FK
    ├── Model: kind-conditional validations, reference creation guard
    ├── Form: card type toggle, conditional billing fields, debit bank account selector
    └── Specs: model + request

Batch 2: Transactional Depth (requires Batch 1)
├── NARUTO-02: Bulk / Composite Transactions  [requires NARUTO-01]
│   ├── Migration: new line_items polymorphic table
│   ├── Model: LineItem with CategoryTransactable, EntityTransactable, FinancialAuditable
│   ├── Rollback adapter: Audit::Rollback::Adapters::LineItem
│   ├── Form: "Split purchase" toggle, dynamic line-item list, running total
│   └── Specs: model + request + rollback
└── NARUTO-06: Consolidated Balance Dashboard  [requires NARUTO-05]
    ├── Migration: add cofrinho_reserve_cents to user_cards
    ├── Service: Logic::BalanceDashboard presenter
    ├── Route + View: /balance with credit/prepaid/bank sections
    └── Specs: presenter + request

Batch 3: Independent Enhancements (can start any time, no blockers)
├── NARUTO-03: Transaction Attachments and NFC-e Import
│   ├── has_many_attached :receipts on CashTransaction, CardTransaction, LineItem
│   ├── File validators: content type + byte size
│   ├── Upload UI: Stimulus attachment-upload-controller, direct upload, browser progress
│   ├── Display: attachment list, paperclip badge on index rows, delete action
│   ├── Fiscal import: supported XML/QR sources, saved inbox, cash/card prefill
│   └── Closed; duplicate-import protection moved to NARUTO-07
└── NARUTO-04: Subscription Enhancements
    ├── Migration: add subscription_kind and main_category_id to finance_subscriptions
    ├── Built-in: localize/reconcile SALARY/SALARIO; four family parents allow children
    ├── Form: four main families + optional additional category, positive cash-only income
    ├── Bulk edit: desktop/PWA selection, atomic server mutation, existing audit operation
    ├── Rollback audit verification: extend the existing adapter spec
    └── Specs: model + request + rollback adapter

Batch 4: Integration & Reporting (after Batch 2 merges)
├── Update monthly analysis to route category/entity totals through line items
│   when transaction is composite (affects NARUTO-02 + existing reports)
├── Verify income subscription installments appear on the income side without
│   overriding monthly analysis' signed-amount classification (NARUTO-04)
└── Update balance dashboard to reflect debit card transactions correctly (NARUTO-06)

Batch 5: Fiscal Accuracy and Assisted Entry (after NARUTO-03)
├── NARUTO-07: NF-e model 55 import, monetary accuracy, and duplicate protection
│   ├── Analyze source fields, status, and total reconciliation before schema decisions
│   ├── Extend supplied authorized-XML parsing and reviewable cash/card prefill
│   └── Test adjustments, provenance, and unresolved differences
└── NARUTO-08: OCR-assisted entry for screenshots, cupoms, NF-e/NFC-e, and budgets
    ├── Define local/privacy-safe extraction and uncertainty review
    ├── Combine OCR with available XML/QR evidence, especially on faded cupoms
    └── Keep the normal transaction form and user confirmation as the save gate
```

## IDEAS

### Query language for advanced filtering

Consider a free-form query language, or first reserve a parser parameter, for advanced
transaction filtering beyond the current explicit controls.

This is intentionally an idea rather than committed Sprint 5 scope. The existing
`sort` + `direction` contract and dedicated filter fields cover the important daily
workflows, while a query grammar would add substantial parsing, validation,
localization, discoverability, and test complexity.

## CONCLUSION

Naruto should leave the application able to model the financial complexity of a real
household: purchases that span multiple categories and users, instruments that are not
credit cards, recurring incomes alongside recurring expenses, and the ability to attach
documentary evidence to any financial record.

`NARUTO-01` establishes the structural precondition for the rest of the sprint by
giving categories a two-level hierarchy that transaction selectors, line items, and
reporting can build on. `NARUTO-02` composes on top of that hierarchy to let a single
payment describe its own semantic breakdown through named line items, each with its
own category and entity. `NARUTO-03` turns every transaction from a data record into a
linked document, using the ActiveStorage infrastructure already present in the schema.
`NARUTO-04` completes the subscription model by adding a first-class income kind,
bulk operations, and verified rollback coverage so salary and subscriptions live in
the same domain without ambiguity. `NARUTO-05` removes the assumption that every card
is a credit card, cleanly separating pre-paid and debit instruments from billing cycle
logic and making the data model accurate before the balance dashboard reads it.
`NARUTO-06` is **postponed to Sprint 7** (skipping Sprint 6, which is dedicated to
the Rust rewrite). When delivered in Sprint 7, it will assemble a context-scoped
overview of credit available, pre-paid spending, and recorded bank balances with a
user-defined cofrinho reserve; it is not an exact liquid-position calculation until
top-ups and debit posting are designed.
`NARUTO-07` extends fiscal import to NF-e while investigating the fields and
adjustments required for accurate totals. `NARUTO-08` adds OCR-assisted drafts from
screenshots and photographed documents, including a fallback for damaged cupoms.

The sprint's proposed schema changes are additive and migration-safe. All eight tickets compose
on the KAKASHI-08 audit and rollback foundation: `LineItem` gets its own adapter,
`Subscription` rollback coverage is verified and extended, and `UserCard` rollback is
updated for the new kind field. No existing financial safety rules, exchange semantics,
reference merge behavior, or paid-history guards are modified.
