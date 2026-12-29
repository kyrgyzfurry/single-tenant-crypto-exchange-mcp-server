use tokio_util::sync::CancellationToken;
use tracing::{error, info};

/// Spawn a background task that listens for Ctrl+C and triggers graceful shutdown.
/// Returns a child `CancellationToken` that callers can `.cancel()` to propagate shutdown.
pub fn spawn_shutdown_handler() -> CancellationToken {
    let shutdown = CancellationToken::new();
    let ct_shutdown = shutdown.clone();

    tokio::spawn(async move {
        match tokio::signal::ctrl_c().await {
            Ok(()) => {
                info!("Received Ctrl+C, shutting down gracefully...");
                ct_shutdown.cancel();
            }
            Err(e) => {
                error!("Signal handler error: {e}");
            }
        }
    });

    shutdown
}
