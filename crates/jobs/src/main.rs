use finance_db::{AppConfig, PoolSettings, connect_pool, verify_schema_contract};
use finance_jobs::{
    WorkerOptions, run_daily_backup, run_due_payments_notifications, run_worker_pass,
    sao_paulo_today,
};
use std::time::Duration;
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env()?;
    let filter = EnvFilter::try_new(&config.rust_log).unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|arg| arg == "--daily-backup") {
        let report = run_daily_backup(&config).await?;
        tracing::info!(?report, "finance-jobs completed daily backup");
        return Ok(());
    }

    let pool = connect_pool(&config, PoolSettings::default()).await?;
    verify_schema_contract(&pool).await?;

    if args.iter().any(|arg| arg == "--due-payments") {
        let stats = run_due_payments_notifications(&pool, &config, sao_paulo_today()).await?;
        tracing::info!(?stats, "finance-jobs completed due payments notifications");
        return Ok(());
    }

    let options = WorkerOptions::default();
    let run_once = args.iter().any(|arg| arg == "--once");

    if run_once {
        let stats = run_worker_pass(&pool, &config, options).await?;
        tracing::info!(?stats, "finance-jobs completed single worker pass");
        return Ok(());
    }

    tracing::info!(
        interval_secs = options.poll_interval_secs,
        "finance-jobs worker listening"
    );
    let mut ticker = tokio::time::interval(Duration::from_secs(options.poll_interval_secs));
    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            () = &mut shutdown => {
                tracing::info!("finance-jobs shutting down cleanly");
                break;
            }
            _ = ticker.tick() => {
                match run_worker_pass(&pool, &config, options).await {
                    Ok(stats) => {
                        if stats.ocr_processed > 0 || stats.ocr_failed > 0 || stats.blobs_purged > 0 || stats.auto_applied > 0 {
                            tracing::info!(?stats, "finance-jobs processed batch");
                        }
                    }
                    Err(err) => {
                        tracing::error!(error = %err, "finance-jobs worker pass failed");
                    }
                }
            }
        }
    }

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
