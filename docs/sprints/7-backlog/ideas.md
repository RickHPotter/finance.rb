# Sprint 7 Backlog — Ideas

## 1. Entity Types
- **Context**: All entities currently live in a flat list without a type/category distinction.
- **Proposed Sprint 7 work**:
  - Introduce entity types (e.g., `family`, `friends`, `userCards`) to classify and filter entities cleanly.
  - Expose entity type selection on entity forms and filtering/grouping across entity lists and transaction views.

## 2. Rewrite Piggy Bank (`Investments#index`)
- **Context**: The current Piggy Bank implementation inside `Investments#index` is insufficient and poorly structured.
- **Proposed Sprint 7 work**:
  - Redesign and rewrite the Piggy Bank workflow and UI in `Investments#index` so balances, contributions, reconciliations, and goals are clear and reliable.

## 3. Monthly Analysis (`/analysis`) Improvements
- **Context**: `https://30fev.com/analysis` covers the core monthly breakdown, but its clarity and utility can be improved.
- **Proposed Sprint 7 work**:
  - Improve charts, category/period breakdowns, comparisons, and overall usability on `/analysis`.

## 4. Tablet & Phone Responsiveness Tests and Fixes
- **Context**: Complex ledger, filter, and modal screens need systematic verification on smaller viewports.
- **Proposed Sprint 7 work**:
  - Audit, add responsive test coverage for, and fix layout/interaction issues across tablet and phone viewports.

## 5. Richer "Go Back" Navigation State
- **Context**: Navigating from a filtered list (e.g., `cashTransactions#index`) into a single record and going back loses the previously applied filters.
- **Proposed Sprint 7 work**:
  - Persist list view context (filters, search terms, period selection) in URL query params and/or navigation state so returning from detail/edit views restores the exact list state.

## 6. Web Push (VAPID) Delivery in `finance-jobs --due-payments`
- **Context**: `finance-jobs --due-payments` already sends localized EN/PT-BR HTML + plain-text email digests via SMTP, and push subscription CRUD plus `/api/v1/reminders/due_payments` are already implemented in Rust.
- **Why deferred**: Email reminders cover the production cutover; VAPID Web Push dispatch is not a blocker for migrating off Rails.
- **Proposed Sprint 7 work**:
  - Add VAPID key configuration (`VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT`) to `AppConfig` and `.kamal/secrets`.
  - Dispatch Web Push payloads (and clean up expired subscriptions) alongside the email digest inside `finance-jobs --due-payments`.

## 7. Retire Legacy Rails App & Files
- **Context**: Automatic Rails CI (`.github/workflows/continuous_integration.yml`) has been switched to manual `workflow_dispatch` now that Rust parity and scheduled jobs (`--daily-backup`, `--due-payments`) are complete.
- **Why deferred**: Keep legacy Rails files intact as a fallback until the Rust production deployment on `30fev.com` runs cleanly for a few days.
- **Proposed Sprint 7 work**:
  - Remove `app/`, `config/routes.rb`, `Gemfile*`, Rails `Dockerfile`, `.github/workflows/continuous_integration.yml`, and Rails-only scripts/rake tasks once production stability is confirmed.

## 8. Consolidate Card and Account Balance Dashboard (#94)
- **Context**: Carried over from Sprint 5 (Naruto) — [Issue #94](https://github.com/RickHPotter/finance.rb/issues/94) remains open.
- **Proposed Sprint 7 work**:
  - Present a single Balance Dashboard answering "how much money do I effectively have, and how much credit is available?" in one screen, grouping all active credit cards, pre-paid cards, and bank accounts under their respective sections.
