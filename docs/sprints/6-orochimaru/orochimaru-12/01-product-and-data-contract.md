# OROCHIMARU-12 — Domain Pickers, Merge Previews, Piggy Bank Reconciliation, Subscription Drawers & PIX Donate: Contract

## Status

In progress — initialized on branch `feature/orochimaru-12` (branched from `feature/orochimaru-11`).

## Goal

Complete Rails UI parity across remaining secondary domain screens and rich controls: `ColourPicker` + WCAG 4.5:1 Category accessibility panel, strict merge preview modal, Piggy Bank reconciliation dialog with `CurrencyInput`, Subscription detail/lifecycle drawer, Credit Card limit `CurrencyInput`, and the 6-tier PIX `DonationPage`.

---

## UI & Behavioral Contract

### 1. Category Colour Accessibility & Merge Modal (`Components::ColourPicker` + `CategoryColourAccessibilityFields`)
- Curated Rails palette grid (`COLOURS`) + native `<input type="color">` + hex input (`#cat-colour`), `auto` / `manual` foreground contrast toggle, live WCAG 2.1 contrast ratio badge (`>= 4.5:1`), and live Category badge preview.
- Strict Merge opens an interactive `ModalDialog` summarizing `transfer_count`, `collapse_count`, `conflict_count`, blockers (`reason_code`), and confirmed execution.

### 2. Piggy Bank & Subscription Domain Flows
- `PiggyBanksPage` uses `CurrencyInput` & `DatetimePickerInput` (today defaults) and opens a Reconciliation Preview modal with delta, safe installment date, and one-click Apply.
- `SubscriptionsPage` supports opening a Subscription Detail modal (`GET /api/v1/subscriptions/:id`) viewing attached cash/card items and firing `pause` / `resume` / `finish` lifecycle events.

### 3. PIX Donation Page & Card Currency Inputs
- `/donate` (`Views::Static::Donation`) presents all 6 PIX contribution tiers (`R$ 2.00`..`R$ 50.00`), modal preview with deterministic QR card + copyable PIX key (`navigator.clipboard.writeText` + feedback).
- `CardsAccountsPage` upgrades `credit_limit` input to `CurrencyInput`.
