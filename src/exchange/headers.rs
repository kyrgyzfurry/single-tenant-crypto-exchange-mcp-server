//! The dialect's request-signing header family. Header names are wire truth — the
//! upstream authenticates by exactly these names (`auth_headers` in `client.rs`).

pub(crate) const API_KEY: &str = "TS-API-API-KEY";
pub(crate) const TIMESTAMP: &str = "TS-API-TIMESTAMP";
pub(crate) const RECV_WINDOW: &str = "TS-API-RECV-WINDOW";
pub(crate) const SIGN: &str = "TS-API-SIGN";
