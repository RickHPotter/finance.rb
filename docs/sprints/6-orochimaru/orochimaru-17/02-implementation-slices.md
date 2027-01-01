# OROCHIMARU-17 — Implementation Slices

## Status

Completed — repo config, readiness/CORS hardening, tests, and cutover runbook ready; live remote deploy to `rust.30fev.com` is executed by user.

| Slice | Name | Status |
| --- | --- | --- |
| Slice 1 | Containerization, Persistent `STORAGE_ROOT` Volume & Env Contract (`finance-web` + `finance-jobs`) | Done |
| Slice 2 | Reverse Proxy, TLS, Health/Readiness Probes & Observability | Done |
| Slice 3 | Homolog Dry-Run, Rails-to-Rust Storage/DB Cutover & Rollback Runbook | Done |
| Slice 4 | Optional Object Storage (S3/R2) Migration Path & Multi-Replica Readiness | Documented (Deferred — single-VPS local volume retained) |
