# OROCHIMARU-02 — Implementation Slices

## Status

Complete — all 5 slices delivered and verified (`make test`, `make build-web`).

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | `bcrypt` password verification, identity DB queries, and JWT auth endpoints | Done |
| Slice 2 | Context CRUD, active-context switching, and `ActiveContext` isolation extractor | Done |
| Slice 3 | User profiles, preferences, and React Auth / Context / Settings UI | Done |
| Slice 4 | Friendships (`KAKASHI-12`): canonical pairs, state transitions, and policies | Done |
| Slice 5 | Conversations & notifications (`KAKASHI-13`): threads, participants, and read state | Done |

---

## Slice 1 — `bcrypt` password verification, identity DB queries, and JWT auth endpoints

### Goal
Enable real user authentication compatible with existing Rails Devise `bcrypt` hashes,
query `users`, `user_profiles`, `user_preferences`, and `contexts` via `sqlx`, and expose
`/api/v1/auth/login`, `/api/v1/auth/refresh`, and `/api/v1/auth/me` with `ts-rs` contracts.

### Acceptance
- Unit tests verify Devise `$2a$` / `$2b$` bcrypt compatibility, case-insensitive email normalization, and structured errors for invalid credentials / unconfirmed accounts.
- Integration tests against `finance_test` verify login, refresh, `/api/v1/auth/me`, and rejection of invalid/expired tokens.

---

## Slice 2 — Context CRUD, active-context switching, and `ActiveContext` isolation extractor

### Goal
Port `Context` listing, derived-context creation, active context switching (`user_preferences.active_context_id`),
archiving, removal guards, and an `ActiveContext` Axum extractor enforcing tenant ownership.

---

## Slice 3 — User profiles, preferences, and React Auth / Context / Settings UI

### Goal
Add `GET`/`PATCH /api/v1/profile` and `/api/v1/preferences` endpoints and wire the React SPA
(login screen, JWT refresh flow, context switcher, and profile/preferences form with shadcn/ui).

---

## Slice 4 — Friendships (`KAKASHI-12`)

### Goal
Port `Friendship` CRUD/transitions (`pending`, `accepted`, `rejected`, `blocked`, `removed`),
canonical pair uniqueness, and `auto_accept_actionable_messages` JSONB policy management,
plus React UI and unit/integration tests.

---

## Slice 5 — Conversations & notifications (`KAKASHI-13`)

### Goal
Port `Conversation`, `ConversationParticipant`, and `Message` read/list/send/archive/mute/unread-count
endpoints, friendship-revocation access checks, and React inbox UI with unit/integration tests.
