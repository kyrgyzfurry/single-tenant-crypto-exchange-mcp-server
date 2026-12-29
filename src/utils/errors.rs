use crate::client::ClientError;
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, ContentBlock};

/// Categorize a [`ClientError`] for structured error payloads.
/// Returns the machine-readable `type` and, when available, the API/HTTP code.
fn categorize(e: &ClientError) -> (&'static str, Option<String>) {
    match e {
        ClientError::NoCredentials => ("auth_required", None),
        ClientError::InvalidApiUid(_) | ClientError::InvalidHeader(_) => ("config_error", None),
        ClientError::Api { code, .. } => ("api_error", Some(code.clone())),
        ClientError::Http { .. } => ("http_error", None),
        ClientError::Json(_) => ("parse_error", None),
        ClientError::Internal(_) => ("internal_error", None),
    }
}

/// Build an **in-band tool execution error**: a successful
/// `CallToolResult` carrying `isError: true` whose content explains the
/// failure to the LLM, so it can read the message and self-correct
/// ("insufficient balance", "rate limited", "timeout after 2 attempts").
/// Contrast protocol errors (`Err(McpError)`), which MCP clients render
/// opaquely — the model never sees the message.
pub(crate) fn tool_execution_error(e: &ClientError) -> CallToolResult {
    let (kind, code) = categorize(e);
    let mut structured = serde_json::Map::new();
    structured.insert("isError".to_string(), serde_json::Value::Bool(true));
    structured.insert("type".to_string(), serde_json::Value::String(kind.to_string()));
    if let Some(code) = code {
        structured.insert("code".to_string(), serde_json::Value::String(code));
    }

    // `structured_error` sets `isError: true` and carries the JSON object;
    // replace its default text content with a human/LLM-readable summary.
    let mut result = CallToolResult::structured_error(serde_json::Value::Object(structured));
    result.content = vec![ContentBlock::text(format!("Tool execution failed ({kind}): {e}"))];
    result
}

impl From<ClientError> for McpError {
    fn from(e: ClientError) -> Self {
        match &e {
            ClientError::NoCredentials => {
                tracing::warn!("API call attempted without credentials");
                McpError::invalid_params(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "auth_required",
                        "hint": format!("Set {} and {} environment variables", crate::exchange::env_names::API_UID, crate::exchange::env_names::API_KEY_SECRET)
                    })),
                )
            }
            ClientError::InvalidApiUid(_) | ClientError::InvalidHeader(_) => {
                tracing::warn!(error = %e, "Invalid API UID or header configuration");
                McpError::internal_error(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "config_error",
                        "hint": "API UID contains invalid characters for HTTP headers"
                    })),
                )
            }
            ClientError::Api { code, message, .. } => {
                tracing::warn!(code, message, "TokenSpot API error");
                McpError::internal_error(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "api_error",
                        "code": code,
                        "message": message,
                    })),
                )
            }
            ClientError::Http { source, .. } => {
                tracing::warn!(
                    status = ?source.status(),
                    is_timeout = source.is_timeout(),
                    is_connect = source.is_connect(),
                    "HTTP error"
                );
                McpError::internal_error(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "http_error",
                        "is_timeout": source.is_timeout(),
                        "is_connect": source.is_connect(),
                        "status": source.status().map(|s| s.as_u16()),
                    })),
                )
            }
            ClientError::Internal(msg) => {
                tracing::error!(error = msg, "Internal system error");
                McpError::internal_error(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "internal_error",
                        "detail": msg,
                    })),
                )
            }
            ClientError::Json(_source) => {
                tracing::warn!(error = %e, "JSON parse error from API response");
                McpError::internal_error(
                    e.to_string(),
                    Some(serde_json::json!({
                        "type": "parse_error",
                        "hint": "API returned unexpected response format"
                    })),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── in-band tool execution errors ────────────────────

    #[test]
    fn api_error_maps_to_in_band_result() {
        let r = tool_execution_error(&ClientError::api("create.order.error", "insufficient balance"));
        assert_eq!(r.is_error, Some(true), "must carry isError: true");
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("api_error"));
        assert_eq!(sc.get("code").and_then(|v| v.as_str()), Some("create.order.error"));
    }

    #[test]
    fn no_credentials_maps_to_auth_required() {
        let r = tool_execution_error(&ClientError::NoCredentials);
        assert_eq!(r.is_error, Some(true));
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("auth_required"));
    }

    #[test]
    fn internal_error_maps_without_code() {
        let r = tool_execution_error(&ClientError::Internal("boom".into()));
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("internal_error"));
        assert!(sc.get("code").is_none(), "no code for non-API errors");
    }

    #[test]
    fn in_band_errors_explain_themselves_in_content() {
        let r = tool_execution_error(&ClientError::api("market.not.available", "Market unavailable"));
        let text = serde_json::to_string(&r.content).expect("content serializable");
        assert!(
            text.contains("market.not.available"),
            "content must include the API code for LLM self-correction: {text}"
        );
    }

    // ── From<ClientError> arms — the protocol-error mapping (coverage Phase 1) ──

    use rmcp::model::ErrorCode;

    #[test]
    fn from_internal_maps_internal_error_with_detail() {
        let e = McpError::from(ClientError::Internal("boom".into()));
        assert_eq!(e.code.0, ErrorCode::INTERNAL_ERROR.0);
        let data = e.data.expect("structured data present");
        assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("internal_error"));
        assert_eq!(data.get("detail").and_then(|v| v.as_str()), Some("boom"));
    }

    #[test]
    fn from_json_maps_parse_error_with_hint() {
        let serde_err = serde_json::from_str::<serde_json::Value>("{bad").expect_err("malformed JSON must fail");
        let e = McpError::from(ClientError::Json(serde_err));
        assert_eq!(e.code.0, ErrorCode::INTERNAL_ERROR.0);
        let data = e.data.expect("structured data present");
        assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("parse_error"));
    }

    #[test]
    fn from_invalid_api_uid_maps_config_error() {
        let hdr_err = "bad\nkey"
            .parse::<reqwest::header::HeaderValue>()
            .expect_err("control chars are header-hostile");
        let e = McpError::from(ClientError::InvalidApiUid(hdr_err));
        let data = e.data.expect("structured data present");
        assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("config_error"));
    }

    #[test]
    fn from_invalid_header_maps_config_error() {
        let hdr_err = "bad\nvalue"
            .parse::<reqwest::header::HeaderValue>()
            .expect_err("control chars are header-hostile");
        let e = McpError::from(ClientError::InvalidHeader(hdr_err));
        let data = e.data.expect("structured data present");
        assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("config_error"));
    }

    // The Http arm needs a genuine reqwest::Error: loopback port 1 refuses
    // instantly on every platform — no network dependency, no mock needed.
    #[tokio::test]
    async fn from_http_maps_http_error_with_connect_flag() {
        let http_err = reqwest::Client::new()
            .get("http://127.0.0.1:1/")
            .send()
            .await
            .expect_err("loopback :1 must refuse");
        assert!(http_err.is_connect(), "expected a connect error, got: {http_err}");
        let e = McpError::from(ClientError::Http {
            source: http_err,
            context: String::new(),
        });
        assert_eq!(e.code.0, ErrorCode::INTERNAL_ERROR.0);
        let data = e.data.expect("structured data present");
        assert_eq!(data.get("type").and_then(|v| v.as_str()), Some("http_error"));
        assert_eq!(data.get("is_connect").and_then(|v| v.as_bool()), Some(true));
    }

    // ── the in-band categorize arms the protocol mapping
    // tests above never reach (parse/config/transport as TOOL results). ──

    #[test]
    fn tool_execution_error_categorizes_parse_and_config_failures() {
        let serde_err = serde_json::from_str::<serde_json::Value>("{bad").expect_err("malformed JSON");
        let r = tool_execution_error(&ClientError::Json(serde_err));
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("parse_error"));
        let hdr_err = "bad\nkey"
            .parse::<reqwest::header::HeaderValue>()
            .expect_err("control chars are header-hostile");
        let r = tool_execution_error(&ClientError::InvalidApiUid(hdr_err));
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("config_error"));
    }

    #[tokio::test]
    async fn tool_execution_error_categorizes_http_transport_failures() {
        let http_err = reqwest::Client::new()
            .get("http://127.0.0.1:1/")
            .send()
            .await
            .expect_err("loopback :1 must refuse");
        let r = tool_execution_error(&ClientError::Http {
            source: http_err,
            context: String::new(),
        });
        let sc = r.structured_content.expect("structured error metadata");
        assert_eq!(sc.get("type").and_then(|v| v.as_str()), Some("http_error"));
    }
}
