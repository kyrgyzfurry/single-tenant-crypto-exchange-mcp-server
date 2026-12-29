//! Centralized mock TokenSpot upstream — the ONE harness every HTTP-level
//! test uses . Middleware-shaped request pipeline:
//! recorder (always on) → scripted sequence → per-path override → fixture
//! router (whose fallback is a drift-shaped 404).
//!
//! The server idiom mirrors `src/bootstrap/transport.rs`: ephemeral loopback
//! listener, resilient accept loop, `http1::Builder::serve_connection` over
//! `TokioIo`, abort-on-drop teardown.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;

use super::fixtures::{self, Blueprint};

/// One recorded upstream request — the assertion surface for request-shape
/// tests (headers, form bodies, hit counts).
#[allow(dead_code)] // `method`/`headers`/`body` are first read from the request-shape suites (`path`/`query` already are)
#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    /// Header name lowercased + value — HTTP/1.1 names are case-insensitive.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl RecordedRequest {
    /// First value of a header by case-insensitive name ("" if absent).
    #[allow(dead_code)] // first exercised by the request-shape suites
    pub fn header(&self, name: &str) -> &str {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct MockState {
    recorded: Mutex<Vec<RecordedRequest>>,
    sequences: Mutex<HashMap<String, VecDeque<Blueprint>>>,
    overrides: Mutex<HashMap<String, Blueprint>>,
}

/// The mock upstream. `Drop` aborts the accept loop — a failing assertion can
/// never leak the server task.
pub struct MockTokenSpot {
    /// Base URL to hand to `TokenSpotClient::with_base_url` (loopback, ephemeral port).
    pub base_url: String,
    state: Arc<MockState>,
    handle: tokio::task::JoinHandle<()>,
}

impl MockTokenSpot {
    /// Start on an ephemeral loopback port with the default fixture router.
    pub async fn start() -> Self {
        let state = Arc::new(MockState::default());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral loopback bind cannot fail");
        let addr = listener.local_addr().expect("bound socket has a local addr");
        let accept_state = Arc::clone(&state);
        // Accept-loop shape copied from bootstrap/transport.rs (resilient accept).
        let handle = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let conn_state = Arc::clone(&accept_state);
                tokio::spawn(async move {
                    let _ = http1::Builder::new()
                        .serve_connection(
                            TokioIo::new(stream),
                            service_fn(move |req| handle_request(req, Arc::clone(&conn_state))),
                        )
                        .await;
                });
            }
        });
        Self {
            base_url: format!("http://{addr}"),
            state,
            handle,
        }
    }

    /// Script a FIFO response sequence for a path — retry / error-path tests.
    #[allow(dead_code)] // first exercised by the scripted-sequence suites
    pub fn push_sequence(&self, path: &str, responses: Vec<Blueprint>) {
        self.state
            .sequences
            .lock()
            .expect("sequences lock")
            .entry(path.to_string())
            .or_default()
            .extend(responses);
    }

    /// Pin one fixed response for a path (status injection).
    // Each test binary compiles `common` independently — methods unused in a
    // given binary would warn; these allows are permanent harness policy.
    #[allow(dead_code)]
    pub fn set_override(&self, path: &str, bp: Blueprint) {
        self.state
            .overrides
            .lock()
            .expect("overrides lock")
            .insert(path.to_string(), bp);
    }

    /// Number of recorded requests for an exact path.
    // Per-binary dead-code policy — see the set_override comment.
    #[allow(dead_code)]
    pub fn request_count(&self, path: &str) -> usize {
        self.state
            .recorded
            .lock()
            .expect("recorder lock")
            .iter()
            .filter(|r| r.path == path)
            .count()
    }

    /// All recorded requests for an exact path, oldest first.
    #[allow(dead_code)] // first exercised by the request-shape suites
    pub fn requests_for(&self, path: &str) -> Vec<RecordedRequest> {
        self.state
            .recorded
            .lock()
            .expect("recorder lock")
            .iter()
            .filter(|r| r.path == path)
            .cloned()
            .collect()
    }

    /// The most recent recorded request (any path).
    /// (Unused in some per-binary suites — `common/` compiles per test target.)
    #[allow(dead_code)]
    pub fn last_request(&self) -> RecordedRequest {
        self.state
            .recorded
            .lock()
            .expect("recorder lock")
            .last()
            .expect("at least one request must have been recorded")
            .clone()
    }
}

impl Drop for MockTokenSpot {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

/// The middleware pipeline: 1. recorder (always on) → 2. scripted sequence →
/// 3. per-path override → 4. fixture router (its fallback is the drift-shaped 404).
async fn handle_request(
    req: Request<Incoming>,
    state: Arc<MockState>,
) -> Result<Response<Full<Bytes>>, std::convert::Infallible> {
    let (parts, body) = req.into_parts();
    let body = body
        .collect()
        .await
        .expect("test request body is always readable")
        .to_bytes();
    state.recorded.lock().expect("recorder lock").push(RecordedRequest {
        method: parts.method.to_string(),
        path: parts.uri.path().to_string(),
        query: parts.uri.query().unwrap_or_default().to_string(),
        headers: parts
            .headers
            .iter()
            .map(|(n, v)| (n.as_str().to_ascii_lowercase(), v.to_str().unwrap_or("").to_string()))
            .collect(),
        body: String::from_utf8_lossy(&body).into_owned(),
    });

    let path = parts.uri.path().to_string();
    let blueprint = state
        .sequences
        .lock()
        .expect("sequences lock")
        .get_mut(&path)
        .and_then(|queue| queue.pop_front())
        .or_else(|| state.overrides.lock().expect("overrides lock").get(&path).cloned())
        .unwrap_or_else(|| fixtures::route(&path));

    Ok(Response::builder()
        .status(StatusCode::from_u16(blueprint.status).expect("valid status"))
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(blueprint.body)))
        .expect("static response always builds"))
}
