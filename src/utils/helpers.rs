use rmcp::ErrorData as McpError;

pub(crate) fn build_query(mut params: Vec<(String, String)>) -> Vec<(String, String)> {
    params.retain(|(k, v)| {
        if v.is_empty() {
            tracing::trace!(param = %k, "Skipping empty query parameter");
            false
        } else {
            true
        }
    });
    params
}

pub(crate) fn json_pretty<T: serde::Serialize>(value: &T) -> Result<String, McpError> {
    serde_json::to_string_pretty(value)
        .map_err(|e| McpError::internal_error(format!("Failed to serialize resource content: {e}"), None))
}

pub(crate) fn query_param(key: &str, value: &Option<String>) -> (String, String) {
    (key.to_string(), value.as_deref().unwrap_or_default().to_string())
}

pub(crate) fn query_param_i64(key: &str, value: &Option<i64>) -> (String, String) {
    (key.to_string(), value.map(|v| v.to_string()).unwrap_or_default())
}

pub(crate) fn query_param_val(key: &str, value: &str) -> (String, String) {
    (key.to_string(), value.to_string())
}

pub(crate) fn query_param_display<T: std::fmt::Display>(key: &str, value: &Option<T>) -> (String, String) {
    (
        key.to_string(),
        value.as_ref().map(|v| v.to_string()).unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_query_drops_empty_values_and_keeps_filled() {
        let q = build_query(vec![
            ("symbol".into(), "btcusdt".into()),
            ("id".into(), String::new()),
            ("limit".into(), "50".into()),
        ]);
        assert_eq!(
            q,
            vec![
                ("symbol".to_string(), "btcusdt".to_string()),
                ("limit".to_string(), "50".to_string()),
            ]
        );
    }

    #[test]
    fn query_param_none_becomes_empty_string() {
        assert_eq!(query_param("id", &None), ("id".to_string(), String::new()));
    }

    #[test]
    fn query_param_some_renders_value() {
        assert_eq!(
            query_param("id", &Some("4766".into())),
            ("id".to_string(), "4766".to_string())
        );
    }

    #[test]
    fn query_param_i64_renders_decimal_and_none_as_empty() {
        assert_eq!(query_param_i64("limit", &Some(100)), ("limit".into(), "100".into()));
        assert_eq!(query_param_i64("limit", &None), ("limit".into(), String::new()));
    }

    #[test]
    fn query_param_val_renders_verbatim() {
        assert_eq!(
            query_param_val("symbol", "btc usdt"),
            ("symbol".into(), "btc usdt".into())
        );
    }

    #[test]
    fn query_param_display_renders_to_string_and_none_as_empty() {
        assert_eq!(
            query_param_display("side", &Some(crate::types::OrderSide::Sell)),
            ("side".to_string(), "sell".to_string())
        );
        assert_eq!(
            query_param_display::<crate::types::OrderSide>("side", &None),
            ("side".to_string(), String::new())
        );
    }

    #[test]
    fn json_pretty_serializes_value_indented() {
        let value = serde_json::json!({"b": 1, "a": "x"});
        let pretty = json_pretty(&value).expect("serde_json::Value always serializes");
        assert!(pretty.contains('\n'), "pretty-printed, not compact: {pretty}");
        assert!(pretty.contains("\"a\""));
    }
}
