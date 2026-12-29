use single_tenant_crypto_exchange_mcp_server::client::{ClientError, TokenSpotClient};

#[test]
fn is_retryable_5xx_is_true() {
    assert!(TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 500",
        "Internal Server Error"
    )));
    assert!(TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 502",
        "Bad Gateway"
    )));
    assert!(TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 503",
        "Service Unavailable"
    )));
}

#[test]
fn is_retryable_429_is_true() {
    assert!(TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 429",
        "Too Many Requests"
    )));
}

#[test]
fn is_retryable_4xx_non_429_is_false() {
    assert!(!TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 400",
        "Bad Request"
    )));
    assert!(!TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 401",
        "Unauthorized"
    )));
    assert!(!TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 403",
        "Forbidden"
    )));
    assert!(!TokenSpotClient::is_retryable(&ClientError::api(
        "HTTP 404",
        "Not Found"
    )));
}

#[test]
fn is_retryable_non_http_errors_are_false() {
    assert!(!TokenSpotClient::is_retryable(&ClientError::NoCredentials));
    assert!(!TokenSpotClient::is_retryable(&ClientError::Json(
        serde_json::from_str::<serde_json::Value>("not json").unwrap_err()
    )));
}

#[test]
fn client_error_display_is_human_readable() {
    let err = ClientError::api("params.error", "Missing required parameter");
    let msg = format!("{err}");
    assert!(msg.contains("params.error"));
    assert!(msg.contains("Missing required parameter"));
}

#[test]
fn no_credentials_error_mentions_env_vars() {
    let err = ClientError::NoCredentials;
    let msg = format!("{err}");
    assert!(msg.contains("EXCHANGE_API_UID"));
    assert!(msg.contains("EXCHANGE_API_KEY_SECRET"));
}

#[test]
fn client_error_display_covers_every_constructible_variant() {
    // Display-arm completion: every variant a caller can construct without a
    // live transport (Http requires a real reqwest transport error — its arm is a
    // one-line passthrough exercised by the mock-upstream retry suites instead).
    assert!(ClientError::NoCredentials.to_string().contains("EXCHANGE_API_UID"));

    let bad_header = "bad\nvalue"
        .parse::<reqwest::header::HeaderValue>()
        .expect_err("control chars are invalid header values");
    assert_eq!(
        ClientError::InvalidApiUid(bad_header).to_string(),
        "Invalid API UID format"
    );
    let bad_header2 = "bad\nvalue"
        .parse::<reqwest::header::HeaderValue>()
        .expect_err("same input, second construction");
    assert_eq!(
        ClientError::InvalidHeader(bad_header2).to_string(),
        "Invalid header value"
    );

    let api = ClientError::api("params.error", "Missing required parameter");
    assert_eq!(api.to_string(), "API error: params.error - Missing required parameter");

    let json = serde_json::from_str::<u32>("not-a-number").expect_err("always fails");
    assert!(ClientError::Json(json).to_string().starts_with("JSON parse error: "));

    assert_eq!(ClientError::Internal("boom".into()).to_string(), "Internal error: boom");
}
