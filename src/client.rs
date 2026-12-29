use crate::exchange::{env_names, urls};
use crate::types::ApiError;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use serde::de::DeserializeOwned;
use sha2::Sha256;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

type HmacSha256 = Hmac<Sha256>;

/// Enforce AppSec key entropy policy and construct an HMAC signer.
/// Requires key ≥ 32 bytes for Hmac<Sha256> (256-bit minimum entropy).
/// Returns `Err(ClientError::Internal(…))` if the key is too short or
/// cryptographically invalid, so callers never panic on key material.
fn new_hmac(key: &[u8]) -> Result<HmacSha256, ClientError> {
    const MIN_KEY_LEN: usize = 32; // 256 bits minimum for AES-grade security
    if key.len() < MIN_KEY_LEN {
        return Err(ClientError::Internal(format!(
            "Secret key too short: {} bytes (minimum {MIN_KEY_LEN} bytes required)",
            key.len(),
        )));
    }
    HmacSha256::new_from_slice(key)
        .map_err(|_| ClientError::Internal("HMAC Sha256 key init failed — invalid key material".into()))
}

/// Standalone HMAC-SHA256 signature builder for testing and benchmarking.
/// Uses `TokenSpot`'s signature formula: HMAC-SHA256(TIMESTAMP + `KEY_UID` + `RECV_WINDOW` + PAYLOAD, SECRET)
///
/// Returns `Err` on invalid key material (secrets below the ≥32-byte entropy
/// minimum) instead of panicking — a `pub` fn must not carry a panic footgun
///.
#[doc(hidden)]
pub fn build_signature(
    secret: &str,
    timestamp: &str,
    key_uid: &str,
    recv_window: &str,
    payload: &str,
) -> Result<String, &'static str> {
    let data = format!("{timestamp}{key_uid}{recv_window}{payload}");
    let mut mac = new_hmac(secret.as_bytes()).map_err(|_| "HMAC key validation failed — secret must be ≥32 bytes")?;
    mac.update(data.as_bytes());
    let result = mac.finalize();
    Ok(hex::encode(result.into_bytes()))
}

/// A string whose memory is zeroized when dropped, preventing secrets from
/// lingering on the heap. Uses volatile writes to defeat compiler optimization
/// and `MADV_DONTDUMP` (Linux) to exclude heap pages from core dumps.
///
/// Does **not** implement `Deref` — call `expose()` explicitly any time the
/// raw secret value is needed. This makes every exposure point auditable.
///
/// Does **not** implement `Clone` — use `Arc<Secret>` for shared ownership
/// to avoid duplicating sensitive data in memory.
pub struct Secret(String);

impl Secret {
    /// Allocate a new `Arc<Secret>`. The type is intentionally **not** `Clone`,
    /// so every owner must hold an `Arc<Secret>` rather than copying the raw bytes.
    #[must_use] // : constructing and discarding a zeroized secret is always a bug
    pub fn new(s: String) -> Arc<Self> {
        // On Linux, tell the kernel not to include these heap pages in core dumps.
        #[cfg(target_os = "linux")]
        {
            let ptr = s.as_ptr() as usize;
            let len = s.len();
            let page_size = page_size();
            let aligned = ptr - (ptr % page_size);
            let region_len = len + (ptr - aligned);
            // SAFETY:
            // - `aligned` is derived from `s.as_ptr()`, which is valid for the
            // String's current allocation. We round down to a page boundary,
            // so `aligned` is ≤ the allocation start.
            // - `region_len = len + (ptr - aligned)` spans from the page-aligned
            // start to the end of the String's buffer. This never exceeds the
            // allocation because `ptr + len` is the allocation end (String's
            // internal buffer), and `aligned ≤ ptr`.
            // - `MADV_DONTDUMP` is a non-destructive hint (Linux only). The worst
            // case is a return value of -1 (e.g., unsupported kernel or already
            // unmapped region), which we tolerate — it does not modify memory
            // or cause undefined behavior.
            // - The pointer cast `aligned as *mut libc::c_void` is valid because
            // `aligned` originates from a valid `as_ptr()` on a live `String`.
            let ret = unsafe { libc::madvise(aligned as *mut libc::c_void, region_len, libc::MADV_DONTDUMP) };
            if ret != 0 {
                let err = std::io::Error::last_os_error();
                tracing::trace!(?err, "madvise(MADV_DONTDUMP) failed (non-fatal)");
            }
        }
        Arc::new(Self(s))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn as_ptr(&self) -> *const u8 {
        self.0.as_ptr()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY:
        // - We hold `&mut self`, granting exclusive access. The backing `String`
        // buffer is valid and not shared (no `Arc<String>` — we store
        // `Arc<Secret>` at the outer level, and the inner `String` has a
        // single owner at drop time).
        // - `as_bytes_mut()` temporarily breaks the UTF-8 invariant of the
        // `String`, but this is sound because:
        // (a) The `String` is about to be dropped — no further read of the
        // bytes occurs after zeroization, so the invalid UTF-8 is never
        // observed by safe code.
        // (b) We only write `0u8` values; we do not read or interpret the
        // bytes during zeroization.
        // - `write_volatile` is used instead of a simple assignment to defeat
        // compiler elision — the optimizer might otherwise recognize that the
        // `String` is being dropped and skip the writes (dead store
        // elimination). Volatile writes guarantee the zeroization executes.
        // - Each `byte` is a `&mut u8` within the buffer's valid range
        // (`0..len`), so all writes are in-bounds.
        unsafe {
            let bytes = self.0.as_bytes_mut();
            for byte in bytes.iter_mut() {
                std::ptr::write_volatile(byte, 0);
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn page_size() -> usize {
    // SAFETY:
    // - `sysconf(_SC_PAGESIZE)` is thread-safe per POSIX (it is classified as
    // a "thread-safe invariant" function — the return value does not change
    // between calls during program execution).
    // - The function returns `c_long`; the only failure mode is returning -1
    // (e.g., if the option is unsupported), which we handle by checking
    // `size > 0` and falling back to the default 4096.
    // - No pointers are involved, so there is no aliasing or validity concern.
    // - `_SC_PAGESIZE` is a valid `c_int` constant on all Linux targets.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if size > 0 { size as usize } else { 4096 }
}

const DEFAULT_BASE_URL: &str = urls::REST_BASE_URL;
const DEFAULT_RECV_WINDOW: &str = "100000";

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(
        "Authentication required: set {} and {} environment variables",
        crate::exchange::env_names::API_UID,
        crate::exchange::env_names::API_KEY_SECRET
    )]
    NoCredentials,
    #[error("Invalid API UID format")]
    InvalidApiUid(#[source] reqwest::header::InvalidHeaderValue),
    #[error("Invalid header value")]
    InvalidHeader(#[source] reqwest::header::InvalidHeaderValue),
    #[error("API error: {code} - {message}")]
    Api {
        status: Option<u16>,
        code: String,
        message: String,
    },
    #[error("HTTP request failed: {source}{context}")]
    Http { source: reqwest::Error, context: String },
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Internal error: {0}")]
    Internal(String),
}

impl ClientError {
    /// Construct an API error without an HTTP status code.
    /// Convenience for callers and tests.
    pub fn api(code: impl Into<String>, message: impl Into<String>) -> Self {
        ClientError::Api {
            status: None,
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<reqwest::header::InvalidHeaderValue> for ClientError {
    fn from(e: reqwest::header::InvalidHeaderValue) -> Self {
        ClientError::InvalidHeader(e)
    }
}

// Manual (not `#[from]` on the field): thiserror's derive rejects variants
// carrying fields beyond source/backtrace, and the appendable `context`
// field is what lets `annotate_terminal` suffix the correlation id and
// attempt count onto terminal TRANSPORT failures (the annotation gap).
// Empty context keeps the `?`/`.into()` conversion's Display byte-identical
// to the pre-context newtype.
impl From<reqwest::Error> for ClientError {
    fn from(source: reqwest::Error) -> Self {
        ClientError::Http {
            source,
            context: String::new(),
        }
    }
}

const DEFAULT_MAX_RETRIES: u32 = 2;

fn max_retries() -> u32 {
    // Cached: the value cannot meaningfully change at runtime, and retry paths
    // previously paid an env-var syscall per request.
    static MAX_RETRIES: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MAX_RETRIES.get_or_init(|| {
        env_names::MAX_RETRIES
            .get()
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(DEFAULT_MAX_RETRIES)
            .clamp(0, 10)
    })
}
const RETRY_BASE_DELAY: Duration = Duration::from_millis(500);
/// Backoff exponent clamp: `RETRY_BASE_DELAY · 2^min(attempt, 5)` — a single
/// retry never sleeps longer than 16 s, bounding a worst-case
/// `EXCHANGE_MAX_RETRIES=10` run to a human-scale total. Unclamped, the
/// deepest round would sleep 0.5·2⁹ = 256 s (≈8.5 min cumulative), outlasting
/// typical MCP-client timeouts and surfacing as confusing partial states.
const MAX_BACKOFF_EXPONENT: u32 = 5;

/// Pure, deterministic backoff for retry round `attempt` (extraction mirrors
/// `ws::client::jitter_with` — the boundary is testable without sleeping):
/// `RETRY_BASE_DELAY · 2^min(attempt, MAX_BACKOFF_EXPONENT)`, ≤ 16 s.
fn retry_backoff(attempt: u32) -> Duration {
    RETRY_BASE_DELAY * 2u32.pow(attempt.min(MAX_BACKOFF_EXPONENT))
}
/// Derived from the package name so the upstream-facing agent string tracks the
/// crate across a rename instead of silently carrying a stale brand.
const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

fn validate_credential(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Resolve the effective receive window from an optional raw env value.
/// Falls back to (and logs) the default when the value is missing, non-numeric,
/// or outside the 1000..=600000 ms range. Previously the code only *logged*
/// "using default" while still sending the invalid value in the
/// `TS-API-RECV-WINDOW` header.
fn resolve_recv_window(raw: Option<&str>) -> String {
    match raw
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| (1000..=600_000).contains(v))
    {
        Some(val) => val.to_string(),
        None => {
            warn!(
                "{}={raw:?} is missing, invalid, or outside 1000-600000ms — using default {DEFAULT_RECV_WINDOW}ms",
                env_names::RECV_WINDOW
            );
            DEFAULT_RECV_WINDOW.to_string()
        }
    }
}

pub fn url_encode_params(params: &[(String, String)]) -> String {
    serde_urlencoded::to_string(params).unwrap_or_else(|e| {
        const DANGEROUS_CHARS: &[char] = &['&', '=', '#', '\n', '\r', '\0'];
        let has_dangerous = params.iter().any(|(_, v)| v.contains(DANGEROUS_CHARS));
        if has_dangerous {
            warn!("Failed to URL-encode params and fallback would be unsafe: {e}. Returning empty query to avoid injection.");
            return String::new();
        }
        warn!("Failed to URL-encode params: {e}, falling back to simple join");
        params.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
    })
}

pub struct TokenSpotClient {
    http: reqwest::Client,
    /// The exchange UI's "API UID" — header value, HMAC payload part, `uid` query param.
    api_uid: Option<Arc<Secret>>,
    /// The exchange UI's "API Key Secret" — the HMAC key.
    api_key_secret: Option<Arc<Secret>>,
    base_url: String,
    recv_window: String,
}

// `Clone` is implemented manually (not derived) because `Secret` intentionally
// does NOT implement `Clone`. Deriving `Clone` on `TokenSpotClient` would require
// `Secret: Clone`, which would duplicate sensitive key material in memory every
// time the client is cloned (e.g., in retry closures). Instead we store
// `Arc<Secret>` and use `Arc::clone()` here — a cheap atomic reference-count
// bump with zero data copy. The single `Secret` allocation is zeroized once when
// the last `Arc` drops.
impl Clone for TokenSpotClient {
    fn clone(&self) -> Self {
        Self {
            http: self.http.clone(),
            api_uid: self.api_uid.clone(),               // Arc::clone — cheap refcount bump
            api_key_secret: self.api_key_secret.clone(), // Arc::clone — cheap refcount bump
            base_url: self.base_url.clone(),
            recv_window: self.recv_window.clone(),
        }
    }
}

impl Default for TokenSpotClient {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenSpotClient {
    /// Upstream HTTP tuning:
    ///
    /// | Setting | Value | Rationale |
    /// |---|---|---|
    /// | `timeout` | 30 s | whole-request ceiling; TokenSpot endpoints answer in <2 s, so 30 s only trips on genuine stalls — bounded well below the MCP client's patience |
    /// | `connect_timeout` | 10 s | TCP+TLS handshake budget; catches blackholed routes (complements the WS-side `WS_CONNECT_TIMEOUT`) |
    /// | `pool_max_idle_per_host` | 2 | the only host is `api.tokenspot.com`; 2 keep-alive lanes cover the retry loop + one concurrent reader without pinning sockets; extra lanes would idle 99% of the time |
    /// | `pool_idle_timeout` | 90 s | slightly above typical upstream keep-alive (60 s) so the pool retires sockets before the server does, avoiding reuse-after-close errors |
    ///
    /// Verified semantics: `timeout()` spans the ENTIRE
    /// request-response cycle — connection (from pool or fresh), send,
    /// server processing, and full body read — while `connect_timeout()`
    /// governs only TCP+TLS establishment. A pooled request therefore has
    /// one 30 s budget, not 10 + 30.
    ///
    /// Since exactly one client (hence one pool) exists per
    /// process, shared across transports and MCP sessions — these numbers
    /// size a *process-wide* lane set, not per-session ones. Revisit only if
    /// multi-tenant HTTP adoption changes the concurrency profile (same
    /// trigger as the deferred circuit breaker).
    fn build_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .pool_max_idle_per_host(2)
            .pool_idle_timeout(Duration::from_secs(90))
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_else(|e| {
                warn!(error = %e, "Failed to build custom HTTP client, falling back to default");
                reqwest::Client::new()
            })
    }

    #[must_use] // : a discarded client means a discarded shared pool + secrets
    pub fn new() -> Self {
        let api_uid = env_names::API_UID
            .get()
            .ok()
            .filter(|k| validate_credential(k))
            .map(Secret::new);
        let api_key_secret = env_names::API_KEY_SECRET
            .get()
            .ok()
            .filter(|s| validate_credential(s))
            .map(Secret::new);

        if api_uid.is_none() || api_key_secret.is_none() {
            warn!(
                "API credentials not configured. Private endpoints will return errors. Set {} and {} environment variables.",
                env_names::API_UID,
                env_names::API_KEY_SECRET
            );
        } else {
            debug!("API credentials loaded successfully.");
        }

        let base_url = env_names::BASE_URL
            .get()
            .unwrap_or_else(|_| DEFAULT_BASE_URL.to_string());
        let recv_window = resolve_recv_window(env_names::RECV_WINDOW.get().ok().as_deref());
        let http = Self::build_http_client();
        Self {
            http,
            api_uid,
            api_key_secret,
            base_url,
            recv_window,
        }
    }

    /// Construct a client with explicitly-provided credentials, bypassing
    /// environment variables.
    ///
    /// Credential checks here are deliberately shallow (non-empty, no
    /// whitespace/control chars): the ≥32-byte HMAC entropy gate lives in
    /// `sign()` (via `new_hmac`), so a short secret fails at first signed use
    /// with an actionable message rather than at construction — intentional
    /// asymmetry, so DI/test construction never fails on key length (F3
    /// disposition, retired-proposal findings).
    ///
    /// Retained for future dependency-injection and test scenarios. The main
    /// bootstrap path uses [`TokenSpotClient::new()`] which reads from env vars,
    /// but this constructor is useful for integration tests that need to inject
    /// mock credentials without touching the process environment.
    /// (Pub-exported: `dead_code` doesn't fire for public API items.)
    pub fn with_credentials(api_uid: String, api_key_secret: String) -> Self {
        let api_uid = if validate_credential(&api_uid) {
            Some(Secret::new(api_uid))
        } else {
            None
        };
        let api_key_secret = if validate_credential(&api_key_secret) {
            Some(Secret::new(api_key_secret))
        } else {
            None
        };
        if api_uid.is_none() || api_key_secret.is_none() {
            warn!("Provided credentials are empty or contain whitespace/control characters.");
        }
        let http = Self::build_http_client();
        Self {
            http,
            api_uid,
            api_key_secret,
            base_url: DEFAULT_BASE_URL.to_string(),
            recv_window: DEFAULT_RECV_WINDOW.to_string(),
        }
    }

    /// Construct a client pointed at an explicit base URL with explicit
    /// credentials — the seam for the mock-upstream test suite (and for
    /// operators fronting TokenSpot behind a reverse proxy or gateway).
    /// Bypasses environment variables entirely: parallel-safe in tests.
    /// (Pub-exported: `dead_code` doesn't fire for public API items.)
    #[must_use]
    pub fn with_base_url(base_url: impl Into<String>, api_uid: String, api_key_secret: String) -> Self {
        let mut client = Self::with_credentials(api_uid, api_key_secret);
        client.base_url = base_url.into();
        client
    }

    pub fn has_credentials(&self) -> bool {
        self.api_uid.is_some() && self.api_key_secret.is_some()
    }
    pub fn key_uid(&self) -> Option<&str> {
        self.api_uid.as_ref().map(|s| s.expose())
    }

    pub(crate) fn sign(&self, payload: &str) -> Result<(String, String), ClientError> {
        let secret = self
            .api_key_secret
            .as_ref()
            .map(|s| s.expose())
            .ok_or(ClientError::NoCredentials)?;
        let key_uid = self
            .api_uid
            .as_ref()
            .map(|s| s.expose())
            .ok_or(ClientError::NoCredentials)?;
        let timestamp = Self::timestamp_millis()?;
        let data = format!("{}{}{}{}", timestamp, key_uid, self.recv_window, payload);
        let mut mac = new_hmac(secret.as_bytes())?;
        mac.update(data.as_bytes());
        let result = mac.finalize();
        Ok((hex::encode(result.into_bytes()), timestamp))
    }

    fn timestamp_millis() -> Result<String, ClientError> {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis().to_string())
            .map_err(|_| ClientError::Internal("System clock is before UNIX epoch".into()))
    }

    fn auth_headers(&self, payload: &str) -> Result<HeaderMap, ClientError> {
        let key_uid = self
            .api_uid
            .as_ref()
            .map(|s| s.expose())
            .ok_or(ClientError::NoCredentials)?;
        let (signature, timestamp) = self.sign(payload)?;
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(
            crate::exchange::headers::API_KEY,
            HeaderValue::from_str(key_uid).map_err(ClientError::InvalidApiUid)?,
        );
        headers.insert(crate::exchange::headers::TIMESTAMP, HeaderValue::from_str(&timestamp)?);
        headers.insert(
            crate::exchange::headers::RECV_WINDOW,
            HeaderValue::from_str(&self.recv_window)?,
        );
        headers.insert(crate::exchange::headers::SIGN, HeaderValue::from_str(&signature)?);
        Ok(headers)
    }

    async fn process_response<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, ClientError> {
        let status = response.status();
        debug!(status = status.as_u16(), "Received API response");
        let body = response.text().await.map_err(ClientError::from)?;
        if !status.is_success() {
            if let Ok(api_err) = serde_json::from_str::<ApiError>(&body) {
                return Err(ClientError::Api {
                    status: Some(status.as_u16()),
                    code: api_err.error.code,
                    message: api_err.error.message,
                });
            }
            return Err(ClientError::Api {
                status: Some(status.as_u16()),
                code: format!("HTTP {}", status.as_u16()),
                message: body,
            });
        }
        match serde_json::from_str::<T>(&body) {
            Ok(result) => Ok(result),
            Err(parse_err) => {
                if let Ok(api_err) = serde_json::from_str::<ApiError>(&body) {
                    return Err(ClientError::Api {
                        status: None,
                        code: api_err.error.code,
                        message: api_err.error.message,
                    });
                }
                Err(ClientError::Json(parse_err))
            }
        }
    }

    pub fn is_retryable(err: &ClientError) -> bool {
        match err {
            ClientError::Http { source: e, .. } => e.is_connect() || e.is_timeout() || e.is_request(),
            ClientError::Api { code, .. } => code.starts_with("HTTP 5") || code == "HTTP 429",
            _ => false,
        }
    }

    /// Monotonic request correlation id: `<counter-hex>_<millis-hex>`.
    /// Short, unique per process, and cheap.
    fn next_correlation_id() -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        format!("{n:x}_{t:x}")
    }

    /// Append correlation/attempts context to a terminal error's message
    ///. Message-only enrichment: variant structure, `code` and
    /// `is_retryable` classification are preserved so downstream mapping
    /// (M11 `type`/`code`, retry classification) is unaffected.
    fn annotate_terminal(err: ClientError, attempts: u32, correlation_id: &str) -> ClientError {
        let suffix = format!(" [req {correlation_id}, {attempts} attempt(s)]");
        match err {
            ClientError::Api { status, code, message } => ClientError::Api {
                status,
                code,
                message: format!("{message}{suffix}"),
            },
            ClientError::Internal(message) => ClientError::Internal(format!("{message}{suffix}")),
            // Terminal transport failures carry the same suffix as Api
            // errors. Display-only: the structured
            // is_connect/is_timeout/status fields ride on `source`,
            // untouched. Json/config variants stay plain (local failures —
            // no upstream round-trip to correlate).
            ClientError::Http { source, context } => ClientError::Http {
                source,
                context: format!("{context}{suffix}"),
            },
            other => other,
        }
    }

    async fn retry<F, Fut, T>(f: F) -> Result<T, ClientError>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T, ClientError>>,
    {
        let max = max_retries();
        let correlation_id = Self::next_correlation_id();
        let mut last_err = None;
        for attempt in 0..=max {
            match f().await {
                Ok(v) => return Ok(v),
                Err(e) => {
                    if !Self::is_retryable(&e) || attempt == max {
                        let attempts = attempt + 1;
                        tracing::warn!(correlation_id, attempts, "Request failed: {e}");
                        return Err(Self::annotate_terminal(e, attempts, &correlation_id));
                    }
                    // Exponent clamped via retry_backoff (≤ 16 s per sleep):
                    // pow is safe AND a deep EXCHANGE_MAX_RETRIES run stays
                    // inside human-scale latency (see MAX_BACKOFF_EXPONENT).
                    let delay = retry_backoff(attempt);
                    warn!(
                        correlation_id,
                        attempt,
                        delay_ms = delay.as_millis(),
                        "Retrying transient error: {e}"
                    );
                    tokio::time::sleep(delay).await;
                    last_err = Some(e);
                }
            }
        }
        Err(last_err
            .unwrap_or_else(|| ClientError::api("retry.exhausted", "Retry limit exhausted with no recorded error")))
    }

    pub async fn public_get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, ClientError> {
        let url = Arc::new(format!("{}{}", self.base_url, path));
        debug!(method = "GET", path, "Sending public request");
        let q: Arc<Vec<(&str, &str)>> = Arc::new(query.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect());
        let http = Arc::new(self.http.clone());
        Self::retry(|| {
            let http = Arc::clone(&http);
            let url = Arc::clone(&url);
            let q = Arc::clone(&q);
            async move {
                let start = Instant::now();
                let response = http
                    .get(url.as_str())
                    .query(q.as_slice())
                    .header(ACCEPT, "application/json")
                    .send()
                    .await?;
                let elapsed = start.elapsed();
                debug!(
                    method = "GET",
                    path,
                    elapsed_ms = elapsed.as_millis() as u64,
                    status = response.status().as_u16(),
                    "Request completed"
                );
                Self::process_response(response).await
            }
        })
        .await
    }

    pub async fn private_get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, ClientError> {
        if !self.has_credentials() {
            return Err(ClientError::NoCredentials);
        }
        let url = Arc::new(format!("{}{}", self.base_url, path));
        debug!(method = "GET", path, "Sending private request");
        let q: Arc<Vec<(&str, &str)>> = Arc::new(query.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect());
        let this = Arc::new(self.clone());
        Self::retry(move || {
            let this = Arc::clone(&this);
            let url = Arc::clone(&url);
            let q = Arc::clone(&q);
            async move {
                let start = Instant::now();
                let query_string = url_encode_params(
                    &q.iter()
                        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                        .collect::<Vec<_>>(),
                );
                let headers = this.auth_headers(&query_string)?;
                let response = this
                    .http
                    .get(url.as_str())
                    .query(q.as_slice())
                    .headers(headers)
                    .send()
                    .await?;
                let elapsed = start.elapsed();
                debug!(
                    method = "GET",
                    path,
                    elapsed_ms = elapsed.as_millis() as u64,
                    status = response.status().as_u16(),
                    "Request completed"
                );
                Self::process_response(response).await
            }
        })
        .await
    }

    pub async fn private_post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &[(String, String)],
    ) -> Result<T, ClientError> {
        if !self.has_credentials() {
            return Err(ClientError::NoCredentials);
        }
        let body_string = url_encode_params(body);
        debug!(method = "POST", path, "Sending private POST request");
        let headers = self.auth_headers(&body_string)?;
        let b: Vec<(&str, &str)> = body.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let url = format!("{}{}", self.base_url, path);
        let start = Instant::now();
        let response = self.http.post(&url).headers(headers).form(&b).send().await?;
        let elapsed = start.elapsed();
        debug!(
            method = "POST",
            path,
            elapsed_ms = elapsed.as_millis() as u64,
            status = response.status().as_u16(),
            "Request completed"
        );
        Self::process_response(response).await
    }

    pub async fn private_post_with_retry<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &[(String, String)],
    ) -> Result<T, ClientError> {
        if !self.has_credentials() {
            return Err(ClientError::NoCredentials);
        }
        let body_string = Arc::new(url_encode_params(body));
        let url = Arc::new(format!("{}{}", self.base_url, path));
        debug!(method = "POST", path, "Sending idempotent POST request (with retry)");
        let b: Arc<Vec<(&str, &str)>> = Arc::new(body.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect());
        let this = Arc::new(self.clone());
        Self::retry(move || {
            let this = Arc::clone(&this);
            let url = Arc::clone(&url);
            let body_string = Arc::clone(&body_string);
            let b = Arc::clone(&b);
            async move {
                let start = Instant::now();
                let headers = this.auth_headers(&body_string)?;
                let response = this
                    .http
                    .post(url.as_str())
                    .headers(headers)
                    .form(b.as_slice())
                    .send()
                    .await?;
                let elapsed = start.elapsed();
                debug!(
                    method = "POST",
                    path,
                    elapsed_ms = elapsed.as_millis() as u64,
                    status = response.status().as_u16(),
                    "Request completed"
                );
                Self::process_response(response).await
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 32 bytes — the minimum HMAC key length enforced by `new_hmac`.
    const LONG_SECRET: &str = "0123456789abcdef0123456789abcdef";

    // ── recv_window resolution ────────────────────────────

    #[test]
    fn recv_window_missing_falls_back_to_default() {
        assert_eq!(resolve_recv_window(None), DEFAULT_RECV_WINDOW);
    }

    #[test]
    fn recv_window_valid_values_are_kept() {
        assert_eq!(resolve_recv_window(Some("1000")), "1000");
        assert_eq!(resolve_recv_window(Some("5000")), "5000");
        assert_eq!(resolve_recv_window(Some("600000")), "600000");
    }

    #[test]
    fn recv_window_out_of_range_falls_back_to_default() {
        assert_eq!(resolve_recv_window(Some("999")), DEFAULT_RECV_WINDOW);
        assert_eq!(resolve_recv_window(Some("600001")), DEFAULT_RECV_WINDOW);
    }

    #[test]
    fn recv_window_non_numeric_falls_back_to_default() {
        assert_eq!(resolve_recv_window(Some("10000O")), DEFAULT_RECV_WINDOW);
        assert_eq!(resolve_recv_window(Some("")), DEFAULT_RECV_WINDOW);
    }

    // ── credentialed vs. signable ────────────────────────

    #[test]
    fn sign_succeeds_with_32_byte_secret() {
        let client = TokenSpotClient::with_credentials("key-uid".to_string(), LONG_SECRET.to_string());
        let (signature, timestamp) = client
            .sign("symbol=btcusd")
            .expect("sign must succeed with a 32-byte secret");
        assert_eq!(signature.len(), 64, "HMAC-SHA256 signature is 64 hex chars");
        assert!(!timestamp.is_empty());
    }

    #[test]
    fn sign_fails_cleanly_with_short_secret() {
        let client = TokenSpotClient::with_credentials("key-uid".to_string(), "short".to_string());
        let err = client
            .sign("payload")
            .expect_err("sign must fail with a <32-byte secret");
        assert!(
            err.to_string().contains("Secret key too short"),
            "expected key-length error, got: {err}"
        );
    }

    #[test]
    fn sign_rejects_secret_one_byte_below_entropy_floor() {
        // 31 bytes — the exact boundary: new_hmac requires ≥32 (256-bit HMAC floor).
        let client =
            TokenSpotClient::with_credentials("key-uid".to_string(), "0123456789abcdef0123456789abcde".to_string());
        let err = client
            .sign("payload")
            .expect_err("a 31-byte secret must fail the entropy floor");
        assert!(err.to_string().contains("Secret key too short"), "got: {err}");
    }

    // ── Backoff exponent clamp (pure fn, no real sleeping) ───────────

    #[test]
    fn backoff_follows_powers_of_two_up_to_the_clamp() {
        assert_eq!(retry_backoff(0), Duration::from_millis(500));
        assert_eq!(retry_backoff(1), Duration::from_secs(1));
        assert_eq!(retry_backoff(4), Duration::from_secs(8));
        assert_eq!(retry_backoff(5), Duration::from_secs(16));
    }

    #[test]
    fn backoff_clamps_at_16s_beyond_the_exponent_cap() {
        // attempt 9 is the deepest reachable round at EXCHANGE_MAX_RETRIES=10
        // — unclamped it would sleep 256 s; the cap holds every deeper round
        // at 16 s (u32::MAX proves no overflow path can exceed it either).
        for attempt in [6u32, 9, 10, u32::MAX] {
            assert_eq!(retry_backoff(attempt), Duration::from_secs(16), "attempt {attempt}");
        }
    }

    // ── correlation id + attempt count in terminal errors ─────────────

    #[tokio::test]
    async fn non_retryable_terminal_error_annotated_with_one_attempt() {
        let err = TokenSpotClient::retry(|| async { Err::<(), _>(ClientError::api("HTTP 400", "bad request")) })
            .await
            .expect_err("must fail");
        let ClientError::Api { code, .. } = &err else {
            panic!("variant structure must be preserved, got: {err}")
        };
        assert_eq!(code, "HTTP 400", "code must survive annotation");
        let msg = err.to_string();
        assert!(msg.contains(" [req "), "correlation id missing: {msg}");
        assert!(msg.contains("1 attempt(s)"), "expected single attempt: {msg}");
    }

    #[tokio::test]
    async fn exhausted_retries_annotate_final_attempt_count() {
        // Default EXCHANGE_MAX_RETRIES=2 → 1 initial + 2 retries = 3 attempts.
        let err = TokenSpotClient::retry(|| async { Err::<(), _>(ClientError::api("HTTP 500", "server error")) })
            .await
            .expect_err("must fail");
        let msg = err.to_string();
        assert!(msg.contains("3 attempt(s)"), "expected 3 attempts: {msg}");
        assert!(msg.contains(" [req "), "correlation id missing: {msg}");
    }

    // ── Terminal TRANSPORT failures must carry the same [req/attempts]
    // suffix the Api path has. Display-level enrichment only — the structured
    // http_error fields (is_connect/is_timeout/status) ride on `source`,
    // untouched. ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn exhausted_retries_annotate_http_transport_terminal_error() {
        // Loopback port 1 refuses instantly on every platform (the e2e
        // trick): a genuine retryable reqwest error, no mock needed.
        // 1 initial + 2 retries (default max) = 3 attempts; the sleeps are
        // bounded by the exponent clamp.
        let err = TokenSpotClient::retry(|| async {
            Err::<(), ClientError>(
                reqwest::Client::new()
                    .get("http://127.0.0.1:1/")
                    .send()
                    .await
                    .expect_err("loopback :1 must refuse")
                    .into(),
            )
        })
        .await
        .expect_err("must fail");
        let ClientError::Http { .. } = &err else {
            panic!("variant must stay Http (structured type preserved), got: {err}")
        };
        let msg = err.to_string();
        assert!(msg.contains("HTTP request failed"), "prefix preserved: {msg}");
        assert!(msg.contains("3 attempt(s)"), "expected 3 attempts: {msg}");
        assert!(msg.contains(" [req "), "correlation id missing: {msg}");
    }

    #[test]
    fn correlation_ids_are_unique() {
        let a = TokenSpotClient::next_correlation_id();
        let b = TokenSpotClient::next_correlation_id();
        assert_ne!(a, b);
        assert!(a.contains('_'), "format is <counter>_<millis>: {a}");
    }
}
