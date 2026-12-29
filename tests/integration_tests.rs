use single_tenant_crypto_exchange_mcp_server::client::TokenSpotClient;
use single_tenant_crypto_exchange_mcp_server::mcp_tools::TokenSpotServer;

mod server_construction {
    use super::*;

    #[test]
    fn without_credentials() {
        let server = TokenSpotServer::new();
        let tools = TokenSpotServer::tool_router().list_all();
        assert!(
            !tools.is_empty(),
            "Server should have registered tools even without credentials"
        );
        drop(server);
    }

    #[test]
    fn from_components_servers_share_ws_state() {
        // HTTP-transport connections each get a server built from
        // ONE shared client + WS state. Mutations through one server's state
        // handle must be visible through another's (shared cache, not copies).
        let ws = single_tenant_crypto_exchange_mcp_server::ws::WsState::shared();
        let client = TokenSpotClient::with_credentials("test-api-key".into(), "test-api-secret".into());
        let server_a = TokenSpotServer::from_components(client.clone(), ws.clone());
        let server_b = TokenSpotServer::from_components(client, ws);
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            server_a.ws_state().add_subscription("btcusdt").await;
            let subs_b = server_b.ws_state().active_subscriptions().await;
            assert_eq!(
                subs_b,
                vec!["btcusdt".to_string()],
                "mutation via A must be visible via B"
            );
            assert_eq!(server_a.ws_state().active_subscriptions().await.len(), 1);
        });
    }

    #[test]
    fn with_credentials() {
        let client = TokenSpotClient::with_credentials("test-api-key".into(), "test-api-secret".into());
        assert!(client.has_credentials(), "Client should report having credentials");
        let server = TokenSpotServer::from_client(client);
        let tools = TokenSpotServer::tool_router().list_all();
        assert!(!tools.is_empty(), "Server should have registered tools");
        drop(server);
    }

    #[test]
    fn from_client() {
        // The gateway environment carries credentials permanently (vault
        // materialization) under the current EXCHANGE_* names or the legacy
        // TOKENSPOT_* aliases, so the no-env construction path strips every
        // credential-bearing name for its scope. SAFETY(env): credentials are
        // read at construction time (`TokenSpotClient::new`), not cached in a
        // OnceLock, and the siblings in this binary construct servers without
        // asserting credential state — no reader races the window; every var is
        // restored before asserting.
        let saved = [
            ("EXCHANGE_API_UID", std::env::var("EXCHANGE_API_UID").ok()),
            ("EXCHANGE_API_KEY_SECRET", std::env::var("EXCHANGE_API_KEY_SECRET").ok()),
            ("TOKENSPOT_API_KEY_UID", std::env::var("TOKENSPOT_API_KEY_UID").ok()),
            ("TOKENSPOT_API_KEY", std::env::var("TOKENSPOT_API_KEY").ok()),
            ("TOKENSPOT_API_SECRET", std::env::var("TOKENSPOT_API_SECRET").ok()),
        ];
        for (key, _) in &saved {
            unsafe { std::env::remove_var(key) }
        }
        let client = TokenSpotClient::new();
        for (key, value) in &saved {
            if let Some(value) = value {
                unsafe { std::env::set_var(key, value) }
            }
        }
        assert!(
            !client.has_credentials(),
            "Client without env vars should not have credentials"
        );
        let server = TokenSpotServer::from_client(client);
        let tools = TokenSpotServer::tool_router().list_all();
        assert!(!tools.is_empty(), "Server should have registered tools");
        drop(server);
    }
}

mod tool_router_tests {
    use super::*;

    #[test]
    fn lists_all_expected_tools() {
        let router = TokenSpotServer::tool_router();
        let tools = router.list_all();
        assert_eq!(
            tools.len(),
            40,
            "the roster is exactly pinned — update alongside any tool addition (README + CONTRIBUTING counts too)"
        );
    }

    #[test]
    fn names_follow_convention() {
        let router = TokenSpotServer::tool_router();
        let tools = router.list_all();
        for tool in tools {
            assert!(
                tool.name.starts_with("tokenspot_"),
                "Tool '{}' doesn't follow naming convention",
                tool.name
            );
        }
    }

    #[test]
    fn all_have_descriptions() {
        let router = TokenSpotServer::tool_router();
        let tools = router.list_all();
        for tool in tools {
            assert!(
                tool.description.is_some() && !tool.description.as_ref().unwrap().is_empty(),
                "Tool '{}' missing description",
                tool.name
            );
            // convention: every description carries a usage
            // Example — one-shot guidance for LLM callers. Enforced
            // mechanically so the style cannot drift on new tools.
            assert!(
                tool.description.as_ref().unwrap().contains("Example"),
                "Tool '{}' description lacks an Example line",
                tool.name
            );
        }
    }

    /// Masking disclosure tripwire: every tool whose output carries masked
    /// values MUST name the governing env var in its description, so a client
    /// LLM reading `tools/list` alone knows why values are abbreviated and
    /// how the operator restores full ones. A new masking tool that forgets
    /// the line fails here (same mechanical-enforcement style as the
    /// `Example:` check above).
    #[test]
    fn masking_tools_name_their_flag_in_descriptions() {
        let expected: &[(&str, &str)] = &[
            // EXCHANGE_MASK_ADDRESSES (addresses / txids / code strings)
            ("tokenspot_create_deposit_address", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_deposit_address", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_deposit_addresses", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_active_address", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_deposit_history", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_deposit_info", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_create_withdrawal", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_withdrawal_info", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_get_withdrawal_history", "EXCHANGE_MASK_ADDRESSES"),
            ("tokenspot_create_code", "EXCHANGE_MASK_CODES"),
            // EXCHANGE_MASK_PII (identity fields)
            ("tokenspot_get_account_info", "EXCHANGE_MASK_PII"),
            ("tokenspot_get_api_key_info", "EXCHANGE_MASK_PII"),
            ("tokenspot_deposit_code", "EXCHANGE_MASK_PII"),
            ("tokenspot_cancel_code", "EXCHANGE_MASK_PII"),
            ("tokenspot_get_code_details", "EXCHANGE_MASK_PII"),
            ("tokenspot_get_code_history", "EXCHANGE_MASK_PII"),
        ];
        let router = TokenSpotServer::tool_router();
        let tools = router.list_all();
        for (name, flag) in expected {
            let tool = tools
                .iter()
                .find(|t| t.name == *name)
                .unwrap_or_else(|| panic!("tool '{name}' must exist in the roster"));
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(
                description.contains(flag),
                "'{name}' masks output values but its description never names {flag} — \
                 the LLM cannot learn how to obtain full values"
            );
        }
    }
}

mod prompt_router_tests {
    use super::*;

    #[test]
    fn lists_expected_prompts() {
        let router = TokenSpotServer::prompt_router();
        let prompts = router.list_all();
        assert!(
            prompts.len() >= 6,
            "Expected at least 6 prompts (3 original + 3 safety), got {}",
            prompts.len()
        );
    }

    #[test]
    fn all_prompts_have_names() {
        let router = TokenSpotServer::prompt_router();
        let prompts = router.list_all();
        for prompt in prompts {
            assert!(!prompt.name.is_empty(), "Prompt missing name");
        }
    }

    #[test]
    fn trading_analysis_exists() {
        let router = TokenSpotServer::prompt_router();
        assert!(
            router.has_route("trading_analysis"),
            "Expected 'trading_analysis' prompt route"
        );
    }

    #[test]
    fn deposit_guide_exists() {
        let router = TokenSpotServer::prompt_router();
        assert!(
            router.has_route("deposit_guide"),
            "Expected 'deposit_guide' prompt route"
        );
    }

    #[test]
    fn portfolio_review_exists() {
        let router = TokenSpotServer::prompt_router();
        assert!(
            router.has_route("portfolio_review"),
            "Expected 'portfolio_review' prompt route"
        );
    }
}

mod enum_deserialization {
    #[test]
    fn deposit_status() {
        use single_tenant_crypto_exchange_mcp_server::types::DepositStatus;
        let s: DepositStatus = serde_json::from_str("\"submitted\"").unwrap();
        assert!(matches!(s, DepositStatus::Submitted));
    }

    #[test]
    fn withdrawal_status() {
        use single_tenant_crypto_exchange_mcp_server::types::WithdrawalStatus;
        let s: WithdrawalStatus = serde_json::from_str("\"succeed\"").unwrap();
        assert!(matches!(s, WithdrawalStatus::Succeed));
    }

    #[test]
    fn order_status_filter() {
        use single_tenant_crypto_exchange_mcp_server::types::OrderStatusFilter;
        let f: OrderStatusFilter = serde_json::from_str("\"partially filled\"").unwrap();
        assert!(matches!(f, OrderStatusFilter::PartiallyFilled));
    }

    #[test]
    fn order_status_filter_display() {
        use single_tenant_crypto_exchange_mcp_server::types::OrderStatusFilter;
        assert_eq!(OrderStatusFilter::New.to_string(), "new");
        assert_eq!(OrderStatusFilter::Canceled.to_string(), "canceled");
        assert_eq!(OrderStatusFilter::Filled.to_string(), "filled");
        assert_eq!(OrderStatusFilter::PartiallyFilled.to_string(), "partially filled");
    }
}
