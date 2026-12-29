//! Bearer-token guard for the HTTP transport (the minimum auth tier).
//!
//! The spec's Streamable HTTP Security Considerations say servers SHOULD
//! implement authentication. This is the **minimum tier**: a single shared-secret bearer token,
//! `EXCHANGE_HTTP_TOKEN`, enforced on every HTTP request. The full OAuth
//! 2.1 resource-server tier (RFC 8707 audience validation, off-the-shelf
//! token validation per the spec tutorial's own advice) remains
//! trigger-gated for multi-user deployments.
//!
//! Policy (see CONTRIBUTING → Security architecture):
//! - Token **set** → every request requires `Authorization: Bearer <token>`;
//!   failure = 401 + `WWW-Authenticate: Bearer`.
//! - Token **unset** + loopback bind → serves unauthenticated (the single-user
//!   default; all existing behavior preserved).
//! - Token **unset** + non-loopback bind → **hard startup refusal** — a
//!   non-loopback server holding live exchange credentials with no auth is
//!   exactly the exposure this guard exists to close.
//!
//! Ordering: auth runs OUTERMOST (structural: rmcp's Origin/Host checks are
//! INSIDE the StreamableHttpService tower service). 401 beats 403 — matching
//! HTTP convention (authenticate before authorize).

use bytes::Bytes;
use http::{Request, Response, StatusCode, header};
use http_body_util::{BodyExt as _, Full, combinators::BoxBody};
use sha2::{Digest as _, Sha256};
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use tower::Service as TowerService;

use crate::exchange::env_names;

// ── Token digest ──────────────────────────────────────────────────────────────

/// Pre-computed SHA-256 digest of the expected bearer token.
///
/// Compared via digest equality (D2 decision): the attacker-visible comparison
/// surface is the fixed-length DIGEST, not the token — digest-prefix timing
/// is cryptographically meaningless without inverting SHA-256. The only
/// leaked signal is the token's LENGTH (via SHA-256 runtime), mitigated by
/// the ≥32-byte minimum. Zero new supply-chain surface: `sha2` is already a
/// direct prod dep (HMAC signing).
#[derive(Clone)]
pub(crate) struct BearerToken {
    digest: [u8; 32],
}

impl BearerToken {
    pub(crate) fn new(token: &str) -> Self {
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        Self { digest }
    }

    fn matches(&self, candidate: &str) -> bool {
        let candidate_digest: [u8; 32] = Sha256::digest(candidate.as_bytes()).into();
        candidate_digest == self.digest
    }
}

// ── 401 response ──────────────────────────────────────────────────────────────

type GuardedBody = BoxBody<Bytes, Infallible>;

/// 401 + `WWW-Authenticate: Bearer` — the spec's authorization error shape
/// (resource_metadata omitted: that's OAuth-tier). Body is a JSON-RPC error
/// with no id, per the spec's "response body MAY comprise a JSON-RPC error
/// response that has no id" (stated for 403, same shape here).
fn unauthorized_response() -> Response<GuardedBody> {
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .header(header::WWW_AUTHENTICATE, "Bearer")
        .body(Full::new(Bytes::from_static(
            b"{\"jsonrpc\":\"2.0\",\"error\":{\"code\":-32001,\"message\":\"Unauthorized: bearer token required\"}}",
        )).boxed())
        .expect("static 401 response always builds")
}

// ── Tower middleware ──────────────────────────────────────────────────────────

/// Bearer-token guard wrapping the rmcp `StreamableHttpService` (or any
/// tower service with `Response = Response<BoxBody<Bytes, Infallible>>`).
///
/// Wraps OUTERMOST — before `TowerToHyperService` — so the 401 fires before
/// rmcp's inner Origin/Host validation. A single concrete type (pass-through
/// when `token: None`) avoids match-arm type mismatches at the
/// `TowerToHyperService` boundary.
#[derive(Clone)]
pub(crate) struct BearerAuthGuard<S> {
    inner: S,
    /// `None` = auth disabled (loopback single-user mode); `Some` = enforce.
    token: Option<BearerToken>,
}

impl<S> BearerAuthGuard<S> {
    pub(crate) fn new(inner: S, token: Option<&str>) -> Self {
        Self {
            inner,
            token: token.map(BearerToken::new),
        }
    }
}

impl<S, B> TowerService<Request<B>> for BearerAuthGuard<S>
where
    S: TowerService<Request<B>, Response = Response<GuardedBody>, Error = Infallible> + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = Response<GuardedBody>;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request<B>) -> Self::Future {
        // Pass-through when auth is disabled (loopback single-user mode).
        let Some(expected) = &self.token else {
            return Box::pin(self.inner.call(req));
        };

        let auth_header = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());

        let is_valid =
            auth_header.is_some_and(|h| h.strip_prefix("Bearer ").is_some_and(|token| expected.matches(token)));

        if is_valid {
            Box::pin(self.inner.call(req))
        } else {
            Box::pin(async { Ok(unauthorized_response()) })
        }
    }
}

// ── Token resolution ──────────────────────────────────────────────────────────

/// Resolve the optional bearer token from `EXCHANGE_HTTP_TOKEN`.
///
/// * **Unset** → `Ok(None)` — no auth required (loopback-only serving).
/// * **Set, ≥32 bytes** → `Ok(Some(token))` — SHA-256 guard active.
/// * **Set, <32 bytes** → `Err` — minimum entropy floor (256 bits, matching
///   the HMAC secret policy). A short token is a misconfiguration, not a
///   degraded mode; fail loud at startup.
/// * **Empty/whitespace** → `Err` — no silent disable.
///
/// Pure function for testability; read once at startup.
pub(crate) fn resolve_http_token(raw: Option<&str>) -> Result<Option<String>, String> {
    const MIN_TOKEN_LEN: usize = 32;
    match raw.map(str::trim) {
        None => Ok(None),
        Some("") => Err(format!(
            "{} is empty. Set a real token (≥32 bytes, e.g. a hex-encoded \
             256-bit random value) or unset the variable to serve loopback-only without auth.",
            env_names::HTTP_TOKEN
        )),
        Some(token) if token.len() < MIN_TOKEN_LEN => Err(format!(
            "{} is {len} bytes — minimum {MIN_TOKEN_LEN} bytes (256 bits) \
             required. Generate one with: openssl rand -hex 32",
            env_names::HTTP_TOKEN,
            len = token.len(),
        )),
        Some(token) => Ok(Some(token.to_string())),
    }
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_unset_means_no_auth() {
        assert!(resolve_http_token(None).unwrap().is_none());
    }

    #[test]
    fn token_valid_32_bytes_is_accepted() {
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(resolve_http_token(Some(token)).unwrap(), Some(token.to_string()));
    }

    #[test]
    fn token_too_short_is_rejected_with_generation_hint() {
        let err = resolve_http_token(Some("short")).unwrap_err();
        assert!(err.contains("32 bytes"), "must state the floor: {err}");
        assert!(err.contains("openssl"), "must hint generation: {err}");
    }

    #[test]
    fn token_empty_is_rejected() {
        for empty in ["", "   "] {
            assert!(resolve_http_token(Some(empty)).is_err());
        }
    }

    #[test]
    fn bearer_token_matches_exact_string() {
        let token = BearerToken::new("0123456789abcdef0123456789abcdef");
        assert!(token.matches("0123456789abcdef0123456789abcdef"));
    }

    #[test]
    fn bearer_token_rejects_wrong_string() {
        let token = BearerToken::new("0123456789abcdef0123456789abcdef");
        assert!(!token.matches("fedcba9876543210fedcba9876543210"));
        assert!(!token.matches(""));
        assert!(!token.matches("0123456789abcdef0123456789abcde"));
    }

    #[test]
    fn bearer_token_digest_is_deterministic() {
        let a = BearerToken::new("same-token");
        let b = BearerToken::new("same-token");
        assert_eq!(a.digest, b.digest);
    }
}
