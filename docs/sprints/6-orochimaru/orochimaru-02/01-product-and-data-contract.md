# OROCHIMARU-02 — Authentication, Contexts, Profiles, Friendships & Conversations: Contract

## Status

In progress — **Slice 2** complete on branch `feature/orochimaru-02` (branched from `feature/orochimaru-01`).

## Goal

Replicate Rails user identity, Devise `bcrypt` password compatibility, `Context` isolation,
user profiles & preferences, friendships (`KAKASHI-12`), and conversation/notification
lifecycles (`KAKASHI-13`) on top of the `axum` + `sqlx` + React + Tauri foundation
established in `OROCHIMARU-01`, with zero breaking schema changes to the shared
`db/structure.sql` contract.

---

## Data & Behavioral Contract

### 1. Users & Authentication
- Table: `public.users` (`id`, `email`, `encrypted_password`, `confirmed_at`, `admin`, `public_id`, timestamps).
- **Password parity**: Verify existing Devise `encrypted_password` (`$2a$` / `$2b$` / `$2y$`) bcrypt hashes directly via the `bcrypt` crate so existing HMG/PROD users authenticate without resetting passwords.
- **Confirmed users**: Require `confirmed_at IS NOT NULL` on login (matching Devise `:confirmable`), returning structured error code `unauthorized` / `email_not_confirmed`.
- **JWT / Bearer tokens**:
  - `POST /api/v1/auth/login` → verifies email (trimmed, lowercased) + password, resolves active/main `Context`, returns `{ access_token, refresh_token, token_type: "Bearer", expires_in, user, active_context }`.
  - `POST /api/v1/auth/refresh` → validates `TokenKind::Refresh` JWT, verifies user still exists & is confirmed, validates requested/current `context_id` ownership, issues fresh `access_token` + rotated `refresh_token`.
  - `GET /api/v1/auth/me` → protected by `BearerAuth`, returns current `user`, `profile`, `preference`, and `active_context`.
- Note on `active_storage_blobs` / `active_storage_attachments`: User avatars remain on `user_profiles` / ActiveStorage until `OROCHIMARU-06` storage wiring.

### 2. Contexts & Isolation
- Table: `public.contexts` (`id`, `user_id`, `source_context_id`, `name`, `description`, `main`, `cloned_at`, `archived_at`, `scenario_key`, timestamps).
- Every user has one `main = true` context (`Main`). Derived contexts (`main = false`) have a non-null `scenario_key` (UUID).
- `ActiveContext` extractor enforces that any context ID passed via JWT claim or `X-Context-Id` header belongs to `auth.user_id` and is active (`archived_at IS NULL` for write operations).
- `user_preferences.active_context_id` stores the user's persisted active context (`integer` column in Postgres).
- Removal guard: only `derived` (`!main`), `archived` (`archived_at IS NOT NULL`), and childless (`derived_contexts.none?`) contexts can be deleted.

### 3. User Profiles & Preferences
- `public.user_profiles`: `user_id` (unique), `display_name`, `first_name`, `last_name`, `locale` (`en` / `pt-BR`), `timezone`, `sex`.
  - `display_name` is computed as `"#{first_name} #{last_name}".strip`, defaulting to `"User"` when blank.
- `public.user_preferences`: `user_id` (unique), `theme` (`system` | `light` | `dark`), `landing_page` (`cash_transactions` | `card_transactions` | `balance` | `investments` | `budgets` | `subscriptions` | `card_transactions_<id>`), `active_context_id`, `exchange_default_bound_type` (`standalone` | `card_bound`), `row_color_mode` (`badges_only` | `row_coloured`), `default_card_transaction_date_order`, `default_cash_transaction_date_order`, `default_cash_transaction_user_bank_account_id`.

### 4. Friendships (`KAKASHI-12`)
- Table: `public.friendships` (`id`, `user_id`, `friend_id`, `state`, `public_id`, `policies` jsonb, timestamps).
- States: `pending`, `accepted`, `rejected`, `blocked`, `removed`.
- Canonical uniqueness: `LEAST(user_id, friend_id), GREATEST(user_id, friend_id)` prevents duplicate pairs regardless of requester direction, and self-friendship (`user_id == friend_id`) is rejected.
- `policies` JSONB normalizes `auto_accept_actionable_messages` as a strict boolean.
- Revoking an `accepted` friendship triggers conversation access revocation.

### 5. Conversations & Notifications (`KAKASHI-13`)
- Tables: `public.conversations`, `public.conversation_participants`, `public.messages`, `public.message_actions`.
- Conversation kinds: `human` | `assistant`.
- Participant flags: `archived_at`, `muted_at`, `last_read_message_id`.
- Unread count per participant: latest (`superseded_by_id IS NULL`) messages authored by another user with `id > COALESCE(last_read_message_id, 0)`.
- `messages`: supports `human`, `transaction_notification`, `transaction_destroy_notification`, and `paid_state_sync` kinds with strict `action_state` invariants matching `db/structure.sql` check constraints.

---

## Out of Scope for OROCHIMARU-02
- Registration/email confirmation delivery (`ActionMailer` replacement is deferred; login/refresh for existing & test-seeded users is in scope).
- Transaction mutation execution (`apply`/`revert` on `message_actions` modifies financial records and belongs with `OROCHIMARU-03`/`04`).
- Web Push VAPID delivery (`OROCHIMARU-07` jobs).
