use finance_db::{AppConfig, PoolSettings, connect_pool, run_migrations, verify_schema_contract};
use finance_web::{AppState, build_router_with_spa, has_embedded_spa};
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env()?;

    let filter = EnvFilter::try_new(&config.rust_log)
        .unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let pool = connect_pool(&config, PoolSettings::default()).await?;

    if std::env::args().skip(1).any(|a| a == "--migrate" || a == "migrate") {
        run_migrations(&pool).await?;
        verify_schema_contract(&pool).await?;
        tracing::info!("database migrations applied");
        return Ok(());
    }

    verify_schema_contract(&pool).await?;

    let spa_dist_dir = resolve_spa_dist_dir();
    if let Some(ref dir) = spa_dist_dir {
        tracing::info!(path = %dir.display(), "serving React SPA from filesystem directory");
    } else if has_embedded_spa() {
        tracing::info!("serving embedded single-binary React SPA assets");
    }

    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    let state = AppState::new(config, pool);
    let app = build_router_with_spa(state, spa_dist_dir);

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "finance-web listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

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

fn resolve_spa_dist_dir() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("SPA_DIST_DIR") {
        let p = PathBuf::from(raw);
        if p.is_dir() {
            return Some(p);
        }
    }
    let default = PathBuf::from("web/dist");
    default.is_dir().then_some(default)
}
