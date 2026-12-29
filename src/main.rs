use single_tenant_crypto_exchange_mcp_server::bootstrap;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    bootstrap::logging::init();
    let shutdown = bootstrap::signals::spawn_shutdown_handler();
    bootstrap::transport::run(shutdown).await
}
