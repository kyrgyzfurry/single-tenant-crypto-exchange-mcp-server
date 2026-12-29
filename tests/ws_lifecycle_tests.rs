//! The WS client run-loop lifecycle over a real
//! local WebSocket server: connect → Connected → fixture frames populate the
//! caches → control-frame arms (server Ping answered with Pong, unsolicited
//! Pong + Binary absorbed without dying, clean Close → fast 200 ms reconnect,
//! unclean drop → backoff reconnect) → subscription change → re-subscribe →
//! cancel → shutdown clears. This is the only test in the repo that executes
//! `run_ws_client`'s connect/message/select arms.
//!
//! ENV GLOBAL: `EXCHANGE_WS_URL` is the ONE env var this loop reads (exactly
//! once, at task start — client.rs head), so this suite is a SINGLE
//! whole-lifecycle test per the house rule for shared globals, with the env
//! set BEFORE the task spawns. Edition 2024 makes env mutation `unsafe`; the
//! SAFETY justification is inline.

use std::time::Duration;

use futures_util::StreamExt; // .next() on the server-side stream — same crate, same style
use futures_util::sink::SinkExt; // .send() on WebSocketStream — production's own import (ws/client.rs:3)
use single_tenant_crypto_exchange_mcp_server::ws::client::run_ws_client;
use single_tenant_crypto_exchange_mcp_server::ws::state::WsState;
use single_tenant_crypto_exchange_mcp_server::ws::types::WsConnectionStatus;
use tokio_tungstenite::tungstenite::Message;

const TICKER_FRAME: &str = r#"{"btcusdt.ticker":{"low":"63000","high":"65000","last":"64250.5","rlast":"64250.5","at":1781000000,"open":"64000","base_volume":"123.45","quote_volume":"7938000.0","sell":"64251","buy":"64250","price_change_percent":"0.39","market_cap":"5337.65"}}"#;
const KLINE_FRAME: &str = r#"{"btcusdt-kline-1m":{"close":"64250.5","high":"64300","low":"64100","open":"64200","time":1781000000,"volume":"12.5"}}"#;

async fn wait_status(state: &WsState, want: WsConnectionStatus, what: &str) {
    for _ in 0..100 {
        if state.connection_status().await == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "{what}: status never reached {want:?}, now {:?}",
        state.connection_status().await
    );
}

#[tokio::test]
async fn ws_client_full_lifecycle_over_local_server() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let addr = listener.local_addr().expect("port");
    // SAFETY(env): edition 2024 marks env mutation `unsafe`. Sound here:
    // #[tokio::test] runs a current-thread runtime (no concurrent env readers
    // in this process), this is the suite's ONLY test, and the var is set
    // BEFORE the WS task spawns — run_ws_client reads EXCHANGE_WS_URL
    // exactly once, at start (verified in client.rs head).
    unsafe { std::env::set_var("EXCHANGE_WS_URL", format!("ws://{addr}")) };

    let state = WsState::shared();
    state.add_subscriptions(&["btcusdt".to_string()]).await;
    let ct = tokio_util::sync::CancellationToken::new();
    let subs_rx = state.subs_changed_receiver();
    let task = tokio::spawn(run_ws_client(
        state.clone(),
        subs_rx,
        ct.clone(),
        true, // stdio_mode: reconnect noise stays at debug
    ));

    // 1. First connect: accepted, status Connected.
    // (tungstenite 0.30: accept_async returns the stream ALONE — the
    // (stream, response) tuple shape is pre-0.30.)
    let mut stream1 = tokio::time::timeout(Duration::from_secs(10), async {
        let (s, _) = listener.accept().await.expect("first connect arrives");
        tokio_tungstenite::accept_async(s).await.expect("ws handshake")
    })
    .await
    .expect("client must connect promptly");
    wait_status(&state, WsConnectionStatus::Connected, "after first accept").await;

    // 2. Fixture frames populate the caches through the real parse routing.
    stream1
        .send(Message::Text(TICKER_FRAME.into()))
        .await
        .expect("send ticker");
    stream1
        .send(Message::Text(KLINE_FRAME.into()))
        .await
        .expect("send kline");
    for _ in 0..100 {
        if state.get_ticker("btcusdt").await.is_some() && state.get_kline("btcusdt-kline-1m").await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let ticker = state
        .get_ticker("btcusdt")
        .await
        .expect("ticker cache populated by the live loop");
    assert_eq!(ticker.last, "64250.5");
    assert!(
        state.get_kline("btcusdt-kline-1m").await.is_some(),
        "kline cache populated (the normalized pair-kline-1m key)"
    );

    // 2b. Control-frame arms of the live loop:
    //  (a) server Ping → the client MUST answer Pong (the pong arm);
    //  (b) unsolicited Pong → absorbed by the catch-all arm;
    //  (c) Binary → absorbed, NOT fatal — proven by a follow-up Text frame
    //      still populating the cache through the same connection.
    stream1.send(Message::Ping(vec![].into())).await.expect("send ping");
    loop {
        match stream1.next().await {
            Some(Ok(Message::Pong(_))) => break, // the client's pong came back
            Some(Ok(_)) => continue,             // frames queued before it
            other => panic!("expected the client's Pong, got: {other:?}"),
        }
    }
    stream1
        .send(Message::Pong(vec![].into()))
        .await
        .expect("send unsolicited pong (catch-all arm)");
    stream1
        .send(Message::Binary(vec![1, 2, 3].into()))
        .await
        .expect("send binary (absorbed, not parsed)");
    const TICKER_FRAME_2: &str = r#"{"btcusdt.ticker":{"low":"63000","high":"65000","last":"64300.0","rlast":"64300.0","at":1781000001,"open":"64000","base_volume":"123.45","quote_volume":"7938000.0","sell":"64301","buy":"64300","price_change_percent":"0.39","market_cap":"5337.65"}}"#;
    stream1
        .send(Message::Text(TICKER_FRAME_2.into()))
        .await
        .expect("send follow-up ticker after binary");
    for _ in 0..100 {
        if state.get_ticker("btcusdt").await.is_some_and(|t| t.last == "64300.0") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        state.get_ticker("btcusdt").await.is_some_and(|t| t.last == "64300.0"),
        "the connection survived the Binary frame — the updated ticker landed"
    );

    // 3. CLEAN close: the server sends Close → the client takes the clean
    //    arm and fast-reconnects (~200 ms — the was_clean_close path, not
    //    the exponential backoff).
    stream1.send(Message::Close(None)).await.expect("send close frame");
    let mut stream2 = tokio::time::timeout(Duration::from_secs(10), async {
        let (s, _) = listener.accept().await.expect("clean-close reconnect arrives");
        tokio_tungstenite::accept_async(s).await.expect("ws handshake 2")
    })
    .await
    .expect("client must fast-reconnect after a clean close");
    wait_status(&state, WsConnectionStatus::Connected, "after clean-close reconnect").await;

    // 3b. UNCLEAN drop: the server vanishes (TCP reset/EOF → the Err/None
    //     break arm, was_clean_close=false) → reconnect via the backoff path.
    stream2
        .send(Message::Text(TICKER_FRAME.into()))
        .await
        .expect("stream2 usable before the drop");
    drop(stream2);
    let _stream3 = tokio::time::timeout(Duration::from_secs(10), async {
        let (s, _) = listener.accept().await.expect("backoff reconnect arrives");
        tokio_tungstenite::accept_async(s).await.expect("ws handshake 3")
    })
    .await
    .expect("client must reconnect after the unclean drop (base delay + jitter)");
    wait_status(&state, WsConnectionStatus::Connected, "after unclean reconnect").await;

    // 4. Subscription change → watch signal → re-subscribe on a fresh conn.
    state.add_subscriptions(&["ethusdt".to_string()]).await;
    let _stream4 = tokio::time::timeout(Duration::from_secs(10), async {
        let (s, _) = listener.accept().await.expect("re-subscribe connect arrives");
        tokio_tungstenite::accept_async(s).await.expect("ws handshake 4")
    })
    .await
    .expect("subscription change must trigger a reconnect with the new set");
    let subs = state.active_subscriptions().await;
    assert!(subs.contains(&"btcusdt".to_string()) && subs.contains(&"ethusdt".to_string()));

    // 5. Cancel → the loop breaks → the state reports Disconnected.
    ct.cancel();
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .expect("run_ws_client must exit on cancellation")
        .expect("the ws task must not panic");
    assert_eq!(state.connection_status().await, WsConnectionStatus::Disconnected);

    // SAFETY(env): same single-threaded justification as the set above.
    unsafe { std::env::remove_var("EXCHANGE_WS_URL") };
}
