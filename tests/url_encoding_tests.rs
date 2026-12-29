use single_tenant_crypto_exchange_mcp_server::url_encode_params;

#[test]
fn encodes_simple_key_value() {
    let params = vec![("currency".to_string(), "btc".to_string())];
    let encoded = url_encode_params(&params);
    assert_eq!(encoded, "currency=btc");
}

#[test]
fn encodes_special_chars_with_percent() {
    let params = vec![("address".to_string(), "0xABC+DEF&GHI".to_string())];
    let encoded = url_encode_params(&params);
    assert!(
        encoded.contains("0xABC%2BDEF%26GHI"),
        "Expected percent-encoded special chars, got: {encoded}"
    );
}

#[test]
fn encodes_space_as_percent20_or_plus() {
    let params = vec![("name".to_string(), "hello world".to_string())];
    let encoded = url_encode_params(&params);
    assert!(
        encoded.contains("hello+world") || encoded.contains("hello%20world"),
        "Expected space encoding, got: {encoded}"
    );
}

#[test]
fn multiple_params_joined_with_ampersand() {
    let params = vec![
        ("currency".to_string(), "btc".to_string()),
        ("chain".to_string(), "btc".to_string()),
    ];
    let encoded = url_encode_params(&params);
    assert!(encoded.contains("currency=btc"));
    assert!(encoded.contains("chain=btc"));
    assert!(encoded.contains("&"), "Multiple params must be joined with &");
}

#[test]
fn dangerous_chars_are_percent_encoded() {
    // serde_urlencoded correctly encodes newlines as %0A
    let params = vec![("key".to_string(), "value\nwith_newline".to_string())];
    let encoded = url_encode_params(&params);
    assert!(
        encoded.contains("%0A") || encoded.contains("%0a"),
        "Newline should be percent-encoded, got: {encoded}"
    );
    // Should NOT be empty — percent-encoding is the correct safe behavior
    assert!(!encoded.is_empty());
}

#[test]
fn hash_char_is_percent_encoded() {
    // serde_urlencoded correctly encodes # as %23
    let params = vec![("key".to_string(), "value#fragment".to_string())];
    let encoded = url_encode_params(&params);
    assert!(
        encoded.contains("%23"),
        "Hash char (#) should be percent-encoded, got: {encoded}"
    );
    assert!(!encoded.is_empty());
}

#[test]
fn null_byte_is_percent_encoded() {
    // serde_urlencoded correctly encodes \0 as %00
    let params = vec![("key".to_string(), "value\0null".to_string())];
    let encoded = url_encode_params(&params);
    assert!(
        encoded.contains("%00"),
        "Null byte should be percent-encoded, got: {encoded}"
    );
    assert!(!encoded.is_empty());
}

#[test]
fn safe_chars_encode_normally() {
    let params = vec![("symbol".to_string(), "btcusd".to_string())];
    let encoded = url_encode_params(&params);
    assert_eq!(encoded, "symbol=btcusd");
}

#[test]
fn empty_value() {
    let params = vec![("key".to_string(), "".to_string())];
    let encoded = url_encode_params(&params);
    assert_eq!(encoded, "key=");
}

#[test]
fn empty_key() {
    let params = vec![("".to_string(), "value".to_string())];
    let encoded = url_encode_params(&params);
    assert_eq!(encoded, "=value");
}
