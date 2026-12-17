# OROCHIMARU-16 — HealthCheck, Audit & Specs Parity: Contract

## Status

Planned — scoped from `parity index d.txt` (`D3` follow-up) on branch `feature/orochimaru-13`.

## Goal

Complete Rails parity for `Hub - HealthCheck` (`D3`, `/status` — diagnostics, integrity findings, and repair triggers), `Hub - Audit` (`D4`, `/audits` — operation timeline, diffs, and rollback preview/apply), and full RSpec <-> Rust/Vitest test suite parity across all domains.

## Tracked Integrity & Rollup Audits

- **Category / Entity Rollup Total vs Filtered Index Sum Discrepancy**:
  - Observed on `/categories/161` (`-R$6,819.93` stored rollup vs `-R$6,924.55` on `/card-transactions?category_id=161` with all months selected), reproducing existing Rails production behavior.
  - Audit how `categories.card_transactions_total` / `cash_transactions_total` (and `entities.*`) aggregate direct transactions, `line_items` splits, and exchange/installment totals vs the installment-level sum on `#index`, and add a HealthCheck integrity finding + repair action if stale or inconsistent rollups are detected.
