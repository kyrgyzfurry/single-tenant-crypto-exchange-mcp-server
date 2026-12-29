use single_tenant_crypto_exchange_mcp_server::types::*;

// ── HTML instead of JSON ─────────────────────────────────────

#[test]
fn deserialize_html_response_as_api_error() {
    let html = "<html><body><h1>502 Bad Gateway</h1></body></html>";
    let result = serde_json::from_str::<ApiError>(html);
    assert!(result.is_err(), "HTML should not parse as ApiError");
}

#[test]
fn deserialize_html_response_as_market() {
    let html = "<html>error</html>";
    let result = serde_json::from_str::<Market>(html);
    assert!(result.is_err());
}

// ── Unexpected JSON structure ────────────────────────────────

#[test]
fn deserialize_empty_json_object_as_balance() {
    let result = serde_json::from_str::<Balance>("{}");
    assert!(
        result.is_err(),
        "Empty object missing 'currency' and 'balance' should fail"
    );
}

#[test]
fn deserialize_json_number_where_string_expected() {
    // "balance" is String, but API returns a number
    let json = r#"{"currency":"btc","balance":1.5}"#;
    let result = serde_json::from_str::<Balance>(json);
    assert!(result.is_err(), "Number where string expected should fail");
}

#[test]
fn deserialize_json_string_where_number_expected() {
    // Kline fields are numbers, but what if API returns strings?
    let json = r#"{"close":"not_a_number","high":"also_text","low":1.0,"open":1.0,"time":1,"volume":1}"#;
    let result = serde_json::from_str::<Kline>(json);
    assert!(result.is_err());
}

// ── Extremely large / deeply nested JSON ─────────────────────

#[test]
fn deserialize_deeply_nested_json_as_balance() {
    let deep = serde_json::json!({
        "currency": "btc",
        "balance": {"nested": {"deeply": {"value": 1.0}}}
    });
    let result = serde_json::from_str::<Balance>(&deep.to_string());
    assert!(result.is_err(), "Nested object where string expected should fail");
}

#[test]
fn deserialize_array_where_object_expected() {
    let result = serde_json::from_str::<Balance>("[1, 2, 3]");
    assert!(result.is_err());
}

// ── Edge case: valid JSON with extra unknown keys (should work with serde) ──

#[test]
fn deserialize_balance_with_extra_unknown_fields() {
    let json = r#"{"currency":"btc","balance":"1.5","extra_field":"should_be_ignored","another":123}"#;
    let result = serde_json::from_str::<Balance>(json);
    assert!(result.is_ok(), "Extra fields should be ignored for response structs");
    let bal = result.unwrap();
    assert_eq!(bal.currency, "btc");
    assert_eq!(bal.balance, "1.5");
}
