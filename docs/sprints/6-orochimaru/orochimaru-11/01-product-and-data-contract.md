# OROCHIMARU-11 — Interactive Balance Dashboard, Trend/Extremes Charts & Monthly Breakdown Visualizations: Contract

## Status

In progress — initialized on branch `feature/orochimaru-11` (branched from `feature/orochimaru-10`).

## Goal

Port the interactive Balances Overview (`CurrentBalanceJson` + `CashBalanceJson` + `Views::Balances::Mobile`), tabbed Monthly Analysis (`Views::Balances::AnalysisTabs` + `MonthlyAnalysis` + category/entity breakdown charts), and `BudgetPerformance` utilization visualizations into Rust + React with exact numeric parity.

---

## API & UI Contract

### 1. Rust Balance Overview Endpoint (`GET /api/v1/balances/overview`)
- Computes from active `context_id` PostgreSQL records:
  - `current_cents`: latest paid cash installment running balance (`balance`, or `0`).
  - `previous_cents`: prior paid cash installment running balance (`balance`, or `current_cents`).
  - `current_month_year`: `year * 100 + month` of latest paid cash installment (or `null`).
  - `points`: chronological timeline across `cash_installments` + `budgets` (ordered by `order_id`, filling gap months with `last_balance`, emitting `{ x, balance_cents, label, raw_month_year }`) matching `Logic::Finder::CashBalanceJson`.
- Export `BalanceOverviewResponse` & `BalanceTimelinePointDto` via `ts-rs`.

### 2. Tabbed Balance Workspace & Interactive Charts
- `MonthlyAnalysisPage` renders Rails' two tabs (`Overview` / `Monthly Analysis`) synced with `?tab=` and `?month=YYYY-MM`.
- `Overview` tab provides `Low`, `Current`, `High` metric cards, preset toggles (`from_now`, `around_now`, `until_now`), range toggles (`3m`, `6m`, `1y`, `all`), a Trend SVG chart highlighting `current_month_year`, and a Monthly Extremes (`High` vs `Low`) SVG range chart.
- `Monthly Analysis` tab provides `<` / month input / `>` navigation, summary cards, and interactive Category & Entity breakdown comparison bars (`Select all` / `Unselect all` toggles + share percentages).

### 3. Budget Performance Bars
- `BudgetsPage` upgrades budget rows with visual `Definition`, `Actual`, `Remaining`, `Utilization %` progress bars, and status pills (`Available`, `Exact`, `Exceeded`).
