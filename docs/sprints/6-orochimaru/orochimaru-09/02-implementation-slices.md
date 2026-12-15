# OROCHIMARU-09 — Implementation Slices

## Status

Complete — all 3 slices delivered on branch `feature/orochimaru-09`.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Visual Design System, Dark Mode, Iosevka Shell Chrome & Rails Auth Layout | Done |
| Slice 2 | Two-Tier Contextual Tabs, Dynamic Card Sub-Tabs & Notification Badges | Done |
| Slice 3 | Landing Page Routing, Split Navigation Paths (`Accounts`/`Cards`/`Categories`/`Entities`/`Contexts`) & Tests | Done |

---

## Slice 1 — Visual Design System, Dark Mode, Iosevka Shell Chrome & Rails Auth Layout

### Goal
Establish Rails dark/gradient canvas, centered `PageCard`, `Iosevka` font, `@custom-variant dark` Tailwind v4 dark mode persistence (local + `preference.theme`), sticky corner pills (Context, Sign Out, Donate), `AppFooter` (Light/Dark toggle, `PT-BR`/`EN` flag switcher pre/post-login, push bell, docs link), and Rails-styled `LoginPage` with Sept Mizu `logo_3.png`.

---

## Slice 2 — Two-Tier Contextual Tabs, Dynamic Card Sub-Tabs & Notification Badges

### Goal
Replace the 16-link nav row with the Rails 5-tab (`Data`, `Card`, `Cash`, `Hub`, `Profile`) + contextual Sub-Tab bar, dynamically loading active `UserCard` tabs under `Card`, gating `Audit`/`Health Check` to admin users in `Hub`, displaying notification indicator dots, and supporting mobile scrollable pill tabs.

---

## Slice 3 — Landing Page Routing, Split Navigation Paths & Tests

### Goal
Route authenticated users on `/` according to `preference.landing_page` (`cash` / `card` / `balances`), wire dedicated routes for `/accounts`, `/cards`, `/categories`, `/entities`, `/contexts`, and `/donate`, relocate `StatusPage` to `/healthcheck` (`Hub -> Health Check`), and verify all shell, theme, auth, and navigation flows with Vitest + TypeScript.
