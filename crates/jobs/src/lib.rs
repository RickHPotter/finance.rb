pub mod backup;
pub mod due_payments;
pub mod worker;

pub use backup::{BackupReport, run_daily_backup};
pub use due_payments::{
    DuePaymentsDispatchStats, run_due_payments_notifications, sao_paulo_today,
};
pub use worker::{
    UserDuePaymentSummary, WorkerOptions, WorkerStats, run_actionable_message_auto_apply_pass,
    run_due_payments_scan, run_ocr_extraction_pass, run_purge_unattached_blobs_pass,
    run_recalculate_balances_for_user, run_worker_pass,
};

/// PostgreSQL-backed background job worker crate (OROCHIMARU-07).
#[must_use]
pub const fn crate_name() -> &'static str {
    "finance-jobs"
}
