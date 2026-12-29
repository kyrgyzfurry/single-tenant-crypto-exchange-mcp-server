use tokio_util::sync::CancellationToken;
use tracing::{error, info};

use crate::exchange::env_names;
use crate::mcp_tools::TokenSpotServer;
use crate::ws::state::SharedWsState;

// Only used by the HTTP transport path.
#[cfg(feature = "transport-http")]
use crate::client::TokenSpotClient;

/// Dispatch to the correct transport based on the `TRANSPORT` environment variable.
pub async fn run(shutdown: CancellationToken) -> Result<(), Box<dyn std::error::Error>> {
    let exchange = crate::exchange::resolve_dialect(std::env::var("EXCHANGE").ok().as_deref())?;
    tracing::debug!(exchange, "Exchange dialect resolved");
    let transport = std::env::var("TRANSPORT").unwrap_or_else(|_| "stdio".to_string());
    match transport.as_str() {
        "stdio" => run_stdio(shutdown).await?,
        "http" => run_http(shutdown).await?,
        other => {
            return Err(format!("Unknown transport: '{other}'. Use 'stdio' or 'http'.").into());
        }
    }
    info!("Server stopped.");
    Ok(())
}

#[cfg(feature = "transport-stdio")]
async fn run_stdio(shutdown: CancellationToken) -> Result<(), Box<dyn std::error::Error>> {
    use rmcp::{ServiceExt, transport::stdio};

    let server = TokenSpotServer::new();
    spawn_ws_task(&server, shutdown.clone(), true).await;
    let transport = stdio();

    let service = server.serve_with_ct(transport, shutdown).await.inspect_err(|e| {
        error!("Server error: {:?}", e);
    })?;

    info!("Server running (stdio). Press Ctrl+C to stop.");
    service.waiting().await?;
    Ok(())
}

#[cfg(not(feature = "transport-stdio"))]
async fn run_stdio(_shutdown: CancellationToken) -> Result<(), Box<dyn std::error::Error>> {
    Err("stdio transport not compiled. Enable 'transport-stdio' feature.".into())
}

#[cfg(feature = "transport-http")]
async fn run_http(shutdown: CancellationToken) -> Result<(), Box<dyn std::error::Error>> {
    use hyper_util::{
        rt::{TokioExecutor, TokioIo},
        server::conn::auto::Builder,
        service::TowerToHyperService,
    };
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };

    // One client, one pool, one WS state for every connection:
    // `TokenSpotClient` clones are cheap — Arc internals, the
    // reqwest connection pool and secrets are shared, never duplicated — so
    // the factory closure only assembles the per-connection server.
    // Previously each connection built a fresh client (fresh pool), and a
    // throwaway `TokenSpotServer::new()` existed only to harvest its WS state.
    let client = TokenSpotClient::new();
    let ws_state = crate::ws::state::WsState::shared();
    spawn_ws_task_with_state(ws_state.clone(), shutdown.clone(), false).await;

    // Bind address resolves FIRST: the Host allowlist derives from it.
    let addr: std::net::SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:3000".to_string())
        .parse()?;

    // Auth guards: bearer token + non-loopback bind refusal.
    let http_token = crate::bootstrap::http_guard::resolve_http_token(env_names::HTTP_TOKEN.get().ok().as_deref())?;

    // Hard refusal: non-loopback bind without auth is exactly the exposure
    // (a network-reachable server holding live exchange credentials).
    if !addr.ip().is_loopback() && http_token.is_none() {
        return Err(format!(
            "BIND_ADDR={addr} is not a loopback address and {} is not set. \
             A non-loopback HTTP server holding live exchange credentials requires \
             authentication. Set {} (≥32 bytes: openssl rand -hex 32) \
             or bind loopback (the default).",
            env_names::HTTP_TOKEN,
            env_names::HTTP_TOKEN
        )
        .into());
    }

    // DNS-rebinding defense (spec MUST): rmcp ships the Origin
    // validator but defaults it OFF (backward compatibility) — we always
    // configure it. Origin allowlist: secure loopback default, operator
    // override via EXCHANGE_ALLOWED_ORIGINS (no disable — see the resolver).
    // Host allowlist: rmcp's own default is the loopback triple; a specific
    // non-loopback bind appends its own host (the Inspector precedent).
    let allowed_origins = resolve_allowed_origins(env_names::ALLOWED_ORIGINS.get().ok().as_deref())?;
    let allowed_hosts = resolve_allowed_hosts(addr.ip());
    tracing::info!(
        allowed_origins = ?allowed_origins,
        allowed_hosts = ?allowed_hosts,
        "HTTP transport guards: Origin + Host validation enabled"
    );

    let service = StreamableHttpService::new(
        move || Ok(TokenSpotServer::from_components(client.clone(), ws_state.clone())),
        LocalSessionManager::default().into(),
        // Explicit transport config:
        // clients negotiating the 2026-07-28 protocol version are served
        // STATELESSLY via rmcp's version negotiation (no session affinity,
        // each request independent); legacy-version clients keep full
        // sessions. `stateless_protocol_metadata_required` stays false —
        // the permissive default — so naive 2026-07-28 clients that omit
        // per-request protocol signals still work on this single-user
        // server. Revisit only for multi-tenant deployments.
        StreamableHttpServerConfig::default()
            .with_allowed_origins(allowed_origins)
            .with_allowed_hosts(allowed_hosts),
    );

    // Always wrap in the bearer guard (pass-through when no token is set —
    // a single concrete type avoids match-arm mismatches; auth outermost:
    // 401 fires before rmcp's inner Origin/Host checks).
    let service = TowerToHyperService::new(crate::bootstrap::http_guard::BearerAuthGuard::new(
        service,
        http_token.as_deref(),
    ));

    let listener = tokio::net::TcpListener::bind(addr).await?;

    let max_connections = resolve_max_connections(env_names::HTTP_MAX_CONNECTIONS.get().ok().as_deref());
    info!(
        max_connections,
        "Server running (HTTP) on http://{addr}. Press Ctrl+C to stop."
    );

    // Connection handling is delegated to `serve_http`
    // so the accept/permit loop is testable against an ephemeral listener
    // without env-dependent binding.
    serve_http(listener, max_connections, shutdown, move |stream| {
        let service = service.clone();
        async move {
            let _result = Builder::new(TokioExecutor::default())
                .serve_connection(TokioIo::new(stream), service)
                .await;
        }
    })
    .await;

    Ok(())
}

/// HTTP accept loop shared by production and tests: survives transient accept errors,
/// caps concurrent connections, stops on cancellation. The per-connection
/// handler is injected so tests can drive a real service stack against an
/// ephemeral listener.
///
/// Connection-cap policy: new connections beyond the cap are dropped with a
/// warning — established connections are unaffected. Fail-fast (rather than a
/// blocking wait) keeps the queue bounded: streamable-HTTP connections are
/// long-lived, so a full set of idle streams would otherwise queue new
/// clients indefinitely.
#[cfg(feature = "transport-http")]
async fn serve_http<F, Fut>(
    listener: tokio::net::TcpListener,
    max_connections: usize,
    shutdown: CancellationToken,
    handle: F,
) where
    F: Fn(tokio::net::TcpStream) -> Fut + Clone + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send,
{
    let connection_slots = std::sync::Arc::new(tokio::sync::Semaphore::new(max_connections));
    loop {
        let stream = tokio::select! {
            () = shutdown.cancelled() => break,
            accept = listener.accept() => match accept {
                Ok((stream, _)) => stream,
                // Transient accept errors (EMFILE, ECONNABORTED, …) must not
                // kill the server — log and keep serving.
                Err(e) => {
                    tracing::warn!(error = %e, "TCP accept failed; continuing");
                    continue;
                }
            },
        };
        let permit = match std::sync::Arc::clone(&connection_slots).try_acquire_owned() {
            Ok(permit) => permit,
            Err(_) => {
                tracing::warn!(
                    max_connections,
                    "HTTP connection cap reached — dropping new connection (raise {} if this recurs)",
                    env_names::HTTP_MAX_CONNECTIONS
                );
                continue;
            }
        };
        let handle = handle.clone();
        tokio::spawn(async move {
            handle(stream).await;
            drop(permit); // releases the connection slot
        });
    }
}

/// Resolve the HTTP connection cap from `EXCHANGE_HTTP_MAX_CONNECTIONS`
///.
///
/// Default 64; valid range `1..=1024`. Invalid or out-of-range values fall
/// back to the default **with a warning** — mirrors `resolve_recv_window`
/// in the client. Pure function for testability; read once at startup
/// (never per-connection).
#[cfg(feature = "transport-http")]
fn resolve_max_connections(raw: Option<&str>) -> usize {
    const DEFAULT_MAX: usize = 64;
    match raw.map(|v| v.trim().parse::<usize>()) {
        Some(Ok(n)) if (1..=1024).contains(&n) => n,
        Some(Ok(n)) => {
            tracing::warn!(
                value = n,
                "{} outside 1..=1024 — using default {DEFAULT_MAX}",
                env_names::HTTP_MAX_CONNECTIONS
            );
            DEFAULT_MAX
        }
        Some(Err(_)) => {
            tracing::warn!(
                "{} is not a valid integer — using default {DEFAULT_MAX}",
                env_names::HTTP_MAX_CONNECTIONS
            );
            DEFAULT_MAX
        }
        None => DEFAULT_MAX,
    }
}

/// Default Origin allowlist when `EXCHANGE_ALLOWED_ORIGINS` is unset: the
/// RFC 6454 loopback triple with any-port wildcards — every local web tool
/// (Inspector-style UIs on any port) passes, while the DNS-rebinding attack
/// (`Origin: http://evil.example` after a TTL rebind) 403s. Mirrors the
/// secure default rmcp's main branch is adopting for loopback protection.
#[cfg(feature = "transport-http")]
const DEFAULT_ALLOWED_ORIGINS: [&str; 3] = ["http://localhost:*", "http://127.0.0.1:*", "http://[::1]:*"];

/// Resolve the Origin allowlist from `EXCHANGE_ALLOWED_ORIGINS` (the spec's
/// the spec's "servers MUST validate the Origin header" — rmcp 3.7.0 ships
/// the mechanism but defaults it OFF for backward compatibility, so we own
/// the policy).
///
/// * **Unset** → the secure loopback default (see [`DEFAULT_ALLOWED_ORIGINS`]).
/// * **Set** → comma-separated RFC 6454 origins; every entry must carry a
///   scheme (`https://app.example.com`, `http://localhost:*`); surrounding
///   whitespace and empty segments are trimmed/ignored.
/// * **Empty/whitespace-only** → `Err` — there is deliberately **no
///   disable**: the only scenario a full disable serves is "accept browsers
///   from any origin", which *is* the DNS-rebinding attack. A reverse proxy
///   that strips `Origin` needs no disable — requests without an `Origin`
///   header always pass. Fail-loud also catches `VAR=` typos in `.env` files.
///
/// Entries use the `:*` any-port wildcard (rmcp parses `http://[::1]:*`);
/// portless entries are avoided on purpose — rmcp deprecates their
/// any-port meaning. Pure function for testability; read once at startup.
#[cfg(feature = "transport-http")]
fn resolve_allowed_origins(raw: Option<&str>) -> Result<Vec<String>, String> {
    match raw.map(str::trim) {
        None => Ok(DEFAULT_ALLOWED_ORIGINS.iter().map(|s| (*s).to_string()).collect()),
        Some("") => Err(format!(
            "{} is empty. There is no disable: set an explicit \
             allowlist (e.g. 'http://localhost:*,https://app.example.com') or unset the \
             variable for the secure loopback default.",
            env_names::ALLOWED_ORIGINS
        )),
        Some(list) => {
            let origins: Vec<String> = list
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if let Some(bad) = origins.iter().find(|o| !o.contains("://")) {
                return Err(format!(
                    "{} entry '{bad}' has no scheme — entries are \
                     RFC 6454 origins like 'https://app.example.com' or 'http://localhost:*'",
                    env_names::ALLOWED_ORIGINS
                ));
            }
            Ok(origins)
        }
    }
}

/// Derive the Host allowlist (rmcp's Host-header DNS-rebinding defense — on
/// by default with the loopback triple since rmcp 3.7) from the bind
/// address, following the Inspector precedent that the allowlist follows
/// the bind host: a **specific** non-loopback bind appends its own host so
/// clients reaching the server at that address are not 403'd; an
/// **unspecified** bind (0.0.0.0/::) cannot name the host clients will use,
/// so the check is relaxed (rmcp: empty list = allow all) — the
/// compensating control there is the mandatory bearer token (the bearer guard
/// refuses wildcard binds without one).
#[cfg(feature = "transport-http")]
fn resolve_allowed_hosts(bind: std::net::IpAddr) -> Vec<String> {
    if bind.is_unspecified() {
        return Vec::new();
    }
    let mut hosts = vec!["localhost".to_string(), "127.0.0.1".to_string(), "::1".to_string()];
    let bind_host = bind.to_string();
    if !hosts.contains(&bind_host) {
        hosts.push(bind_host);
    }
    hosts
}

#[cfg(not(feature = "transport-http"))]
async fn run_http(_shutdown: CancellationToken) -> Result<(), Box<dyn std::error::Error>> {
    Err("HTTP transport not compiled. Enable 'transport-http' feature.".into())
}

// ── WebSocket background task ───────────────────────────────────────

/// Spawn the WebSocket background task with default subscriptions from environment.
async fn spawn_ws_task(server: &TokenSpotServer, shutdown: CancellationToken, stdio_mode: bool) {
    spawn_ws_task_with_state(server.ws_state().clone(), shutdown, stdio_mode).await;
}

/// Spawn the WebSocket background task with a shared WS state directly.
/// Used when the server factory creates per-connection instances (HTTP transport).
///
/// # Arguments
/// * `stdio_mode` - When `true`, WS reconnect errors are logged at `debug` level
///   to avoid MCP client stderr interference (some MCP clients treat any stderr
///   output as a fatal error). When `false` (HTTP transport), they use `error`
///   level for full observability.
async fn spawn_ws_task_with_state(ws_state: SharedWsState, shutdown: CancellationToken, stdio_mode: bool) {
    // WS market-data streams are PUBLIC (official docs: wss://ws.tokenspot.com
    // with ?stream= — no auth anywhere in the WS chapter), so this task always
    // spawns (the old credential gate was an
    // assumption from the pre-documentation reverse-engineering era).

    // Initialize default subscriptions from env var (comma-separated)
    let default_streams: Vec<String> = env_names::WS_STREAMS
        .get()
        .unwrap_or_else(|_| "ext_markets".to_string())
        .split(',')
        .filter_map(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            if !crate::ws::client::validate_stream_name(trimmed) {
                tracing::warn!(
                    stream = trimmed,
                    "Skipping invalid stream name in {}",
                    env_names::WS_STREAMS
                );
                return None;
            }
            // Kline streams: only 6 intervals are documented for WS; others
            // would connect but never deliver data (the server never errors
            // on bad params).
            if let Some((_, interval)) = crate::ws::client::parse_kline_key(trimmed)
                && !crate::ws::client::WS_KLINE_INTERVALS.contains(&interval)
            {
                tracing::warn!(
                    stream = trimmed,
                    valid = ?crate::ws::client::WS_KLINE_INTERVALS,
                    "Skipping kline stream with undocumented WS interval"
                );
                return None;
            }
            Some(trimmed.to_string())
        })
        .collect();

    ws_state.add_subscriptions(&default_streams).await;

    info!(
        "Spawning WebSocket background task (default streams: {:?})",
        default_streams
    );
    // Spawn the WS background task and monitor it for unexpected panics.
    let subs_rx = ws_state.subs_changed_receiver();
    let ws_handle = tokio::spawn(async move {
        crate::ws::client::run_ws_client(ws_state, subs_rx, shutdown, stdio_mode).await;
    });
    tokio::spawn(async move {
        if let Err(e) = ws_handle.await {
            if e.is_panic() {
                tracing::error!("WebSocket background task panicked — restart the server: {e}");
            } else {
                tracing::info!("WebSocket background task stopped (cancelled)");
            }
        }
    });
}

#[cfg(all(test, feature = "transport-http"))]
mod tests {
    use super::resolve_max_connections;

    // ── EXCHANGE_HTTP_MAX_CONNECTIONS resolution ─────────

    #[test]
    fn max_connections_missing_falls_back_to_default() {
        assert_eq!(resolve_max_connections(None), 64);
    }

    #[test]
    fn max_connections_valid_values_are_kept() {
        assert_eq!(resolve_max_connections(Some("1")), 1);
        assert_eq!(resolve_max_connections(Some("64")), 64);
        assert_eq!(resolve_max_connections(Some("1024")), 1024);
        assert_eq!(resolve_max_connections(Some(" 128 ")), 128); // surrounding whitespace trimmed
    }

    #[test]
    fn max_connections_out_of_range_falls_back_to_default() {
        assert_eq!(resolve_max_connections(Some("0")), 64);
        assert_eq!(resolve_max_connections(Some("1025")), 64);
        assert_eq!(resolve_max_connections(Some("999999999999")), 64);
    }

    #[test]
    fn max_connections_non_numeric_falls_back_to_default() {
        assert_eq!(resolve_max_connections(Some("sixty-four")), 64);
        assert_eq!(resolve_max_connections(Some("")), 64);
        assert_eq!(resolve_max_connections(Some("64.5")), 64);
    }

    // ── Origin allowlist resolution ───────────────────────────────

    use super::{resolve_allowed_hosts, resolve_allowed_origins};

    #[test]
    fn origins_unset_yields_the_secure_loopback_triple() {
        assert_eq!(
            resolve_allowed_origins(None).unwrap(),
            vec![
                "http://localhost:*".to_string(),
                "http://127.0.0.1:*".to_string(),
                "http://[::1]:*".to_string(),
            ]
        );
    }

    #[test]
    fn origins_explicit_list_is_split_trimmed_and_filtered() {
        assert_eq!(
            resolve_allowed_origins(Some(" https://app.example.com , http://localhost:* ,, ")).unwrap(),
            vec!["https://app.example.com".to_string(), "http://localhost:*".to_string(),]
        );
    }

    #[test]
    fn origins_entry_without_scheme_is_rejected() {
        let err = resolve_allowed_origins(Some("https://ok.example, localhost:*")).unwrap_err();
        assert!(err.contains("localhost:*"), "names the bad entry: {err}");
        assert!(err.contains("scheme"), "explains the rule: {err}");
    }

    #[test]
    fn origins_empty_is_rejected_there_is_no_disable() {
        // The only scenario full-disable serves is "accept browsers from any
        // origin" — the DNS-rebinding attack itself. Missing-Origin requests
        // always pass, so Origin-stripping proxies need no disable.
        for empty in ["", "   ", "\t"] {
            let err = resolve_allowed_origins(Some(empty)).unwrap_err();
            assert!(err.contains("no disable"), "must explain: {err}");
        }
    }

    // ── Host allowlist derivation (D1b) ────────────────────────────────

    #[test]
    fn hosts_loopback_bind_keeps_the_triple_without_duplicates() {
        for loopback in ["127.0.0.1".parse().unwrap(), "::1".parse().unwrap()] {
            let hosts = resolve_allowed_hosts(loopback);
            assert_eq!(hosts.len(), 3, "::1 and 127.0.0.1 are already in the triple");
            assert!(hosts.contains(&"localhost".to_string()));
        }
    }

    #[test]
    fn hosts_specific_lan_bind_appends_its_own_host() {
        let hosts = resolve_allowed_hosts("192.168.1.50".parse().unwrap());
        assert_eq!(
            hosts,
            vec![
                "localhost".to_string(),
                "127.0.0.1".to_string(),
                "::1".to_string(),
                "192.168.1.50".to_string(),
            ]
        );
    }

    #[test]
    fn hosts_unspecified_bind_relaxes_the_host_check_for_the_token_guard() {
        // 0.0.0.0/:: cannot name the host clients will use; the compensating
        // control is the mandatory bearer token (the guard refuses such binds
        // without one).
        for wildcard in ["0.0.0.0".parse().unwrap(), "::".parse().unwrap()] {
            assert!(resolve_allowed_hosts(wildcard).is_empty());
        }
    }

    // ── HTTP-transport integration tests (over the real service stack) ──

    /// Production-parity config for the integration tests: the Origin/Host guards
    /// exactly as `run_http` builds them (env-independent — callers pass the
    /// bind they actually use; production reads the same values from env).
    fn hardened_config(bind: std::net::IpAddr) -> rmcp::transport::streamable_http_server::StreamableHttpServerConfig {
        rmcp::transport::streamable_http_server::StreamableHttpServerConfig::default()
            .with_allowed_origins(resolve_allowed_origins(None).expect("default origins"))
            .with_allowed_hosts(resolve_allowed_hosts(bind))
    }

    /// Boots the real service stack (shared client + WS state + rmcp
    /// StreamableHttpService) on an ephemeral port via `serve_http`,
    /// posts a JSON-RPC `tools/list`, and verifies graceful cancellation.
    #[tokio::test]
    async fn serve_http_answers_jsonrpc_tools_list_and_stops_on_cancel() {
        use crate::client::TokenSpotClient;
        use crate::mcp_tools::TokenSpotServer;
        use crate::ws::state::WsState;
        use hyper_util::{
            rt::{TokioExecutor, TokioIo},
            server::conn::auto::Builder,
            service::TowerToHyperService,
        };
        use rmcp::transport::streamable_http_server::{StreamableHttpService, session::local::LocalSessionManager};

        let client = TokenSpotClient::new();
        let ws_state = WsState::shared();
        // Hardened config — production parity incl. the Origin/Host guards.
        let service = TowerToHyperService::new(StreamableHttpService::new(
            move || Ok(TokenSpotServer::from_components(client.clone(), ws_state.clone())),
            LocalSessionManager::default().into(),
            hardened_config("127.0.0.1".parse().unwrap()),
        ));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral bind must succeed");
        let addr = listener.local_addr().unwrap();
        let shutdown = tokio_util::sync::CancellationToken::new();
        let server = tokio::spawn(super::serve_http(listener, 8, shutdown.clone(), move |stream| {
            let service = service.clone();
            async move {
                let _ = Builder::new(TokioExecutor::default())
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            }
        }));

        // Give the accept loop a beat to start.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // Streamable-HTTP requires the initialize handshake before any other
        // request — rmcp answers a non-initialize first message with 422
        // "Unexpected message, expect initialize request"
        // (rmcp transport/streamable_http_server/tower.rs).
        let http = reqwest::Client::new();
        // This test probes the ECHO half of the negotiation contract: a
        // client naming a SUPPORTED LEGACY version gets it echoed back
        // (empirically verified against the release exe: 2025-06-18 →
        // 2025-06-18; the fallback half — 2026-07-28 → 2025-11-25 — is
        // pinned by the stateless test below).
        let init = http
            .post(format!("http://{addr}/mcp"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(&serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "integration-test", "version": "0.0.0" }
                }
            }))
            .send()
            .await
            .expect("initialize must reach the server");
        assert_eq!(init.status(), reqwest::StatusCode::OK);
        // (Session header is read BEFORE .text(): reqwest::text() consumes
        // the response.)
        let session_id = init
            .headers()
            .get("Mcp-Session-Id")
            .expect("server must issue Mcp-Session-Id on initialize")
            .to_str()
            .expect("Mcp-Session-Id must be valid UTF-8 (spec: visible ASCII)")
            .to_string();
        let init_body = init
            .text()
            .await
            .expect("initialize body must be readable over loopback");
        assert!(
            init_body.contains("\"protocolVersion\"") && init_body.contains("2025-06-18"),
            "initialize must ECHO a supported legacy version, got: {init_body}"
        );

        // Initialized notification completes the handshake (202 Accepted).
        let notified = http
            .post(format!("http://{addr}/mcp"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Mcp-Session-Id", session_id.as_str())
            .json(&serde_json::json!({
                "jsonrpc": "2.0", "method": "notifications/initialized"
            }))
            .send()
            .await
            .expect("initialized notification must reach the server");
        assert!(
            notified.status().is_success(),
            "initialized notification status: {}",
            notified.status()
        );

        let response = http
            .post(format!("http://{addr}/mcp"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Mcp-Session-Id", session_id.as_str())
            .json(&serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}
            }))
            .send()
            .await
            .expect("POST /mcp must reach the server");

        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body = response.text().await.unwrap();
        // Streamable-HTTP may answer as plain JSON or SSE-framed; both carry
        // the JSON-RPC envelope.
        assert!(body.contains("jsonrpc"), "JSON-RPC envelope missing: {body}");
        assert!(
            body.contains("tokenspot_get_markets"),
            "tool roster missing from tools/list: {body}"
        );

        // Graceful stop: cancel → accept loop breaks → task finishes.
        shutdown.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .expect("serve_http must exit promptly on cancellation")
            .expect("serve_http task must not panic");
    }

    /// Stateless-core routing: a client negotiating the newest
    /// protocol version is served through rmcp's stateless negotiation path.
    /// The tool roster must still arrive; a session header is sent only if
    /// the server issues one.
    #[tokio::test]
    async fn stateless_2026_07_28_client_gets_tools_list() {
        use crate::client::TokenSpotClient;
        use crate::mcp_tools::TokenSpotServer;
        use crate::ws::state::WsState;
        use hyper_util::{
            rt::{TokioExecutor, TokioIo},
            server::conn::auto::Builder,
            service::TowerToHyperService,
        };
        use rmcp::transport::streamable_http_server::{StreamableHttpService, session::local::LocalSessionManager};

        let client = TokenSpotClient::new();
        let ws_state = WsState::shared();
        // Hardened config — production parity incl. the Origin/Host guards.
        let service = TowerToHyperService::new(StreamableHttpService::new(
            move || Ok(TokenSpotServer::from_components(client.clone(), ws_state.clone())),
            LocalSessionManager::default().into(),
            hardened_config("127.0.0.1".parse().unwrap()),
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let shutdown = tokio_util::sync::CancellationToken::new();
        let server = tokio::spawn(super::serve_http(listener, 8, shutdown.clone(), move |stream| {
            let service = service.clone();
            async move {
                let _ = Builder::new(TokioExecutor::default())
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            }
        }));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let http = reqwest::Client::new();
        let init = http
            .post(format!("http://{addr}/mcp"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(&serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {
                    "protocolVersion": "2026-07-28",
                    "capabilities": {},
                    "clientInfo": { "name": "stateless-test", "version": "0.0.0" }
                }
            }))
            .send()
            .await
            .expect("2026-07-28 initialize must reach the server");
        assert_eq!(init.status(), reqwest::StatusCode::OK);
        // Same #1247 contract as the legacy test: initialize always answers
        // with the newest legacy version (2025-11-25), even for a client
        // naming 2026-07-28 — stateless routing happens per-request, not here.
        // (Session header read BEFORE .text(): reqwest::text() consumes the
        // response.)
        let session_id = init.headers().get("Mcp-Session-Id").map(|v| {
            v.to_str()
                .expect("Mcp-Session-Id must be valid UTF-8 (spec: visible ASCII)")
                .to_string()
        });
        let init_body = init
            .text()
            .await
            .expect("initialize body must be readable over loopback");
        assert!(
            init_body.contains("\"protocolVersion\"") && init_body.contains("2025-11-25"),
            "initialize must fall back to newest legacy version, got: {init_body}"
        );

        let mut request = http
            .post(format!("http://{addr}/mcp"))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(sid) = session_id.as_deref() {
            request = request.header("Mcp-Session-Id", sid);
        }
        let response = request
            .json(&serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}
            }))
            .send()
            .await
            .expect("tools/list must reach the server");

        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body = response.text().await.unwrap();
        assert!(body.contains("jsonrpc"), "JSON-RPC envelope missing: {body}");
        assert!(
            body.contains("tokenspot_get_markets"),
            "tool roster missing from stateless tools/list: {body}"
        );
        // SEP-2322: this session negotiated the 2025-11-25 fallback at
        // initialize and the request carries no _meta protocolVersion, so rmcp
        // strips resultType (handler/server.rs: strip_result_type_for_legacy_peer
        // keyed on sep_2322_supported). Spec: clients MUST treat absent as
        // "complete". The PRESENT half is pinned in server_e2e_tests via the
        // designed 2026-07-28 surface — `discover`, whose result_type is
        // required. (An earlier assert here expected presence on this path —
        // wrong inference from "stateless HTTP"; since corrected.)
        assert!(
            !body.contains("\"resultType\""),
            "legacy-fallback session must NOT carry resultType: {body}"
        );

        shutdown.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .expect("serve_http must exit promptly on cancellation")
            .expect("serve_http task must not panic");
    }

    /// Origin/Host guard wire proof: the hardened config rejects cross-origin browser
    /// requests and Host-rebinding probes (spec MUST: invalid `Origin` →
    /// 403) while local tooling — any loopback origin, any port — and
    /// Origin-less clients (curl, MCP clients, Origin-stripping proxies)
    /// pass. rmcp validates pre-dispatch on EVERY request, `initialize`
    /// included (verified against the vendored source when the guards
    /// landed; the passing test re-proves it on every pin).
    #[tokio::test]
    async fn origin_and_host_guards_block_rebinding_but_pass_local_and_originless() {
        use crate::client::TokenSpotClient;
        use crate::mcp_tools::TokenSpotServer;
        use crate::ws::state::WsState;
        use hyper_util::{
            rt::{TokioExecutor, TokioIo},
            server::conn::auto::Builder,
            service::TowerToHyperService,
        };
        use rmcp::transport::streamable_http_server::{StreamableHttpService, session::local::LocalSessionManager};

        let client = TokenSpotClient::new();
        let ws_state = WsState::shared();
        let service = TowerToHyperService::new(StreamableHttpService::new(
            move || Ok(TokenSpotServer::from_components(client.clone(), ws_state.clone())),
            LocalSessionManager::default().into(),
            hardened_config("127.0.0.1".parse().unwrap()),
        ));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral bind must succeed");
        let addr = listener.local_addr().expect("local addr");
        let port = addr.port();
        let shutdown = tokio_util::sync::CancellationToken::new();
        let server = tokio::spawn(super::serve_http(listener, 8, shutdown.clone(), move |stream| {
            let service = service.clone();
            async move {
                let _ = Builder::new(TokioExecutor::default())
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            }
        }));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let http = reqwest::Client::new();
        // Owned-args helper fn (a capturing closure returning `async move`
        // tangles `addr`/param lifetimes — E0312-class borrow machinery the
        // compiler rejected).
        async fn probe(
            http: reqwest::Client,
            addr: std::net::SocketAddr,
            origin: Option<String>,
            host: Option<String>,
        ) -> reqwest::StatusCode {
            let mut request = http
                .post(format!("http://{addr}/mcp"))
                .header("Content-Type", "application/json")
                .header("Accept", "application/json, text/event-stream");
            if let Some(origin) = origin {
                request = request.header("Origin", origin);
            }
            if let Some(host) = host {
                request = request.header("Host", host);
            }
            request
                .json(&serde_json::json!({
                    "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-06-18",
                        "capabilities": {},
                        "clientInfo": { "name": "origin-guard-test", "version": "0.0.0" }
                    }
                }))
                .send()
                .await
                .expect("probe must reach the server")
                .status()
        }

        // Origin-less clients (curl, MCP clients, stripping proxies) pass.
        assert_eq!(probe(http.clone(), addr, None, None).await, reqwest::StatusCode::OK);

        // Local web tooling: every loopback origin, any port, passes.
        assert_eq!(
            probe(http.clone(), addr, Some(format!("http://localhost:{port}")), None).await,
            reqwest::StatusCode::OK
        );
        assert_eq!(
            probe(http.clone(), addr, Some(format!("http://127.0.0.1:{port}")), None).await,
            reqwest::StatusCode::OK
        );
        assert_eq!(
            probe(http.clone(), addr, Some(format!("http://[::1]:{port}")), None).await,
            reqwest::StatusCode::OK
        );

        // The DNS-rebinding shape: a rebound page still carries the
        // attacker's origin → 403 (spec MUST).
        assert_eq!(
            probe(http.clone(), addr, Some("https://evil.example".into()), None).await,
            reqwest::StatusCode::FORBIDDEN
        );
        // Sandboxed-browser `Origin: null` is not in the allowlist → 403.
        assert_eq!(
            probe(http.clone(), addr, Some("null".into()), None).await,
            reqwest::StatusCode::FORBIDDEN
        );

        // rmcp's own Host-header rebinding defense (loopback-triple default,
        // active since 3.7) — pinned here so the corrected expectation is a wire
        // fact: an off-loopback Host is refused even with no Origin present.
        assert_eq!(
            probe(http.clone(), addr, None, Some("evil.example:8080".into())).await,
            reqwest::StatusCode::FORBIDDEN
        );

        shutdown.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .expect("serve_http must exit promptly on cancellation")
            .expect("serve_http task must not panic");
    }

    /// Bearer-guard wire proof: the BearerAuthGuard (tower middleware wrapping the
    /// rmcp StreamableHttpService, outermost) rejects requests without a
    /// valid `Authorization: Bearer <token>` header (401 + WWW-Authenticate),
    /// passes valid tokens through to the inner service (200), and is a
    /// complete pass-through when no token is configured (the loopback
    /// single-user default — the existing integration tests prove this leg
    /// by construction: they run without EXCHANGE_HTTP_TOKEN and get 200s).
    #[tokio::test]
    async fn bearer_guard_rejects_invalid_tokens_and_passes_valid_ones() {
        use crate::client::TokenSpotClient;
        use crate::mcp_tools::TokenSpotServer;
        use crate::ws::state::WsState;
        use hyper_util::{
            rt::{TokioExecutor, TokioIo},
            server::conn::auto::Builder,
            service::TowerToHyperService,
        };
        use rmcp::transport::streamable_http_server::{StreamableHttpService, session::local::LocalSessionManager};

        const TEST_TOKEN: &str = "wire-test-token-0123456789abcdef0123456789abcdef"; // 32+ bytes

        let client = TokenSpotClient::new();
        let ws_state = WsState::shared();
        let service = StreamableHttpService::new(
            move || Ok(TokenSpotServer::from_components(client.clone(), ws_state.clone())),
            LocalSessionManager::default().into(),
            hardened_config("127.0.0.1".parse().unwrap()),
        );
        let service = TowerToHyperService::new(crate::bootstrap::http_guard::BearerAuthGuard::new(
            service,
            Some(TEST_TOKEN),
        ));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral bind must succeed");
        let addr = listener.local_addr().expect("local addr");
        let shutdown = tokio_util::sync::CancellationToken::new();
        let server = tokio::spawn(super::serve_http(listener, 8, shutdown.clone(), move |stream| {
            let service = service.clone();
            async move {
                let _ = Builder::new(TokioExecutor::default())
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            }
        }));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        async fn auth_probe(
            http: reqwest::Client,
            addr: std::net::SocketAddr,
            auth_header: Option<String>,
        ) -> reqwest::StatusCode {
            let mut request = http
                .post(format!("http://{addr}/mcp"))
                .header("Content-Type", "application/json")
                .header("Accept", "application/json, text/event-stream");
            if let Some(auth) = auth_header {
                request = request.header("Authorization", auth);
            }
            request
                .json(&serde_json::json!({
                    "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-06-18",
                        "capabilities": {},
                        "clientInfo": { "name": "auth-guard-test", "version": "0.0.0" }
                    }
                }))
                .send()
                .await
                .expect("probe must reach the server")
                .status()
        }

        let http = reqwest::Client::new();

        // Valid token → passes through to the inner service → 200.
        assert_eq!(
            auth_probe(http.clone(), addr, Some(format!("Bearer {TEST_TOKEN}"))).await,
            reqwest::StatusCode::OK
        );

        // No auth header → 401.
        assert_eq!(
            auth_probe(http.clone(), addr, None).await,
            reqwest::StatusCode::UNAUTHORIZED
        );

        // Wrong token → 401.
        assert_eq!(
            auth_probe(
                http.clone(),
                addr,
                Some("Bearer wrong-token-same-length-0123456789ab".into())
            )
            .await,
            reqwest::StatusCode::UNAUTHORIZED
        );

        // Wrong scheme (`Basic …`) → 401 (only `Bearer ` prefix is parsed).
        assert_eq!(
            auth_probe(http.clone(), addr, Some(format!("Basic {TEST_TOKEN}"))).await,
            reqwest::StatusCode::UNAUTHORIZED
        );

        shutdown.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .expect("serve_http must exit promptly on cancellation")
            .expect("serve_http task must not panic");
    }
}
