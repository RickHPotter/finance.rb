# OROCHIMARU-12 — Implementation Slices

## Status

In progress — **Slice 1** complete; **Slice 2** next.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | `ColourPickerField`, WCAG 4.5:1 Accessibility Preview & Category Merge Modal | Done |
| Slice 2 | `PiggyBanksPage` Currency/Reconciliation Modal & `SubscriptionsPage` Detail Drawer | Pending |
| Slice 3 | 6-Tier PIX `DonationPage`, Card `CurrencyInput` & Final Sprint 6 Sign-Off | Pending |

---

## Slice 1 — Category Colour Picker & Strict Merge Modal

### Goal
Build `ColourPickerField` matching `Components::ColourPicker` and `CategoryColourAccessibilityFields` (curated Rails swatches, hex + color input, auto/manual foreground mode, live WCAG contrast badge) and wire strict merge confirmation modal into `CategoriesPage.tsx`.

---

## Slice 2 — Piggy Bank Reconciliation & Subscription Detail Flows

### Goal
Replace raw cent/date inputs in `PiggyBanksPage.tsx` with `CurrencyInput` + `DatetimePickerInput`, move reconciliation preview/apply into `ModalDialog`, and add Subscription Detail + `finish` lifecycle drawer in `SubscriptionsPage.tsx`.

---

## Slice 3 — PIX Donation Page, Card Limit Input & Sprint 6 Sign-Off

### Goal
Replace the `/donate` placeholder with full 6-tier `DonationPage.tsx` (PIX copy-and-paste modal + clipboard feedback), upgrade `CardsAccountsPage.tsx` credit limit with `CurrencyInput`, mark `SPRINT_6.md` completely Done (`OROCHIMARU-01`..`12`), and run full workspace CI verification.
