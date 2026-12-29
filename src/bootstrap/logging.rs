use tracing::{debug, info, warn};

/// Initialize structured logging to stderr and load environment variables.
///
/// Non-WS logs always go to stderr for both transport modes. WebSocket
/// reconnect errors are logged at `error!` level in HTTP transport mode
/// and suppressed to `debug!` level in stdio mode, where MCP clients (e.g.,
/// Cursor, Claude Desktop) may interpret any stderr output as a fatal server
/// error and kill the process.
///
/// # Panics
/// Panics if the tracing subscriber cannot be initialized.
pub fn init() {
    // 1) Load .env FIRST — RUST_LOG and TRANSPORT (and any other config) must
    // be visible to the filter decision and to components constructed
    // afterwards. The subscriber does not exist yet, so report via eprintln.
    if let Err(e) = dotenvy::dotenv()
        && !e.not_found()
    {
        eprintln!("Failed to load .env file: {e}");
    }

    // 2) Subscriber — an explicitly-set RUST_LOG wins VERBATIM (operator
    // intent is never rewritten); the fallback is transport-aware (see
    // [`default_filter`]).
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new(default_filter(std::env::var("TRANSPORT").ok().as_deref()))
            }),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    info!(
        "TokenSpot API-compatible Crypto Exchange MCP Server v{} starting...",
        env!("CARGO_PKG_VERSION")
    );
}

/// The default tracing filter used when `RUST_LOG` is unset (or unparseable) —
/// transport-aware:
///
/// - **stdio** (the default transport):
///   `info,rmcp=error,single_tenant_crypto_exchange_mcp_server=error,single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info`
///   — a CLASS closure, not an instance list. Some MCP clients (Cursor,
///   Cline, Claude Desktop) treat any stderr line as fatal or display it in
///   their UI, and three separate incidents proved the emitters can appear
///   anywhere in the crate:
///   1. `rmcp=error` — the SDK logs every JSON-RPC error response at `warn`,
///      including DELIBERATE, healthy errors such as a `-32602` validation
///      rejection — stdio-hostile clients have blanked their tool lists on it.
///   2. `single_tenant_crypto_exchange_mcp_server=error` (crate floor) — subsumes the
///      retry-warn instance (`client` module: routine probes blanked the
///      lists) AND the WS escalation instance (a stdio client displayed
///      the escalation lines in place of the server DESCRIPTION during a
///      sustained outage) — and every future emitter: any `warn`/`error` anywhere in
///      this crate is silenced on stdio by default. Nothing is lost: tool
///      errors return in-band with the same annotations, and
///      `tokenspot_ws_status` carries the reconnect streak; stderr was
///      always a duplicate.
///   3. `single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info` re-allows the one
///      intentional stderr line on stdio: the startup banner.
/// - **http**: plain `info` — stderr carries no protocol risk on a network
///   transport, and full observability is worth more there.
///
/// An explicitly-set `RUST_LOG` always wins verbatim (this function is only
/// the fallback); the README's Logging section documents the recipes (e.g.
/// `warn,rmcp=error` for a custom quiet filter, or plain `info` to bring all
/// chatter back).
/// EnvFilter crate scope, DERIVED from the package name (dashes → underscores) so a
/// crate rename can never silently orphan the stdio class-closure filter: a stale
/// literal here would let every warn/error in this crate back onto stdio — the
/// client-fatal class this filter exists to close. The unit tests below pin the
/// literal on purpose: they pass today (byte-identical output) and fail loudly
/// after a rename, forcing the doc + test update in the same change.
fn crate_scope() -> String {
    env!("CARGO_PKG_NAME").replace('-', "_")
}

fn default_filter(transport: Option<&str>) -> String {
    if transport.is_some_and(|t| t.eq_ignore_ascii_case("http")) {
        "info".to_string()
    } else {
        let scope = crate_scope();
        format!("info,rmcp=error,{scope}=error,{scope}::bootstrap::logging=info")
    }
}

fn http_transport() -> bool {
    std::env::var("TRANSPORT").is_ok_and(|t| t.eq_ignore_ascii_case("http"))
}

/// A renamed-env deprecation notice, transport-aware: visible where stderr carries no
/// protocol risk (the HTTP transport) and `debug` on stdio, whose default filter
/// keeps stderr banner-only (pinned by the process e2e). Legacy names are removed in
/// 2.0.0 — the notice says so.
pub(crate) fn deprecation_notice(legacy: &str, primary: &str) {
    if http_transport() {
        warn!("{legacy} is deprecated; use {primary} (legacy names are removed in 2.0.0)");
    } else {
        debug!("{legacy} is deprecated; use {primary}");
    }
}

#[cfg(test)]
mod tests {
    use super::default_filter;

    // The expected strings below are literals pinned ON PURPOSE (see `crate_scope`):
    // they must fail loudly after a crate rename so every doc quoting the filter is
    // updated in the same change.

    #[test]
    fn stdio_default_scopes_rmcp_warns_off_stderr() {
        // Class closure: the rmcp scope + a crate-wide error floor (any warn/
        // error anywhere in this crate is silenced on stdio) + the banner
        // module re-allowed — pinned by the WS escalation case (a stdio
        // client's server description was replaced by the escalation lines).
        let expected = "info,rmcp=error,single_tenant_crypto_exchange_mcp_server=error,single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info";
        assert_eq!(default_filter(None), expected);
        assert_eq!(default_filter(Some("stdio")), expected);
    }

    #[test]
    fn http_default_keeps_plain_info() {
        assert_eq!(default_filter(Some("http")), "info");
        assert_eq!(
            default_filter(Some("HTTP")),
            "info",
            "transport match is case-insensitive"
        );
    }

    #[test]
    fn unknown_transport_falls_to_the_quiet_scoped_default() {
        // TRANSPORT is validated later by transport::run (which exits on
        // unknown values); until then the QUIET default is the safe choice.
        assert_eq!(
            default_filter(Some("carrier-pigeon")),
            "info,rmcp=error,single_tenant_crypto_exchange_mcp_server=error,single_tenant_crypto_exchange_mcp_server::bootstrap::logging=info"
        );
    }
}
