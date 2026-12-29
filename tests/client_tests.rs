use single_tenant_crypto_exchange_mcp_server::client::{ClientError, TokenSpotClient};

mod credential_validation {
    use super::*;

    #[test]
    fn stores_valid_credentials() {
        let client = TokenSpotClient::with_credentials("my-api-uid".to_string(), "my-api-key-secret".to_string());
        assert!(client.has_credentials());
    }

    #[test]
    fn rejects_empty_uid() {
        let client = TokenSpotClient::with_credentials("".to_string(), "my-api-key-secret".to_string());
        assert!(!client.has_credentials());
    }

    #[test]
    fn rejects_empty_secret() {
        let client = TokenSpotClient::with_credentials("my-api-uid".to_string(), "".to_string());
        assert!(!client.has_credentials());
    }

    #[test]
    fn rejects_whitespace_uid() {
        let client = TokenSpotClient::with_credentials("my api uid".to_string(), "my-api-key-secret".to_string());
        assert!(!client.has_credentials());
    }

    #[test]
    fn rejects_whitespace_secret() {
        let client = TokenSpotClient::with_credentials("my-api-uid".to_string(), "my api key secret".to_string());
        assert!(!client.has_credentials());
    }

    #[test]
    fn rejects_control_chars() {
        let client = TokenSpotClient::with_credentials("my-api-uid\n".to_string(), "my-api-key-secret".to_string());
        assert!(!client.has_credentials());
    }
}

mod error_variants {
    use super::*;

    #[test]
    fn no_credentials_error_message() {
        let err = ClientError::NoCredentials;
        let msg = err.to_string();
        assert!(msg.contains("EXCHANGE_API_UID"));
        assert!(msg.contains("EXCHANGE_API_KEY_SECRET"));
    }

    #[test]
    fn api_error_message() {
        let err = ClientError::api("INVALID_PARAM", "Missing parameter");
        let msg = err.to_string();
        assert!(msg.contains("INVALID_PARAM"));
        assert!(msg.contains("Missing parameter"));
    }

    #[test]
    fn is_retryable_classifies_api_errors() {
        // 5xx and 429 are retryable
        assert!(TokenSpotClient::is_retryable(&ClientError::api(
            "HTTP 500",
            "Internal Server Error"
        )));
        assert!(TokenSpotClient::is_retryable(&ClientError::api(
            "HTTP 502",
            "Bad Gateway"
        )));
        assert!(TokenSpotClient::is_retryable(&ClientError::api(
            "HTTP 429",
            "Too Many Requests"
        )));
        // 4xx (not 429) are not retryable
        assert!(!TokenSpotClient::is_retryable(&ClientError::api(
            "HTTP 400",
            "Bad Request"
        )));
        assert!(!TokenSpotClient::is_retryable(&ClientError::api(
            "HTTP 401",
            "Unauthorized"
        )));
    }

    #[test]
    fn is_retryable_non_retryable_variants() {
        assert!(!TokenSpotClient::is_retryable(&ClientError::NoCredentials));
        assert!(!TokenSpotClient::is_retryable(&ClientError::Json(
            serde_json::from_str::<serde_json::Value>("{bad}").unwrap_err()
        )));
    }
}

mod url_encoding {
    #[test]
    fn handles_special_chars() {
        use single_tenant_crypto_exchange_mcp_server::client::url_encode_params;
        let params: Vec<(String, String)> = vec![
            ("currency".to_string(), "btc".to_string()),
            ("address".to_string(), "0xABC+DEF&GHI".to_string()),
        ];
        let encoded = url_encode_params(&params);
        assert!(
            encoded.contains("0xABC%2BDEF%26GHI"),
            "Expected URL-encoded special chars, got: {encoded}"
        );
    }
}
