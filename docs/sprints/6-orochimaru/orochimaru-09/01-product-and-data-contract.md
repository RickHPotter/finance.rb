# OROCHIMARU-09 — App Shell, Dark Mode, Iosevka Typography & 2-Tier Tabs: Contract

## Status

In progress — initialized on branch `feature/orochimaru-09` (branched from `feature/orochimaru-08`).

## Goal

Replace the bare light-only developer scaffold in `web/src/` with the visual design language, shell chrome, typography, Dark/Light theme persistence, Auth layout, and 2-tier contextual navigation hierarchy of the Rails application (`Views::Layouts::Application`, `Views::Shared::Tabs`, `Views::Shared::AppFooter`, `TabsConcern`, and `app/views/layouts/auth.html.erb`).

---

## Visual & Behavioral Contract

### 1. Design Tokens, Dark Mode & Iosevka Typography
- `@custom-variant dark (&:where(.dark, .dark *));` in `web/src/index.css` so `.dark` on `<html>` activates all dark-mode surfaces deterministically (matching `Views::Layouts::Application`).
- Bundle `IosevkaTermSlabNerdFont-Regular.ttf` (`font-family: "Iosevka"`) via `@font-face` in `web/public/fonts/` and set it as default body font.
- Outer backdrop uses the Rails gradient/dark canvas (`bg-linear-to-r from-gray-600 via-gray-900 to-gray-900` in homolog/non-prod or dark slate canvas) wrapping a centered `PageCard` (`max-w-[1420px] rounded-lg bg-white shadow-md dark:border-slate-800 dark:bg-black`).
- Persist theme (`"light" | "dark" | "system"`) in `window.localStorage["finance.theme"]`, initialize from authenticated `me.preference.theme`, and allow instant switching via `AppFooter` (`◐ Light` / `Dark`), persisting to `PATCH /api/v1/profile` when authenticated.

### 2. Rails Shell Chrome & Auth Layout
- Desktop sticky corner pills matching `Views::Layouts::Application`:
  - Top-left: Context badge (`Context: <active_context.name>`).
  - Top-right: Sign out pill (`Sign out` + icon).
  - Bottom-left: Donate pill (`Donate` + heart icon -> `/donate`).
- `AppFooter` (`Views::Shared::AppFooter` parity): mobile control strip + desktop Light/Dark toggle & `PT-BR` / `EN` flag buttons (`PATCH /api/v1/preferences/locale` when authenticated, local pre-login state when signed out), Web Push bell trigger, and external Docs link (`https://rickhpotter.github.io/30fev_docs.ts/`).
- `LoginPage` matches `app/views/layouts/auth.html.erb` + `devise/sessions/new.html.erb`: black backdrop, Sept Mizu `logo_3.png`, white centered auth card with icon-prefixed email/password inputs, purple/indigo primary submit button, and bottom `PT-BR` / Docs / `EN` strip.

### 3. Two-Tier Contextual Tabs & Route Alignment
- Replace the flat 16-link header with Rails' 5 Main Tabs (`Data`, `Card`, `Cash`, `Hub`, `Profile`) and dynamic contextual Sub-Tabs:
  - **Data**: `Accounts`, `Cards`, `Categories`, `Entities`
  - **Card**: dynamic list of active `UserCard` names + `Search` (or `New Card` when empty)
  - **Cash**: `Pix` (Cash Transactions), `Budget`, `Investment` (Piggy Banks), `Subscriptions`
  - **Hub**: `Balance`, `Contexts`, plus admin-only `Health Check` and `Audit`
  - **Profile**: `Me` (Settings), `Friendships`, `Conversations`
- Pulsing notification indicator dots on main/sub-tabs when due-today installments, pending friendships, or unread conversations exist.
- Authenticated users visiting `/` automatically land in the financial workspace (respecting `preference.landing_page` -> `/cash`, `/card-transactions`, or `/analysis`), while `/status` remains accessible under `Hub -> Health Check`.
