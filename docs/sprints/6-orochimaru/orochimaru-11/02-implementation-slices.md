# OROCHIMARU-11 — Implementation Slices

## Status

In progress — **Slice 1** complete; **Slice 2** next.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Balance Overview Repository, `GET /api/v1/balances/overview`, `ts-rs` Bindings & Integration Test | Done |
| Slice 2 | Tabbed `Overview` (`Low`/`Current`/`High` + Trend & Extremes SVG Charts) & `Monthly Analysis` Breakdown Charts | Pending |
| Slice 3 | `BudgetPerformance` Progress Bars, Category/Entity Filter Charts & Full Verification | Pending |

---

## Slice 1 — Balance Overview Repository & API Endpoint

### Goal
Implement `compute_balance_overview` in `crates/db` mirroring `CurrentBalanceJson` + `CashBalanceJson`, expose `GET /api/v1/balances/overview` in `crates/web` with `ts-rs` TypeScript bindings, and verify against live PostgreSQL.

---

## Slice 2 — Tabbed Balance Overview & Interactive Breakdown Charts

### Goal
Rebuild `MonthlyAnalysisPage.tsx` with `Overview` / `Monthly Analysis` tabs, deterministic timeline filtering (`from_now`/`around_now`/`until_now` × `3m`/`6m`/`1y`/`all`), Trend + Extremes SVG charts, `<` / month / `>` header, and interactive Category/Entity breakdown charts.

---

## Slice 3 — Budget Performance Visualizations & Full Verification

### Goal
Add `BudgetPerformance` utilization bars (`Definition`/`Actual`/`Remaining`/`Utilization %`/status pill) to `BudgetsPage.tsx`, run full Vitest, TypeScript, Vite build, and Rust workspace verification, and update `SPRINT_6.md`.
