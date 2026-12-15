# OROCHIMARU-04 — Implementation Slices

## Status

Complete — all 5 slices verified (`make test` + Vite production build).

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Persistent audit operations, versions, and domain/API foundation (`KAKASHI-08`) | Done |
| Slice 2 | `EntityTransaction`, `Exchange` (`monetary`/`non_monetary`), and `EXCHANGE RETURN` projections (`KAKASHI-02`, `KAKASHI-19`) | Done |
| Slice 3 | Shared friend notifications, actionable messages, and counterpart sync | Done |
| Slice 4 | `PiggyBank` linked projections, IOF exemption tracking, and reconciliation (`KAKASHI-05`, `KAKASHI-22`) | Done |
| Slice 5 | Guarded rollback engine (`KAKASHI-08`) and React UI (Exchanges, Piggy Banks, Audit Explorer) | Done |

---

## Slice 1 — Persistent audit operations, versions, and domain/API foundation (`KAKASHI-08`)

### Goal
Establish `AuditSource`, `AuditResult`, `AuditEventKind`, `MutationSource`, and payload size bounds in
`crates/domain`, implement PostgreSQL repositories in `crates/db` for `audit_operations` and
`audit_versions`, and expose read/query endpoints under `/api/v1/audit_operations` and
`/api/v1/audit_versions` with `ts-rs` DTOs and live PostgreSQL integration tests.

### Acceptance
- Domain unit tests validate enum strings and byte-size invariants matching `db/structure.sql` CHECK constraints (`16_384` metadata, `262_144` object/changes).
- Live PostgreSQL HTTP tests verify transactional operation + version recording, context/owner isolation, and item-filtered audit history queries.

---

## Slice 2 — `EntityTransaction`, `Exchange`, and `EXCHANGE RETURN` projections (`KAKASHI-02`, `KAKASHI-19`)

### Goal
Port `EntityTransaction` and `Exchange` lifecycle (`non_monetary` / `monetary`, `standalone` / `card_bound`),
`"EXCHANGE RETURN"` projection sync, status completion rules, paid-projection locks, and audit trails.

---

## Slice 3 — Shared friend notifications, actionable messages, and counterpart sync

### Goal
Port actionable friend notifications (`apply`, `acknowledge`, `reject`, `revert` via `message_actions`),
auto-accept policies, paid-state sync, and audited counterpart replication.

---

## Slice 4 — `PiggyBank` linked projections, IOF exemption tracking, and reconciliation (`KAKASHI-05`, `KAKASHI-22`)

### Goal
Port `PiggyBank` CRUD linked to `"PIGGY BANK"` / `"PIGGY BANK RETURN"` cash transactions, IOF 30-day
exemption status, and stale-safe `PiggyBankReconciliation` preview & apply.

---

## Slice 5 — Guarded rollback engine (`KAKASHI-08`) and React UI

### Goal
Port guarded rollback preview & idempotent execute (`preview_digest`, `rollback_of_operation_id`),
plus React pages/panels for Exchanges, Piggy Banks & Reconciliation, and Audit / Rollback Explorer
with Vitest coverage.
