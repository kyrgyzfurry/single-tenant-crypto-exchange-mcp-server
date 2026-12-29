//! The process wiring end-to-end: spawn the real
//! binary (`CARGO_BIN_EXE_`), speak JSON-RPC over piped stdio (the same
//! NDJSON framing as production), then close stdin → rmcp ends the service →
//! the process exits gracefully. The only route into main.rs + logging.rs +
//! run_stdio/waiting (~46 otherwise-dark lines).
//!
//! Child env hygiene: EXCHANGE_WS_URL points at loopback :1 (instant refuse
//! — the WS task idles in its reconnect backoff, its stdio-mode logs at
//! debug, RUST_LOG=warn silences the banner); credentials are env_removed.
//! dotenvy loads .env from CWD but NEVER overrides already-set vars, so the
//! WS override sticks even where a real .env exists; no private call is made
//! regardless. Coverage note: the instrumented child inherits
//! LLVM_PROFILE_FILE, so its profraw merges into the llvm-cov report —
//! validated by the end-of-campaign measurement.
//!
//! Renamed-env compatibility (the `EXCHANGE_*` primary / `TOKENSPOT_*` legacy
//! alias pairs in `src/exchange/env_names.rs`): two tests drive the REAL binary
//! so the OnceLock-cached readers start fresh — the legacy names must still
//! configure the server (a redeployed MCP keeps its client config unchanged),
//! and the primary must win when both are set.

use std::process::Stdio;
use std::time::Duration;

// Async IO on a child process requires TOKIO's process module: std's
// ChildStdin/Stdout implement none of tokio's async traits (the Phase-4
// lesson — E0432/E0599 class). Stdio itself comes from std::process —
// tokio's re-export of it is private (E0603 lesson).
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[tokio::test]
async fn stdio_server_process_speaks_jsonrpc_and_exits_on_eof() {
    // CARGO_BIN_EXE_ keeps the [[bin]] name's DASHES verbatim (probed
    // empirically): single-tenant-crypto-exchange-mcp-server, not single_tenant_crypto_exchange_mcp_server.
    let mut child = Command::new(env!("CARGO_BIN_EXE_single-tenant-crypto-exchange-mcp-server"))
        .env("EXCHANGE_WS_URL", "ws://127.0.0.1:1") // instant refuse
        .env("RUST_LOG", "warn")
        .env_remove("EXCHANGE_API_UID")
        .env_remove("EXCHANGE_API_KEY_SECRET")
        .env_remove("TOKENSPOT_API_KEY_UID")
        .env_remove("TOKENSPOT_API_KEY")
        .env_remove("TOKENSPOT_API_SECRET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("binary spawns");
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);

    // initialize → echo; notifications/initialized; tools/list → roster.
    let init = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "process-stdio-test", "version": "0.0.0" }
        }
    });
    let mut line = init.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.expect("write init");
    stdin.flush().await.expect("flush init");
    let mut buf = String::new();
    tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut buf))
        .await
        .expect("initialize must answer")
        .expect("stdout open");
    let resp: serde_json::Value =
        serde_json::from_str(buf.trim()).unwrap_or_else(|e| panic!("non-JSON from process ({e}): {buf}"));
    assert_eq!(resp["result"]["protocolVersion"], "2025-06-18", "echo: {resp}");

    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .expect("write initialized");
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
        .await
        .expect("write tools/list");
    stdin.flush().await.expect("flush");

    let mut tools_line = String::new();
    loop {
        tools_line.clear();
        tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut tools_line))
            .await
            .expect("tools/list must answer")
            .expect("stdout open");
        let v: serde_json::Value = match serde_json::from_str(tools_line.trim()) {
            Ok(v) => v,
            Err(_) => continue, // any interleaved notification line — skip
        };
        if v.get("id").and_then(|i| i.as_i64()) == Some(2) {
            let tools = v["result"]["tools"].as_array().expect("roster");
            assert_eq!(tools.len(), 40, "the full roster over a real process");
            assert!(tools.iter().any(|t| t["name"] == "tokenspot_get_markets"));
            break;
        }
    }

    // Close stdin → rmcp ends the service → the process exits 0.
    drop(stdin);
    wait_graceful_exit(&mut child).await;
    // Drain remaining stdout so the child never blocks on a full pipe.
    let mut sink = Vec::new();
    let _ = reader.read_to_end(&mut sink).await;
}

/// Close-stdin → graceful-exit-0 wait with the timeout+kill fallback: if the
/// service ever waits on its cancellation token instead of stdin-EOF, kill
/// after the deadline — coverage still counts, but the graceful-EOF claim
/// then needs a second look rather than a hanging test.
async fn wait_graceful_exit(child: &mut tokio::process::Child) {
    let deadline = Duration::from_secs(10);
    let started = std::time::Instant::now();
    loop {
        match child.try_wait().expect("child state") {
            Some(status) => {
                assert!(status.success(), "graceful EOF exit, got: {status}");
                break;
            }
            None if started.elapsed() > deadline => {
                child.kill().await.expect("kill");
                panic!("process did not exit on stdin EOF within {deadline:?}");
            }
            None => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

// ── Renamed-env compatibility (EXCHANGE_* primary, TOKENSPOT_* legacy aliases) ──────

/// Every credential/connection variable removed from the child, then exactly the
/// pairs a test sets — from a temp CWD so no developer `.env` interferes, with
/// `RUST_LOG` unset so the DEFAULT stdio filter path is what runs.
fn spawn_env_compat_server(env: &[(&str, &str)]) -> tokio::process::Child {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_single-tenant-crypto-exchange-mcp-server"));
    cmd.current_dir(std::env::temp_dir())
        .env_remove("RUST_LOG")
        .env_remove("EXCHANGE")
        .env_remove("EXCHANGE_API_UID")
        .env_remove("EXCHANGE_API_KEY_SECRET")
        .env_remove("EXCHANGE_BASE_URL")
        .env_remove("EXCHANGE_MAX_RETRIES")
        .env_remove("EXCHANGE_WS_URL")
        .env_remove("TOKENSPOT_API_KEY_UID")
        .env_remove("TOKENSPOT_API_KEY")
        .env_remove("TOKENSPOT_API_SECRET")
        .env_remove("TOKENSPOT_BASE_URL")
        .env_remove("TOKENSPOT_MAX_RETRIES")
        .env_remove("TOKENSPOT_WS_URL");
    for (key, value) in env {
        cmd.env(key, value);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary spawns")
}

/// One NDJSON JSON-RPC round trip against the piped server: send, then read lines
/// until the matching id answers (interleaved notifications are skipped). The 15 s
/// ceiling turns a silent server into a failure instead of a hang.
async fn rpc_round_trip(
    stdin: &mut tokio::process::ChildStdin,
    reader: &mut BufReader<tokio::process::ChildStdout>,
    id: i64,
    method: &str,
    params: serde_json::Value,
) -> serde_json::Value {
    let mut line = serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.expect("write request");
    stdin.flush().await.expect("flush request");
    loop {
        let mut buf = String::new();
        let n = tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut buf))
            .await
            .expect("the request must answer within the ceiling")
            .expect("stdout open");
        assert!(n > 0, "server closed the pipe before answering {method}");
        let msg: serde_json::Value = match serde_json::from_str(buf.trim()) {
            Ok(v) => v,
            Err(_) => continue, // an interleaved notification line — skip
        };
        if msg.get("id").and_then(|i| i.as_i64()) == Some(id) {
            return msg;
        }
    }
}

/// Handshake + `system://status`: does the server consider itself authenticated?
async fn server_reports_authenticated(
    stdin: &mut tokio::process::ChildStdin,
    reader: &mut BufReader<tokio::process::ChildStdout>,
) -> bool {
    let init = rpc_round_trip(
        stdin,
        reader,
        1,
        "initialize",
        serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "env-compat-test", "version": "0.0.0" }
        }),
    )
    .await;
    assert!(init.get("error").is_none(), "initialize must succeed: {init}");
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .expect("write initialized");
    stdin.flush().await.expect("flush initialized");
    let status = rpc_round_trip(
        stdin,
        reader,
        2,
        "resources/read",
        serde_json::json!({ "uri": "system://status" }),
    )
    .await;
    let text = status["result"]["contents"][0]["text"].as_str().unwrap_or_default();
    let payload: serde_json::Value = serde_json::from_str(text).expect("status payload is JSON");
    payload["authenticated"] == serde_json::Value::Bool(true)
}

/// A redeployed server must keep working with an UNCHANGED MCP client config — one
/// that still carries the legacy `TOKENSPOT_*` names. Here the UID arrives under
/// `TOKENSPOT_API_KEY`, the name earlier releases recommended (the second-listed alias —
/// `TOKENSPOT_API_KEY_UID`, the first, is driven by the precedence test below). The
/// legacy aliases configure the real binary end to end, and because the deprecation
/// notice is `debug` on stdio, stderr stays BANNER-ONLY under the default filter.
#[tokio::test]
async fn legacy_env_names_still_configure_the_server() {
    let mut child = spawn_env_compat_server(&[
        ("TOKENSPOT_API_KEY", "legacy-key-uid"),
        ("TOKENSPOT_API_SECRET", "0123456789abcdef0123456789abcdef"),
        ("TOKENSPOT_WS_URL", "ws://127.0.0.1:1"), // instant refuse — the WS task idles
    ]);
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("piped stdout"));
    let stderr_handle = child.stderr.take().expect("piped stderr");

    assert!(
        server_reports_authenticated(&mut stdin, &mut reader).await,
        "the legacy TOKENSPOT_* names must still configure the real binary (redeployed MCP config)"
    );

    drop(stdin);
    wait_graceful_exit(&mut child).await;
    let mut stderr = String::new();
    BufReader::new(stderr_handle)
        .read_to_string(&mut stderr)
        .await
        .expect("read stderr");
    let leaked: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.contains("starting"))
        .collect();
    assert!(
        leaked.is_empty(),
        "a legacy alias taking effect must not leak onto stdio stderr — banner only: {leaked:?}"
    );
    let mut sink = Vec::new();
    let _ = reader.read_to_end(&mut sink).await;
}

/// When both names are set the PRIMARY wins — proven by what the server does next,
/// not by reading its config: with a valid primary secret and a garbage legacy one,
/// the signed call reaches the (refused) upstream — an in-band `http_error`; with the
/// roles swapped, the primary is read AND honored even though invalid, so signing fails
/// on the entropy floor — an in-band `internal_error`. Retries are 0 and the upstream
/// is loopback port 1 (instant refuse on every platform), so both legs are fast.
#[tokio::test]
async fn primary_name_overrides_legacy_name() {
    const GOOD_SECRET: &str = "0123456789abcdef0123456789abcdef"; // ≥32 bytes: passes the entropy floor
    const BAD_SECRET: &str = "short"; // fails the floor → signing error, type internal_error

    async fn signed_call_type(env: &[(&str, &str)]) -> (String, String) {
        let mut child = spawn_env_compat_server(env);
        let mut stdin = child.stdin.take().expect("piped stdin");
        let mut reader = BufReader::new(child.stdout.take().expect("piped stdout"));
        assert!(
            server_reports_authenticated(&mut stdin, &mut reader).await,
            "credentials present"
        );
        let call = rpc_round_trip(
            &mut stdin,
            &mut reader,
            3,
            "tools/call",
            serde_json::json!({ "name": "tokenspot_get_balance_list", "arguments": {} }),
        )
        .await;
        let res = &call["result"];
        assert_eq!(
            res["isError"], true,
            "the refused upstream must surface in-band: {call}"
        );
        let kind = res["structuredContent"]["type"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let text = res["content"][0]["text"].as_str().unwrap_or_default().to_string();
        drop(stdin);
        wait_graceful_exit(&mut child).await;
        let mut sink = Vec::new();
        let _ = reader.read_to_end(&mut sink).await;
        (kind, text)
    }

    let common: &[(&str, &str)] = &[
        ("EXCHANGE_BASE_URL", "http://127.0.0.1:1"),
        ("EXCHANGE_WS_URL", "ws://127.0.0.1:1"),
        ("EXCHANGE_MAX_RETRIES", "0"), // one attempt — no backoff in the test
    ];
    let mut primary_wins: Vec<(&str, &str)> = common.to_vec();
    primary_wins.extend([
        ("EXCHANGE_API_UID", "primary-key-uid"),
        ("EXCHANGE_API_KEY_SECRET", GOOD_SECRET),
        ("TOKENSPOT_API_KEY_UID", "legacy-garbage"),
        ("TOKENSPOT_API_SECRET", BAD_SECRET),
    ]);
    let (kind, _) = signed_call_type(&primary_wins).await;
    assert_eq!(
        kind, "http_error",
        "the PRIMARY secret signed the request to the refused loopback (a legacy read would have failed signing)"
    );

    let mut legacy_valid_primary_garbage: Vec<(&str, &str)> = common.to_vec();
    legacy_valid_primary_garbage.extend([
        ("TOKENSPOT_API_KEY_UID", "legacy-key-uid"),
        ("TOKENSPOT_API_SECRET", GOOD_SECRET),
        ("EXCHANGE_API_UID", "primary-garbage"),
        ("EXCHANGE_API_KEY_SECRET", BAD_SECRET),
    ]);
    let (kind, text) = signed_call_type(&legacy_valid_primary_garbage).await;
    assert_eq!(
        kind, "internal_error",
        "the invalid PRIMARY was read and honored: {text}"
    );
    assert!(
        text.contains("Secret key too short"),
        "the entropy floor fired on the primary: {text}"
    );
}
/// The stdio default filter scopes rmcp's warn-level response logging off
/// stderr (a deliberate `-32602` validation rejection produces
/// `WARN response error …` on stderr, and stdio clients drop the tool
/// lists on it). `RUST_LOG` is REMOVED here — the DEFAULT
/// filter path — and the child runs from a temp CWD so a developer's `.env`
/// cannot inject a filter (dotenvy only reads the working directory).
/// A tools/call returning `-32602` (uppercase currency — rejected before any
/// HTTP, no credentials needed) must arrive as the JSON-RPC error over stdout
/// while stderr carries our info banner (the filter is info-level, not
/// over-suppressed) but NOT rmcp's `response error` duplicate.
#[tokio::test]
async fn default_rust_log_scopes_rmcp_warns_off_stdio_stderr() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_single-tenant-crypto-exchange-mcp-server"))
        .current_dir(std::env::temp_dir()) // no .env pickup — the pure default
        .env("EXCHANGE_WS_URL", "ws://127.0.0.1:1") // instant refuse
        // For the terminal-retry arm below: valid-shaped credentials (32-byte
        // dummy secret passes the entropy floor) + an unreachable upstream —
        // connect-refused is retryable, so the call exercises the full
        // retry → terminal-warn → in-band-error path.
        .env("EXCHANGE_API_UID", "test-key-uid")
        .env("EXCHANGE_API_KEY_SECRET", "0123456789abcdef0123456789abcdef")
        .env("EXCHANGE_BASE_URL", "http://127.0.0.1:1")
        .env("EXCHANGE_MAX_RETRIES", "2")
        .env_remove("RUST_LOG") // the DEFAULT filter path under test
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped()) // captured — the assertion surface
        .spawn()
        .expect("binary spawns");
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let stderr_handle = child.stderr.take().expect("piped stderr");

    // Handshake.
    let init = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "rmcp-scope-test", "version": "0.0.0" }
        }
    });
    let mut line = init.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.expect("write init");
    stdin.flush().await.expect("flush init");
    let mut buf = String::new();
    tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut buf))
        .await
        .expect("initialize must answer")
        .expect("stdout open");
    let resp: serde_json::Value =
        serde_json::from_str(buf.trim()).unwrap_or_else(|e| panic!("non-JSON from process ({e}): {buf}"));
    assert_eq!(resp["result"]["protocolVersion"], "2025-06-18", "echo: {resp}");

    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
        .await
        .expect("write initialized");

    // The deliberate -32602: uppercase currency is rejected before any HTTP
    // (no credentials needed — validation fires first).
    stdin
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"tokenspot_get_balance\",\"arguments\":{\"currency\":\"BTC\"}}}\n",
        )
        .await
        .expect("write tools/call");
    stdin.flush().await.expect("flush");
    let mut buf = String::new();
    tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut buf))
        .await
        .expect("tools/call must answer")
        .expect("stdout open");
    let resp: serde_json::Value = serde_json::from_str(buf.trim()).unwrap_or_else(|e| panic!("non-JSON ({e}): {buf}"));
    assert_eq!(
        resp["error"]["code"], -32602,
        "the validation rejection still reaches the client over stdout: {resp}"
    );

    // The terminal-failure arm: a TERMINAL client failure (upstream
    // unreachable) makes client.rs log `WARN Request failed: …` with
    // correlation id/attempts — our OWN stderr emitter, equally fatal to
    // stdio clients as rmcp's. Route a private call at a loopback-refused
    // upstream: the connect error is retryable, retries exhaust (default
    // EXCHANGE_MAX_RETRIES=2 → 3 attempts, ~1.5 s backoff), and the
    // terminal error must arrive IN-BAND over stdout while its stderr copy
    // is scoped off by the default filter. A 32-byte dummy secret passes the
    // entropy floor so the call actually reaches the (refused) HTTP layer.
    stdin
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"tokenspot_get_balance\",\"arguments\":{\"currency\":\"usdt\"}}}\n",
        )
        .await
        .expect("write balance call");
    stdin.flush().await.expect("flush");
    let mut buf = String::new();
    tokio::time::timeout(Duration::from_secs(20), reader.read_line(&mut buf))
        .await
        .expect("the exhausted-retry call must answer (3 attempts + backoff)")
        .expect("stdout open");
    let resp: serde_json::Value = serde_json::from_str(buf.trim()).unwrap_or_else(|e| panic!("non-JSON ({e}): {buf}"));
    assert!(
        resp["result"]["isError"] == true,
        "the upstream failure must surface IN-BAND (annotated with correlation id + attempts): {resp}"
    );

    // Graceful exit, then read stderr to completion.
    drop(stdin);
    wait_graceful_exit(&mut child).await;
    let mut stderr = String::new();
    let mut stderr_reader = BufReader::new(stderr_handle);
    stderr_reader.read_to_string(&mut stderr).await.expect("read stderr");
    assert!(
        stderr.contains("starting"),
        "the info-level banner must still print — the default is info-scoped, not over-suppressed: {stderr}"
    );
    // CLASS invariant (allowlist, not forbidden-pattern enumeration — a
    // WS-escalation line once slipped past a pattern list): under
    // the stdio default filter, stderr carries the banner and NOTHING else.
    // Any other line is a leaked emitter: rmcp response-error warns, our
    // client retry warns, the WS escalation, or whatever ships next.
    let leaked: Vec<&str> = stderr
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.contains("starting"))
        .collect();
    assert!(
        leaked.is_empty(),
        "stderr must be banner-only under the stdio default filter — leaked lines: {leaked:?}"
    );
    let mut sink = Vec::new();
    let _ = reader.read_to_end(&mut sink).await;
}

/// logging.rs's fallback arm: an INVALID `RUST_LOG` directive makes
/// `EnvFilter::try_from_default_env` fail → the `unwrap_or_else` installs
/// the transport-aware default filter — proven functionally: the server
/// still initializes and answers. (The sibling test sets "warn", a VALID
/// filter — the success path — so this leg is the only route into the
/// fallback.)
#[tokio::test]
async fn invalid_rust_log_falls_back_to_info_and_still_serves() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_single-tenant-crypto-exchange-mcp-server"))
        .env("EXCHANGE_WS_URL", "ws://127.0.0.1:1") // instant refuse
        // A string starting with '=' cannot parse as an EnvFilter directive —
        // guaranteed Err, exercising the fallback rather than a possibly-valid value.
        .env("RUST_LOG", "===not-a-directive===")
        .env_remove("EXCHANGE_API_UID")
        .env_remove("EXCHANGE_API_KEY_SECRET")
        .env_remove("TOKENSPOT_API_KEY_UID")
        .env_remove("TOKENSPOT_API_KEY")
        .env_remove("TOKENSPOT_API_SECRET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("binary spawns");
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);

    let init = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "invalid-rust-log-test", "version": "0.0.0" }
        }
    });
    let mut line = init.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.expect("write init");
    stdin.flush().await.expect("flush init");
    let mut buf = String::new();
    tokio::time::timeout(Duration::from_secs(15), reader.read_line(&mut buf))
        .await
        .expect("initialize must answer despite the invalid filter (the fallback works)")
        .expect("stdout open");
    let resp: serde_json::Value = serde_json::from_str(buf.trim()).unwrap_or_else(|e| panic!("non-JSON ({e}): {buf}"));
    assert_eq!(resp["result"]["protocolVersion"], "2025-06-18", "echo: {resp}");

    drop(stdin);
    wait_graceful_exit(&mut child).await;
    let mut sink = Vec::new();
    let _ = reader.read_to_end(&mut sink).await;
}
