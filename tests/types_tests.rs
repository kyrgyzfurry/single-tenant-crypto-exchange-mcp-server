use single_tenant_crypto_exchange_mcp_server::types::*;

// ============================================================
// OrderSide serialization / deserialization
// ============================================================

#[test]
fn order_side_serializes_as_buy_sell() {
    assert_eq!(serde_json::to_string(&OrderSide::Buy).unwrap(), "\"buy\"");
    assert_eq!(serde_json::to_string(&OrderSide::Sell).unwrap(), "\"sell\"");
}

#[test]
fn order_side_deserializes_buy_sell() {
    let buy: OrderSide = serde_json::from_str("\"buy\"").unwrap();
    assert!(matches!(buy, OrderSide::Buy));
    let sell: OrderSide = serde_json::from_str("\"sell\"").unwrap();
    assert!(matches!(sell, OrderSide::Sell));
}

#[test]
fn order_side_deserializes_bid_ask_aliases() {
    let buy: OrderSide = serde_json::from_str("\"bid\"").unwrap();
    assert!(matches!(buy, OrderSide::Buy));
    let sell: OrderSide = serde_json::from_str("\"ask\"").unwrap();
    assert!(matches!(sell, OrderSide::Sell));
}

#[test]
fn order_side_display() {
    assert_eq!(format!("{}", OrderSide::Buy), "buy");
    assert_eq!(format!("{}", OrderSide::Sell), "sell");
}

// ============================================================
// OrderType serialization
// ============================================================

#[test]
fn order_type_serializes_as_market_limit() {
    assert_eq!(serde_json::to_string(&OrderType::Market).unwrap(), "\"market\"");
    assert_eq!(serde_json::to_string(&OrderType::Limit).unwrap(), "\"limit\"");
}

#[test]
fn order_type_deserializes() {
    let market: OrderType = serde_json::from_str("\"market\"").unwrap();
    assert!(matches!(market, OrderType::Market));
    let limit: OrderType = serde_json::from_str("\"limit\"").unwrap();
    assert!(matches!(limit, OrderType::Limit));
}

#[test]
fn order_type_display() {
    assert_eq!(format!("{}", OrderType::Market), "market");
    assert_eq!(format!("{}", OrderType::Limit), "limit");
}

// ============================================================
// VolumeUnit serialization
// ============================================================

#[test]
fn volume_unit_serializes_as_base_quote() {
    assert_eq!(serde_json::to_string(&VolumeUnit::Base).unwrap(), "\"base\"");
    assert_eq!(serde_json::to_string(&VolumeUnit::Quote).unwrap(), "\"quote\"");
}

#[test]
fn volume_unit_deserializes() {
    let base: VolumeUnit = serde_json::from_str("\"base\"").unwrap();
    assert!(matches!(base, VolumeUnit::Base));
    let quote: VolumeUnit = serde_json::from_str("\"quote\"").unwrap();
    assert!(matches!(quote, VolumeUnit::Quote));
}

// ============================================================
// DepositStatus — all 9 variants (serde round-trip)
// ============================================================

#[test]
fn deposit_status_all_variants_serde_roundtrip() {
    let variants: Vec<(&str, DepositStatus)> = vec![
        ("\"submitted\"", DepositStatus::Submitted),
        ("\"rejected\"", DepositStatus::Rejected),
        ("\"accepted\"", DepositStatus::Accepted),
        ("\"suspected\"", DepositStatus::Suspected),
        ("\"fraudulent\"", DepositStatus::Fraudulent),
        ("\"processing\"", DepositStatus::Processing),
        ("\"pending\"", DepositStatus::Pending),
        ("\"canceled\"", DepositStatus::Canceled),
        ("\"review\"", DepositStatus::Review),
    ];
    for (json, expected) in &variants {
        let deserialized: DepositStatus = serde_json::from_str(json).unwrap();
        assert_eq!(deserialized, *expected, "Failed to deserialize {json}");
        let serialized = serde_json::to_string(expected).unwrap();
        assert_eq!(serialized, *json, "Failed to serialize {expected:?}");
    }
}

// ============================================================
// WithdrawalStatus — all 14 variants (serde round-trip)
// ============================================================

#[test]
fn withdrawal_status_all_variants_serde_roundtrip() {
    let variants: Vec<(&str, WithdrawalStatus)> = vec![
        ("\"prepared\"", WithdrawalStatus::Prepared),
        ("\"submitted\"", WithdrawalStatus::Submitted),
        ("\"rejected\"", WithdrawalStatus::Rejected),
        ("\"accepted\"", WithdrawalStatus::Accepted),
        ("\"suspected\"", WithdrawalStatus::Suspected),
        ("\"processing\"", WithdrawalStatus::Processing),
        ("\"pending\"", WithdrawalStatus::Pending),
        ("\"queued\"", WithdrawalStatus::Queued),
        ("\"succeed\"", WithdrawalStatus::Succeed),
        ("\"canceled\"", WithdrawalStatus::Canceled),
        ("\"failed\"", WithdrawalStatus::Failed),
        ("\"review\"", WithdrawalStatus::Review),
        ("\"confirming\"", WithdrawalStatus::Confirming),
        ("\"blocked\"", WithdrawalStatus::Blocked),
    ];
    for (json, expected) in &variants {
        let deserialized: WithdrawalStatus = serde_json::from_str(json).unwrap();
        assert_eq!(deserialized, *expected, "Failed to deserialize {json}");
        let serialized = serde_json::to_string(expected).unwrap();
        assert_eq!(serialized, *json, "Failed to serialize {expected:?}");
    }
}

// ============================================================
// OrderStatusFilter — all 4 variants (serde round-trip)
// ============================================================

#[test]
fn order_status_filter_all_variants_serde_roundtrip() {
    let variants: Vec<(&str, OrderStatusFilter)> = vec![
        ("\"new\"", OrderStatusFilter::New),
        ("\"canceled\"", OrderStatusFilter::Canceled),
        ("\"filled\"", OrderStatusFilter::Filled),
        ("\"partially filled\"", OrderStatusFilter::PartiallyFilled),
    ];
    for (json, expected) in &variants {
        let deserialized: OrderStatusFilter = serde_json::from_str(json).unwrap();
        assert_eq!(deserialized, *expected, "Failed to deserialize {json}");
        let serialized = serde_json::to_string(expected).unwrap();
        assert_eq!(serialized, *json, "Failed to serialize {expected:?}");
    }
}

// ============================================================
// API error response deserialization
// ============================================================

#[test]
fn api_error_deserializes_correctly() {
    let json = r#"{"error":{"code":"params.error","message":"Missing required parameter"}}"#;
    let err: ApiError = serde_json::from_str(json).unwrap();
    assert_eq!(err.error.code, "params.error");
    assert_eq!(err.error.message, "Missing required parameter");
}

// ============================================================
// Balance handles missing optional fields with serde(default)
// ============================================================

#[test]
fn balance_handles_missing_optional_fields() {
    let json = r#"{"currency":"btc","balance":"1.5"}"#;
    let bal: Balance = serde_json::from_str(json).unwrap();
    assert_eq!(bal.currency, "btc");
    assert_eq!(bal.balance, "1.5");
    assert_eq!(bal.locked, "");
    assert_eq!(bal.order_locked, "");
    assert_eq!(bal.available_to_withdraw, "");
}

#[test]
fn balance_handles_full_json() {
    let json = r#"{
        "currency":"usdt",
        "balance":"1000.00",
        "locked":"50.00",
        "order_locked":"30.00",
        "withdraw_locked":"0.00",
        "p2p_locked":"0.00",
        "credit_limit":"500.00",
        "available_to_withdraw":"920.00",
        "credit_usage_fee":"0.00",
        "credit_overdue_fee":"0.00"
    }"#;
    let bal: Balance = serde_json::from_str(json).unwrap();
    assert_eq!(bal.currency, "usdt");
    assert_eq!(bal.balance, "1000.00");
    assert_eq!(bal.locked, "50.00");
    assert_eq!(bal.available_to_withdraw, "920.00");
}

// ============================================================
// FiatDirection serialization / deserialization
// ============================================================

#[test]
fn fiat_direction_serializes() {
    assert_eq!(serde_json::to_string(&FiatDirection::Deposit).unwrap(), "\"deposit\"");
    assert_eq!(serde_json::to_string(&FiatDirection::Withdraw).unwrap(), "\"withdraw\"");
}

#[test]
fn fiat_direction_deserializes() {
    let deposit: FiatDirection = serde_json::from_str("\"deposit\"").unwrap();
    assert!(matches!(deposit, FiatDirection::Deposit));
    let withdraw: FiatDirection = serde_json::from_str("\"withdraw\"").unwrap();
    assert!(matches!(withdraw, FiatDirection::Withdraw));
}

#[test]
fn fiat_direction_rejects_invalid() {
    let result = serde_json::from_str::<FiatDirection>("\"invalid\"");
    assert!(result.is_err());
}

#[test]
fn fiat_direction_display() {
    assert_eq!(format!("{}", FiatDirection::Deposit), "deposit");
    assert_eq!(format!("{}", FiatDirection::Withdraw), "withdraw");
}

// ============================================================
// PendingTrade deserialization (all optional fields)
// ============================================================

#[test]
fn pending_trade_deserializes_full() {
    use single_tenant_crypto_exchange_mcp_server::types::PendingTrade;
    let json = r#"{"id":123,"price":"50000.00","amount":"0.1","total":"5000.00","side":"buy","created_at":"2025-01-01T00:00:00Z"}"#;
    let trade: PendingTrade = serde_json::from_str(json).unwrap();
    assert_eq!(trade.id.as_deref(), Some("123"));
    assert_eq!(trade.price.as_deref(), Some("50000.00"));
    assert_eq!(trade.amount.as_deref(), Some("0.1"));
    assert_eq!(trade.total.as_deref(), Some("5000.00"));
    assert!(trade.side.is_some());
    assert_eq!(trade.created_at.as_deref(), Some("2025-01-01T00:00:00Z"));
}

#[test]
fn pending_trade_deserializes_empty_object() {
    use single_tenant_crypto_exchange_mcp_server::types::PendingTrade;
    let json = r#"{}"#;
    let trade: PendingTrade = serde_json::from_str(json).unwrap();
    assert!(trade.id.is_none());
    assert!(trade.price.is_none());
    assert!(trade.amount.is_none());
    assert!(trade.total.is_none());
    assert!(trade.side.is_none());
    assert!(trade.created_at.is_none());
}

#[test]
fn pending_trade_deserializes_partial() {
    use single_tenant_crypto_exchange_mcp_server::types::PendingTrade;
    let json = r#"{"id":456,"price":"100.50"}"#;
    let trade: PendingTrade = serde_json::from_str(json).unwrap();
    assert_eq!(trade.id.as_deref(), Some("456"));
    assert_eq!(trade.price.as_deref(), Some("100.50"));
    assert!(trade.amount.is_none());
}

// ============================================================
// deny_unknown_fields on param structs
// ============================================================

#[test]
fn symbol_params_rejects_unknown_fields() {
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::SymbolParams;
    let json = r#"{"symbol":"btcusd","symbl":"btcusd"}"#;
    let result = serde_json::from_str::<SymbolParams>(json);
    assert!(result.is_err(), "Should reject unknown field 'symbl'");
}

#[test]
fn symbol_params_accepts_valid_fields() {
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::SymbolParams;
    let json = r#"{"symbol":"btcusd"}"#;
    let params: SymbolParams = serde_json::from_str(json).unwrap();
    assert_eq!(params.symbol, "btcusd");
}

#[test]
fn market_trades_params_rejects_unknown_fields() {
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::MarketTradesParams;
    let json = r#"{"symbol":"btcusd","unknown_field":"value"}"#;
    let result = serde_json::from_str::<MarketTradesParams>(json);
    assert!(result.is_err(), "Should reject unknown field");
}

#[test]
fn market_trades_params_rejects_unknown_fields_inside_pagination() {
    // serde's deny_unknown_fields does not propagate to NESTED structs — the
    // outer-level test above cannot see this boundary. PaginationParams now
    // carries its own deny: a hallucinated key inside
    // the pagination object must fail loudly, not silently run with defaults
    // while the model believes its parameter worked.
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::MarketTradesParams;
    let json = r#"{"symbol":"btcusd","pagination":{"limit":5,"bogus":1}}"#;
    let result = serde_json::from_str::<MarketTradesParams>(json);
    assert!(
        result.is_err(),
        "unknown key inside pagination must be rejected, not silently dropped"
    );
}

#[test]
fn stream_list_params_rejects_unknown_fields() {
    // StreamListParams lives OUTSIDE params.rs (websocket.rs) — the same
    // strict boundary applies wherever a param struct lives: unknown keys
    // fail loudly, never silently dropped.
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::websocket::StreamListParams;
    let json = r#"{"streams":["btcusdt"],"bogus":1}"#;
    let result = serde_json::from_str::<StreamListParams>(json);
    assert!(
        result.is_err(),
        "unknown key in the subscribe/unsubscribe params must be rejected"
    );
}

#[test]
fn market_trades_params_accepts_pagination() {
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::MarketTradesParams;
    let json = r#"{"symbol":"btcusd","pagination":{"limit":50,"order_by":"ASC"}}"#;
    let params: MarketTradesParams = serde_json::from_str(json).unwrap();
    assert_eq!(params.symbol, "btcusd");
    assert_eq!(params.pagination.limit, Some(50));
}

#[test]
fn fiat_methods_params_typed_direction() {
    use single_tenant_crypto_exchange_mcp_server::mcp_tools::params::FiatMethodsParams;
    // Valid direction
    let json = r#"{"currency":"usd","direction":"deposit"}"#;
    let params: FiatMethodsParams = serde_json::from_str(json).unwrap();
    assert_eq!(params.currency, "usd");
    assert!(matches!(
        params.direction,
        Some(single_tenant_crypto_exchange_mcp_server::types::FiatDirection::Deposit)
    ));
    // Invalid direction
    let bad_json = r#"{"currency":"usd","direction":"sideways"}"#;
    assert!(serde_json::from_str::<FiatMethodsParams>(bad_json).is_err());
}

// ============================================================
// Phase 1: API Response Struct Deserialization Tests
// ============================================================

// 1.1 ApiKeyInfo — GET /account/api_key
#[test]
fn deserialize_api_key_info_from_api_docs() {
    let json = r#"{
        "uid": "111111-1111-11111-11111-11111",
        "name": "test-api-key",
        "network_mask": "0.0.0.0/0,::/0",
        "trading_permitted": true,
        "withdrawals_permitted": true,
        "p2p_permitted": false
    }"#;
    let info: ApiKeyInfo = serde_json::from_str(json).unwrap();
    assert_eq!(info.uid, "111111-1111-11111-11111-11111");
    assert_eq!(info.name, "test-api-key");
    assert_eq!(info.network_mask, "0.0.0.0/0,::/0");
    assert!(info.trading_permitted);
    assert!(info.withdrawals_permitted);
    assert!(!info.p2p_permitted);
}

// 1.2 AccountInfo — GET /account/info
#[test]
fn deserialize_account_info_from_api_docs() {
    let json = r#"{
        "uid": "ID123BF9038F9123",
        "email": "user@example.com",
        "nickname": null,
        "balances": [
            {"currency": "btc", "balance": "9998.9999", "locked": "1.0001", "order_locked": "0.0", "withdraw_locked": "1.0001", "p2p_locked": "0.0", "credit_limit": "10000.0", "available_to_withdraw": "19998.9999", "credit_usage_fee": "0.001", "credit_overdue_fee": "0.002"},
            {"currency": "usd", "balance": "10000.0", "locked": "0.0", "order_locked": "0.0", "withdraw_locked": "0.0", "p2p_locked": "0.0", "credit_limit": "10000.0", "available_to_withdraw": "20000.0", "credit_usage_fee": "0.001", "credit_overdue_fee": "0.002"}
        ],
        "trading_permitted": true,
        "withdrawals_permitted": true,
        "p2p_permitted": true,
        "coin_withdrawals_permitted": false,
        "fiat_withdrawals_permitted": false
    }"#;
    let info: AccountInfo = serde_json::from_str(json).unwrap();
    assert_eq!(info.uid, "ID123BF9038F9123");
    assert_eq!(info.email, "user@example.com");
    assert!(info.nickname.is_none());
    assert_eq!(info.balances.len(), 2);
    assert_eq!(info.balances[0].currency, "btc");
    assert_eq!(info.balances[0].balance, "9998.9999");
    assert!(info.trading_permitted);
    assert!(info.withdrawals_permitted);
    assert!(info.p2p_permitted);
    // Per-rail withdrawal permissions (docs audit): present → Some.
    assert_eq!(info.coin_withdrawals_permitted, Some(false));
    assert_eq!(info.fiat_withdrawals_permitted, Some(false));
}

/// The older wire shape (no per-rail withdrawal permissions) must keep
/// deserializing — the fields are `Option<bool>` + `#[serde(default)]`
/// exactly so an older API response cannot fail the whole account payload.
/// `None` is the honest reading: "not reported by this API shape".
#[test]
fn deserialize_account_info_without_withdrawal_permission_fields() {
    let json = r#"{
        "uid": "ID123BF9038F9123",
        "email": "user@example.com",
        "nickname": null,
        "balances": [],
        "trading_permitted": true,
        "withdrawals_permitted": true,
        "p2p_permitted": true
    }"#;
    let info: AccountInfo = serde_json::from_str(json).unwrap();
    assert_eq!(info.coin_withdrawals_permitted, None);
    assert_eq!(info.fiat_withdrawals_permitted, None);
    assert!(info.trading_permitted, "the pre-existing fields still parse");
}

// 1.3 Balance — Minimal (without credit fields)
#[test]
fn deserialize_balance_minimal() {
    let json = r#"{"currency": "btc", "balance": "1.5"}"#;
    let b: Balance = serde_json::from_str(json).unwrap();
    assert_eq!(b.currency, "btc");
    assert_eq!(b.balance, "1.5");
    assert_eq!(b.locked, "");
    assert_eq!(b.order_locked, "");
    assert_eq!(b.withdraw_locked, "");
    assert_eq!(b.p2p_locked, "");
    assert_eq!(b.credit_limit, "");
    assert_eq!(b.available_to_withdraw, "");
    assert_eq!(b.credit_usage_fee, "");
    assert_eq!(b.credit_overdue_fee, "");
}

// 1.4 Balance — Full (from API docs sample)
#[test]
fn deserialize_balance_full() {
    let json = r#"{
        "currency":"btc",
        "balance":"9998.9999",
        "locked":"1.0001",
        "order_locked":"0.0",
        "withdraw_locked":"1.0001",
        "p2p_locked":"0.0",
        "credit_limit":"10000.0",
        "available_to_withdraw":"19998.9999",
        "credit_usage_fee":"0.001",
        "credit_overdue_fee":"0.002"
    }"#;
    let b: Balance = serde_json::from_str(json).unwrap();
    assert_eq!(b.currency, "btc");
    assert_eq!(b.balance, "9998.9999");
    assert_eq!(b.locked, "1.0001");
    assert_eq!(b.available_to_withdraw, "19998.9999");
    assert_eq!(b.credit_limit, "10000.0");
    assert_eq!(b.credit_usage_fee, "0.001");
}

// 1.5 Asset + Chain — GET /asset/list (coin with chains)
#[test]
fn deserialize_asset_coin_from_api_docs() {
    let json = r#"{
        "id": "btc",
        "symbol": "฿",
        "chains": [{
            "withdraw_fee": "0.0001",
            "title": "btc",
            "deposit_status": "allowed",
            "deposit_status_description": "",
            "withdraw_status": "allowed",
            "withdraw_status_description": "",
            "blockchain": "btc",
            "min_deposit_amount": "0.0002",
            "min_withdraw_amount": "0.001"
        }],
        "type": "coin",
        "precision": 8
    }"#;
    let asset: Asset = serde_json::from_str(json).unwrap();
    assert_eq!(asset.id, "btc");
    assert_eq!(asset.symbol, "฿");
    assert!(matches!(asset.asset_type, AssetType::Coin));
    assert_eq!(asset.precision, 8);
    assert_eq!(asset.chains.len(), 1);
    assert_eq!(asset.chains[0].blockchain, "btc");
    assert_eq!(asset.chains[0].withdraw_fee, "0.0001");
    assert_eq!(asset.chains[0].min_deposit_amount, "0.0002");
}

// 1.5b Asset — fiat (empty chains)
#[test]
fn deserialize_asset_fiat_from_api_docs() {
    let json = r#"{
        "id": "usd",
        "symbol": "$",
        "chains": [],
        "type": "fiat",
        "precision": 2
    }"#;
    let asset: Asset = serde_json::from_str(json).unwrap();
    assert_eq!(asset.id, "usd");
    assert!(matches!(asset.asset_type, AssetType::Fiat));
    assert_eq!(asset.chains.len(), 0);
}

// 1.6 Blockchain — GET /asset/blockchains
#[test]
fn deserialize_blockchain_from_api_docs() {
    let json = r#"{
        "key": "btc",
        "explorer_transaction": "https://www.blockchain.com/btc/tx/#{txid}",
        "explorer_address": "https://www.blockchain.com/btc/address/#{address}",
        "min_confirmations": 1,
        "hold_timeout_minutes": 30
    }"#;
    let bc: Blockchain = serde_json::from_str(json).unwrap();
    assert_eq!(bc.key, "btc");
    assert_eq!(bc.min_confirmations, 1);
    assert_eq!(bc.hold_timeout_minutes, 30);
    assert!(bc.explorer_transaction.contains("{txid}"));
    assert!(bc.explorer_address.contains("{address}"));
}

// 1.7 FiatMethod — GET /asset/methods_fiat
#[test]
fn deserialize_fiat_method_from_api_docs() {
    let json = r#"{
        "id": 1,
        "direction": "deposit",
        "currency": "usd",
        "title": "Office Bishkek",
        "description": "...",
        "instructions": "...",
        "min_amount": "1000.0",
        "max_amount": "1000000.0",
        "rounding": "100.0",
        "fee": "0.0",
        "fee_fixed": "0.0",
        "fee_limit": "0.0"
    }"#;
    let method: FiatMethod = serde_json::from_str(json).unwrap();
    assert_eq!(method.id, 1);
    assert_eq!(method.direction, "deposit");
    assert_eq!(method.currency, "usd");
    assert_eq!(method.title, "Office Bishkek");
    assert_eq!(method.min_amount, "1000.0");
    assert_eq!(method.max_amount, "1000000.0");
    assert_eq!(method.fee, "0.0");
}

// 1.7b FiatMethod — without optional fields
#[test]
fn deserialize_fiat_method_minimal() {
    let json = r#"{
        "id": 2,
        "direction": "withdraw",
        "currency": "usd",
        "title": "Bank Card",
        "min_amount": "1500.0",
        "max_amount": "100000.0",
        "rounding": "0.01",
        "fee": "0.025",
        "fee_fixed": "0.0",
        "fee_limit": "0.0"
    }"#;
    let method: FiatMethod = serde_json::from_str(json).unwrap();
    assert_eq!(method.id, 2);
    assert_eq!(method.description, ""); // #[serde(default)]
    assert_eq!(method.instructions, "");
}

// 1.8 Market — GET /markets
#[test]
fn deserialize_market_from_api_docs() {
    let json = r#"{
        "symbol": "btcusd",
        "name": "BTC/USD",
        "ask_unit": "btc",
        "bid_unit": "usd",
        "min_ask": "0.00001",
        "min_bid": "5.0",
        "maker_fee": "0.0025",
        "taker_fee": "0.005"
    }"#;
    let m: Market = serde_json::from_str(json).unwrap();
    assert_eq!(m.symbol, "btcusd");
    assert_eq!(m.name, "BTC/USD");
    assert_eq!(m.ask_unit, "btc");
    assert_eq!(m.bid_unit, "usd");
    assert_eq!(m.maker_fee, "0.0025");
    assert_eq!(m.taker_fee, "0.005");
}

// 1.9 MarketTrade — GET /spot/market_trades
#[test]
fn deserialize_market_trade_from_api_docs() {
    let json = r#"{
        "id": 1,
        "price": "6508447.83",
        "amount": "0.00015211",
        "total": "990.0",
        "symbol": null,
        "created_at": "2024-07-19T14:21:14Z"
    }"#;
    let trade: MarketTrade = serde_json::from_str(json).unwrap();
    assert_eq!(trade.id, "1");
    assert_eq!(trade.price, "6508447.83");
    assert_eq!(trade.amount, "0.00015211");
    assert_eq!(trade.total, "990.0");
    assert!(trade.symbol.is_none());
    assert_eq!(trade.created_at, "2024-07-19T14:21:14Z");
}

// 1.10 Depth + DepthEntry — GET /spot/depth
#[test]
fn deserialize_depth_from_api_docs() {
    let json = r#"{
        "timestamp": 1723552710,
        "asks": [
            {"price": "6508346.0", "volume": "0.65882757", "amount": "4287877.78"}
        ],
        "bids": [
            {"price": "6508000.0", "volume": "1.20000000", "amount": "7809600.00"}
        ]
    }"#;
    let depth: Depth = serde_json::from_str(json).unwrap();
    assert_eq!(depth.timestamp, 1723552710);
    assert_eq!(depth.asks.len(), 1);
    assert_eq!(depth.asks[0].price, "6508346.0");
    assert_eq!(depth.bids.len(), 1);
    assert_eq!(depth.bids[0].price, "6508000.0");
}

// 1.11 Kline — GET /spot/kline (DecimalNumber from JSON number)
#[test]
fn deserialize_kline_from_api_docs() {
    let json = r#"{
        "close": 6508447.83,
        "high": 6508447.83,
        "low": 6508447.83,
        "open": 6508447.83,
        "time": 1723551360,
        "volume": 0
    }"#;
    let k: Kline = serde_json::from_str(json).unwrap();
    assert_eq!(k.close.to_decimal().to_string(), "6508447.83");
    assert_eq!(k.high.to_decimal().to_string(), "6508447.83");
    assert_eq!(k.time, 1723551360);
    assert_eq!(k.volume.to_decimal().to_string(), "0");
}

// 1.12 KlinePending — GET /spot/kline_pending
#[test]
fn deserialize_kline_pending_from_api_docs() {
    let json = r#"{
        "k": [{
            "close": 6508447.83,
            "high": 6508447.83,
            "low": 6508447.83,
            "open": 6508447.83,
            "time": 1723551360,
            "volume": 0
        }],
        "trades": []
    }"#;
    let kp: KlinePending = serde_json::from_str(json).unwrap();
    assert_eq!(kp.k.len(), 1);
    assert_eq!(kp.trades.len(), 0);
}

// 1.13 MyTrade — GET /spot/my_trades
#[test]
fn deserialize_my_trade_from_api_docs() {
    let json = r#"{
        "id": "1",
        "order_id": 1,
        "symbol": "btcusdt",
        "is_maker": false,
        "price": "63019.0",
        "amount": "0.01",
        "total": "630.19",
        "fee": "0.005",
        "fee_size": "3.15",
        "created_at": "2024-07-15T14:50:25Z",
        "side": "sell"
    }"#;
    let trade: MyTrade = serde_json::from_str(json).unwrap();
    assert_eq!(trade.id, "1");
    assert_eq!(trade.order_id, "1");
    assert_eq!(trade.symbol, "btcusdt");
    assert!(!trade.is_maker);
    assert_eq!(trade.price, "63019.0");
    assert_eq!(trade.fee, "0.005");
    assert!(matches!(trade.side, OrderSide::Sell));
}

// 1.14 Order — POST /spot/order response
#[test]
fn deserialize_order_from_api_docs() {
    let json = r#"{
        "id": "111",
        "client_order_id": "1231234",
        "symbol": "btcusd",
        "remaining_volume": "1.0",
        "executed_volume": "0.0",
        "volume": "1.0",
        "side": "ask",
        "type": "market",
        "status": "canceled",
        "price": "0.0",
        "funds_received": "0.0",
        "funds_fee": "0.0",
        "trades_count": 0,
        "avg_price": 0,
        "executed_amount": "0.0",
        "quote_amount": "0.0",
        "created_at": "2024-08-13T13:31:27Z",
        "updated_at": "2024-08-13T13:31:27Z"
    }"#;
    let order: Order = serde_json::from_str(json).unwrap();
    assert_eq!(order.id, "111");
    assert_eq!(order.client_order_id.as_deref(), Some("1231234"));
    assert_eq!(order.symbol, "btcusd");
    assert!(matches!(order.side, OrderSide::Sell)); // "ask" alias
    assert!(matches!(order.order_type, OrderType::Market));
    assert!(matches!(order.status, OrderStatus::Canceled));
    assert_eq!(order.trades_count, 0);
}

// 1.15 Order — without client_order_id
#[test]
fn deserialize_order_without_client_order_id() {
    let json = r#"{
        "id": "222",
        "symbol": "ethusdt",
        "remaining_volume": "0.5",
        "executed_volume": "0.5",
        "volume": "1.0",
        "side": "bid",
        "type": "limit",
        "status": "filled",
        "price": "3000.0",
        "funds_received": "1500.0",
        "funds_fee": "1.5",
        "trades_count": 1,
        "avg_price": 3000,
        "executed_amount": "1500.0",
        "quote_amount": "1500.0",
        "created_at": "2024-08-14T10:00:00Z",
        "updated_at": "2024-08-14T10:00:01Z"
    }"#;
    let order: Order = serde_json::from_str(json).unwrap();
    assert_eq!(order.id, "222");
    assert!(order.client_order_id.is_none());
    assert!(matches!(order.side, OrderSide::Buy)); // "bid" alias
    assert!(matches!(order.order_type, OrderType::Limit));
    assert!(matches!(order.status, OrderStatus::Filled));
}

// 1.16 CodeFee — GET /code/fees
#[test]
fn deserialize_code_fee_from_api_docs() {
    let json = r#"{"currency": "kgs", "withdraw_fee": "0.0", "deposit_fee": "0.0"}"#;
    let fee: CodeFee = serde_json::from_str(json).unwrap();
    assert_eq!(fee.currency, "kgs");
    assert_eq!(fee.withdraw_fee, "0.0");
    assert_eq!(fee.deposit_fee, "0.0");
}

// 1.17 TokenSpotCode — create response
#[test]
fn deserialize_token_spot_code_create() {
    let json = r#"{
        "id": "CD3111EBB470385",
        "code": "MXUKMKTR111HI2U1JMAP",
        "client_id": "test",
        "currency": "usd",
        "amount": "1.0",
        "used": false,
        "fee": "0.0",
        "created_at": "2024-08-12T13:23:21.475Z",
        "used_at": null
    }"#;
    let code: TokenSpotCode = serde_json::from_str(json).unwrap();
    assert_eq!(code.id, "CD3111EBB470385");
    assert_eq!(code.code, "MXUKMKTR111HI2U1JMAP");
    assert_eq!(code.currency, "usd");
    assert_eq!(code.amount, "1.0");
    assert!(!code.used);
    assert_eq!(code.fee.as_deref(), Some("0.0"));
    assert!(code.used_at.is_none());
}

// 1.18 TokenSpotCode — cancel response (code masked)
#[test]
fn deserialize_token_spot_code_cancel() {
    let json = r#"{
        "id": "123123123",
        "code": "1231****",
        "client_id": "test",
        "currency": "usd",
        "amount": "1.0",
        "used": true,
        "created_at": "2024-08-12T13:23:21.475Z",
        "used_at": "2024-08-12T13:28:09.800Z"
    }"#;
    let code: TokenSpotCode = serde_json::from_str(json).unwrap();
    assert_eq!(code.code, "1231****"); // masked
    assert!(code.used);
    assert!(code.fee.is_none()); // absent in cancel response
}

// 1.19 DepositAddress — POST /deposit_address/create
#[test]
fn deserialize_deposit_address_from_api_docs() {
    let json = r#"{
        "id": 1111,
        "address": null,
        "blockchain": "btc",
        "created_at": "2024-08-12T16:20:28.647Z",
        "currency": "btc"
    }"#;
    let addr: DepositAddress = serde_json::from_str(json).unwrap();
    assert_eq!(addr.id, "1111");
    assert!(addr.address.is_none());
    assert_eq!(addr.blockchain, "btc");
    assert_eq!(addr.currency.as_deref(), Some("btc"));
}

// 1.20 Deposit — GET /deposit/history
#[test]
fn deserialize_deposit_from_api_docs() {
    let json = r#"{
        "id": "123123",
        "currency": "btc",
        "type": "coin",
        "amount": "0.001",
        "fee": "0.0",
        "txid": "123123",
        "block_number": null,
        "confirmations": null,
        "status": "submitted",
        "chain": "btc-testnet",
        "address": "...",
        "created_at": "2023-07-17T16:23:41+03:00",
        "completed_at": null,
        "gateway_type": null
    }"#;
    let deposit: Deposit = serde_json::from_str(json).unwrap();
    assert_eq!(deposit.id, "123123");
    assert_eq!(deposit.currency, "btc");
    assert!(matches!(deposit.deposit_type, DepositType::Coin));
    assert_eq!(deposit.amount, "0.001");
    assert!(deposit.block_number.is_none());
    assert!(deposit.gateway_type.is_none());
}

// 1.21 Withdrawal — POST /withdraw/coin/create
#[test]
fn deserialize_withdrawal_from_api_docs() {
    let json = r#"{
        "id": "111",
        "currency": "btc",
        "amount": "1.0001",
        "fee": "0.0001",
        "address": "123",
        "memo": "",
        "status": "submitted",
        "chain": "btc",
        "txid": null,
        "block_number": null,
        "created_at": "2024-08-13T21:50:04Z",
        "updated_at": "2024-08-13T21:50:04Z",
        "completed_at": null
    }"#;
    let w: Withdrawal = serde_json::from_str(json).unwrap();
    assert_eq!(w.id, "111");
    assert_eq!(w.currency, "btc");
    assert_eq!(w.fee, "0.0001");
    assert_eq!(w.address.as_deref(), Some("123"));
    assert_eq!(w.memo.as_deref(), Some("")); // "" → Some("") since Option<String> accepts ""
    assert!(w.txid.is_none());
}

// 1.22 WithdrawFee — GET /withdraw/fees_crypto
#[test]
fn deserialize_withdraw_fee_from_api_docs() {
    let json = r#"{
        "currency": "btc",
        "min_amount": "0.001",
        "fee": [{"type": "fixed", "value": "0.0001"}]
    }"#;
    let wf: WithdrawFee = serde_json::from_str(json).unwrap();
    assert_eq!(wf.currency, "btc");
    assert_eq!(wf.min_amount, "0.001");
    assert_eq!(wf.fee.len(), 1);
    assert_eq!(wf.fee[0].fee_type, "fixed");
    assert_eq!(wf.fee[0].value, "0.0001");
}

// 1.23 ServerTimeResult / ClientIpResult
#[test]
fn deserialize_server_time_result() {
    let json = r#"{"server_time": "2024-08-09T13:40:38+00:00"}"#;
    let st: ServerTimeResult = serde_json::from_str(json).unwrap();
    assert_eq!(st.server_time, "2024-08-09T13:40:38+00:00");
}

#[test]
fn deserialize_client_ip_result() {
    let json = r#"{"client_ip": "11.111.111.111"}"#;
    let ci: ClientIpResult = serde_json::from_str(json).unwrap();
    assert_eq!(ci.client_ip, "11.111.111.111");
}

// ============================================================
// Phase 3: DecimalString / DecimalNumber Tests
// ============================================================

#[test]
fn decimal_string_to_decimal() {
    let ds = DecimalString::from("9998.9999");
    let d = ds.to_decimal().unwrap();
    assert_eq!(d.to_string(), "9998.9999");
}

#[test]
fn decimal_string_from_decimal_roundtrip() {
    use std::str::FromStr;
    let dec = rust_decimal::Decimal::from_str("123.456").unwrap();
    let ds = DecimalString::from_decimal(dec);
    assert_eq!(ds.to_string(), "123.456");
}

#[test]
fn decimal_string_display() {
    let ds = DecimalString::from("9998.9999");
    assert_eq!(format!("{ds}"), "9998.9999");
}

#[test]
fn decimal_string_from_str() {
    let ds: DecimalString = "3.14".into();
    assert_eq!(ds.0, "3.14");
}

#[test]
fn decimal_string_serde_transparent() {
    let ds = DecimalString::from("1.5");
    let json = serde_json::to_string(&ds).unwrap();
    assert_eq!(json, "\"1.5\"");
    let back: DecimalString = serde_json::from_str(&json).unwrap();
    assert_eq!(back.0, "1.5");
}

#[test]
fn decimal_number_from_json_number() {
    let json = r#"6508447.83"#;
    let dn: DecimalNumber = serde_json::from_str(json).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "6508447.83");
}

// ── number-or-string tolerance ─────────────────────────

#[test]
fn decimal_number_from_numeric_string() {
    let json = r#""6508447.83""#;
    let dn: DecimalNumber = serde_json::from_str(json).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "6508447.83");
}

#[test]
fn decimal_number_from_padded_numeric_string() {
    let dn: DecimalNumber = serde_json::from_str(r#"" 12.5 ""#).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "12.5");
}

#[test]
fn decimal_number_from_negative_string() {
    let dn: DecimalNumber = serde_json::from_str(r#""-0.000001""#).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "-0.000001");
}

#[test]
fn decimal_number_rejects_garbage_string() {
    assert!(serde_json::from_str::<DecimalNumber>(r#""not_a_number""#).is_err());
}

#[test]
fn decimal_number_from_integer_is_exact() {
    let dn: DecimalNumber = serde_json::from_str("6508447").unwrap();
    assert_eq!(dn.to_decimal().to_string(), "6508447");
}

#[test]
fn decimal_number_float_precision_is_preserved() {
    // Shortest-representation routing: 0.1 must stay "0.1", not the
    // f64 binary expansion 0.1000000000000000055511…
    let dn: DecimalNumber = serde_json::from_str("0.1").unwrap();
    assert_eq!(dn.to_decimal().to_string(), "0.1");
    let dn2: DecimalNumber = serde_json::from_str("63000.0").unwrap();
    assert_eq!(dn2.to_decimal().to_string(), "63000.0");
}

// ── lenient IDs & drifted fields (README inconsistency table) ──

#[test]
fn deposit_address_accepts_numeric_and_hex_string_ids() {
    let numeric = r#"{"id":9079,"address":"bc1q...","blockchain":"btc","created_at":"2026-01-01T00:00:00Z"}"#;
    let a: DepositAddress = serde_json::from_str(numeric).unwrap();
    assert_eq!(a.id, "9079");

    let hex = r#"{"id":"0123456789ABCD","address":"bc1q...","blockchain":"btc","created_at":"2026-01-01T00:00:00Z"}"#;
    let b: DepositAddress = serde_json::from_str(hex).unwrap();
    assert_eq!(b.id, "0123456789ABCD"); // hex passes through verbatim
}

#[test]
fn deposit_address_create_id_exceeds_f64_range_exactly() {
    // Synthetic boundary artifact: 9007199254740993 = 2^53 + 1 — the first
    // integer f64 cannot represent exactly (an f64 round-trip yields ...992,
    // one less). Real TokenSpot ids share this hazard (56-bit hex values,
    // observed live); fixtures deliberately use the synthetic boundary value.
    let json = r#"{"id":9007199254740993,"address":"T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb","blockchain":"tron","created_at":"2026-01-01T00:00:00Z","currency":"usdt-tron"}"#;
    let a: DepositAddress = serde_json::from_str(json).unwrap();
    assert_eq!(a.id, "9007199254740993");
}

#[test]
fn market_trade_accepts_string_id() {
    let json =
        r#"{"id":"122953","price":"1","amount":"1","total":"1","symbol":null,"created_at":"2026-01-01T00:00:00Z"}"#;
    let t: MarketTrade = serde_json::from_str(json).unwrap();
    assert_eq!(t.id, "122953");
}

#[test]
fn my_trade_accepts_hex_string_order_id() {
    let base = r#"{"id":"876","order_id":"{oid}","symbol":"btcusdt","is_maker":false,"price":"1","amount":"1","total":"1","fee":"0.1","fee_size":"0.1","created_at":"2026-01-01T00:00:00Z","side":"buy"}"#;
    let numeric: MyTrade = serde_json::from_str(&base.replace("{oid}", "42")).unwrap();
    assert_eq!(numeric.order_id, "42");

    let hex: MyTrade = serde_json::from_str(&base.replace("{oid}", "ABCDEF")).unwrap();
    assert_eq!(hex.order_id, "ABCDEF"); // hex passes through verbatim
}

#[test]
fn large_ids_serialize_as_strings() {
    // The live-corruption case: an f64-based consumer rounded
    // 16 of 17 above-2^53 ids. Ids are now opaque strings — hex passes
    // through verbatim; numbers stringify; no base conversion anywhere.
    // (Fixtures are synthetic: DEADBEEF000001 hex, 9007199254740993 = 2^53+1;
    // the address is TRON's official burn address — public by design.)
    let da: DepositAddress = serde_json::from_str(
        r#"{"id":"DEADBEEF000001","address":"T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb","blockchain":"tron","created_at":"2026-01-01T00:00:00Z"}"#,
    )
    .unwrap();
    assert_eq!(da.id, "DEADBEEF000001"); // verbatim — no hex→decimal conversion
    let out = serde_json::to_string(&da).unwrap();
    assert!(out.contains(r#""id":"DEADBEEF000001""#), "got: {out}");

    // Numeric input (docs-example style) stringifies exactly — beyond 2^53.
    let mt: MarketTrade = serde_json::from_str(
        r#"{"id":9007199254740993,"price":"1","amount":"1","total":"1","symbol":null,"created_at":"2026-01-01T00:00:00Z"}"#,
    )
    .unwrap();
    let mt_out = serde_json::to_string(&mt).unwrap();
    assert!(mt_out.contains(r#""id":"9007199254740993""#), "got: {mt_out}");

    // Client echo round-trip: the param keeps the hex form VERBATIM — no
    // hex→decimal conversion; the id reaches the API exactly as it issued it.
    let p: single_tenant_crypto_exchange_mcp_server::mcp_tools::params::DepositAddressIdParams =
        serde_json::from_str(r#"{"id":"DEADBEEF000001"}"#).unwrap();
    assert_eq!(p.id, "DEADBEEF000001");
    // Numeric input (the docs' example form) is stringified as-is, not parsed.
    let p_num: single_tenant_crypto_exchange_mcp_server::mcp_tools::params::DepositAddressIdParams =
        serde_json::from_str(r#"{"id":60073843001346314}"#).unwrap();
    assert_eq!(p_num.id, "60073843001346314");
}

#[test]
fn order_trades_count_accepts_decimal_string() {
    // README documents live shape: `"trades_count": "1.0"` (string).
    let json = r#"{"id":"1","symbol":"btcusdt","remaining_volume":"1","executed_volume":"0","volume":"1","side":"buy","type":"limit","status":"new","price":"1","funds_received":"0","funds_fee":"0","trades_count":"1.0","avg_price":0,"executed_amount":"0","quote_amount":"0","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"}"#;
    let o: Order = serde_json::from_str(json).unwrap();
    assert_eq!(o.trades_count, 1);
}

#[test]
fn deposit_numeric_block_number_and_confirmations_accepted() {
    // README documents live shape: block_number/confirmations as numbers
    // where docs say string|null / number|null.
    let json = r#"{"id":"876","currency":"eth","type":"coin","amount":"1","fee":"0","txid":"491","block_number":82805402,"confirmations":82240449,"status":"accepted","chain":"ethereum","address":null,"created_at":"2026-01-01T00:00:00Z","completed_at":null,"gateway_type":null}"#;
    let d: Deposit = serde_json::from_str(json).unwrap();
    assert_eq!(d.block_number.as_deref(), Some("82805402"));
    assert_eq!(d.confirmations.as_deref(), Some("82240449"));
}

#[test]
fn deposit_string_block_number_still_accepted() {
    let json = r#"{"id":"876","currency":"eth","type":"coin","amount":"1","fee":"0","txid":"491","block_number":"82805402","confirmations":null,"status":"accepted","chain":"ethereum","address":null,"created_at":"2026-01-01T00:00:00Z","completed_at":null,"gateway_type":null}"#;
    let d: Deposit = serde_json::from_str(json).unwrap();
    assert_eq!(d.block_number.as_deref(), Some("82805402"));
    assert!(d.confirmations.is_none());
}

#[test]
fn withdrawal_numeric_block_number_accepted() {
    let json = r#"{"id":"67890","currency":"btc","amount":"0.1","fee":"0.0001","address":"bc1q...","memo":null,"status":"succeed","chain":"btc","txid":"abc","block_number":82805402,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z","completed_at":null}"#;
    let w: Withdrawal = serde_json::from_str(json).unwrap();
    assert_eq!(w.block_number.as_deref(), Some("82805402"));
}

#[test]
fn kline_accepts_string_wrapped_decimals() {
    // Whole-response regression for the documented API drift (docs number,
    // live string): every DecimalNumber field tolerates both shapes.
    let json = r#"{"close":"63000.5","high":63100.5,"low":"62900.5","open":62950.5,"time":1717000000,"volume":"12.5"}"#;
    let k: Kline = serde_json::from_str(json).unwrap();
    assert_eq!(k.close.to_decimal().to_string(), "63000.5");
    assert_eq!(k.volume.to_decimal().to_string(), "12.5");
}

// ── DB decimal(32,16) / decimal(64,32) capacity pins ────────────────
//
// TokenSpot stores decimals as decimal(32,16) or decimal(64,32) and
// serializes them as JSON strings (which explains the docs-vs-live drift).
// rust_decimal's mantissa holds 28 significant digits — decimal(32,16)
// real-world values fit exactly; decimal(64,32) allows up to 32, where
// `Decimal::from_str` silently rounds to 28. These tests pin both facts.

#[test]
fn decimal_32_16_shape_string_is_exact() {
    // 16 fractional digits, 16 significant digits — decimal(32,16) typical.
    let dn: DecimalNumber = serde_json::from_str(r#""0.1234567890123456""#).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "0.1234567890123456");
    // 12 integer + 16 fractional digits = 28 significant — still exact.
    let dn2: DecimalNumber = serde_json::from_str(r#""123456789012.1234567890123456""#).unwrap();
    assert_eq!(dn2.to_decimal().to_string(), "123456789012.1234567890123456");
}

#[test]
fn decimal_64_32_shape_rounds_to_28_significant_digits() {
    // 32 significant digits (decimal(64,32) worst case) — rust_decimal
    // caps at 28 and `from_str` ROUNDS silently. This pins the current
    // behavior so any change (e.g. switching to `from_str_exact` + loud
    // in-band error, per the H5 evidence gate) is a conscious decision.
    let s = "0.12345678901234567890123456789012"; // 32 sig digits
    let dn: DecimalNumber = serde_json::from_str(&format!("\"{s}\"")).unwrap();
    let out = dn.to_decimal().to_string();
    let sig_digits = out.trim_start_matches("0.").len();
    assert!(
        sig_digits <= 28,
        "rust_decimal must cap at 28 significant digits, got {sig_digits}: {out}"
    );
    // The first 28 digits are preserved exactly.
    assert!(out.starts_with("0.123456789012345678901234567"), "got: {out}");
}

#[test]
fn decimal_number_to_decimal() {
    let json = r#"9998.9999"#;
    let dn: DecimalNumber = serde_json::from_str(json).unwrap();
    assert_eq!(dn.to_decimal().to_string(), "9998.9999");
}

#[test]
fn decimal_number_display() {
    let json = r#"42.0"#;
    let dn: DecimalNumber = serde_json::from_str(json).unwrap();
    assert_eq!(format!("{dn}"), "42.0");
}

#[test]
fn decimal_number_serialize_as_string() {
    let json = r#"42.0"#;
    let dn: DecimalNumber = serde_json::from_str(json).unwrap();
    let serialized = serde_json::to_string(&dn).unwrap();
    assert_eq!(serialized, "\"42.0\"");
}

// ============================================================
// Negative deserialization tests
// ============================================================

#[test]
fn deserialize_api_key_info_missing_required_field() {
    let json = r#"{"uid": "123", "name": "test"}"#;
    let result = serde_json::from_str::<ApiKeyInfo>(json);
    assert!(result.is_err(), "Missing required fields should fail deserialization");
}

#[test]
fn deserialize_balance_invalid_type_for_numeric_string() {
    let json = r#"{"currency":"btc","balance":null}"#;
    let result = serde_json::from_str::<Balance>(json);
    assert!(result.is_err());
}

#[test]
fn deserialize_asset_type_invalid_variant() {
    // unknown asset types now fall back to `Unknown` instead of
    // failing the whole Asset response.
    let json = r#"{"id":"btc","symbol":"฿","chains":[],"type":"unknown_type","precision":8}"#;
    let asset: Asset = serde_json::from_str(json).expect("unknown type must fall back to Unknown");
    assert!(matches!(asset.asset_type, AssetType::Unknown));
}

#[test]
fn deserialize_order_side_invalid_variant() {
    let result = serde_json::from_str::<OrderSide>("\"up\"");
    assert!(result.is_err());
}

#[test]
fn deserialize_order_status_invalid_variant() {
    // unknown statuses fall back to `Unknown` (response enum);
    // the input filter (OrderStatusFilter) stays strict — see below.
    let status: OrderStatus = serde_json::from_str("\"exploding\"").expect("must fall back to Unknown");
    assert!(matches!(status, OrderStatus::Unknown));
    assert_eq!(status.to_string(), "unknown");

    // Input filter stays strict.
    assert!(serde_json::from_str::<OrderStatusFilter>("\"exploding\"").is_err());
}

#[test]
fn deserialize_deposit_status_invalid_variant() {
    let result = serde_json::from_str::<DepositStatus>("\"magic_status\"");
    assert!(result.is_err());
}

#[test]
fn deserialize_kline_non_numeric_close() {
    let json = r#"{"close":"not_a_number","high":1.0,"low":1.0,"open":1.0,"time":1,"volume":1}"#;
    let result = serde_json::from_str::<Kline>(json);
    assert!(result.is_err());
}

#[test]
fn deserialize_account_info_without_balances() {
    let json = r#"{"uid":"123","email":"a@b.com","nickname":null,"trading_permitted":true,"withdrawals_permitted":true,"p2p_permitted":true}"#;
    let result = serde_json::from_str::<AccountInfo>(json);
    assert!(result.is_err(), "Missing balances field should fail deserialization");
}

#[test]
fn deserialize_api_error_without_error_wrapper() {
    let json = r#"{"code":"params.error","message":"bad"}"#;
    let result = serde_json::from_str::<ApiError>(json);
    assert!(result.is_err());
}

#[test]
fn deserialize_market_non_string_fee() {
    let json = r#"{"symbol":"btcusd","name":"BTC/USD","ask_unit":"btc","bid_unit":"usd","min_ask":"0.01","min_bid":"5.0","maker_fee":null,"taker_fee":"0.005"}"#;
    let result = serde_json::from_str::<Market>(json);
    assert!(result.is_err());
}

// ============================================================
// P2.3: Enum variant count regression tests
// Using manual discriminant-based checks (stable Rust, no variant_count needed).
// If a variant count changes, these tests fail and you must update the enum + test.
// ============================================================

#[test]
fn deposit_status_variant_count() {
    // All 9 variants must deserialize from their JSON representations.
    let all = [
        "submitted",
        "rejected",
        "accepted",
        "suspected",
        "fraudulent",
        "processing",
        "pending",
        "canceled",
        "review",
    ];
    assert_eq!(all.len(), 9, "DepositStatus must have exactly 9 variants");
    for s in all {
        let status: DepositStatus = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        let round = serde_json::to_string(&status).unwrap();
        assert_eq!(round, format!("\"{s}\""), "serialize round-trip for {s}");
    }
}

#[test]
fn withdrawal_status_variant_count() {
    let all = [
        "prepared",
        "submitted",
        "rejected",
        "accepted",
        "suspected",
        "processing",
        "pending",
        "queued",
        "succeed",
        "canceled",
        "failed",
        "review",
        "confirming",
        "blocked",
    ];
    assert_eq!(all.len(), 14, "WithdrawalStatus must have exactly 14 variants");
    for s in all {
        let status: WithdrawalStatus = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        let round = serde_json::to_string(&status).unwrap();
        assert_eq!(round, format!("\"{s}\""), "serialize round-trip for {s}");
    }
}

#[test]
fn order_status_filter_variant_count() {
    let all = ["new", "canceled", "filled", "partially filled"];
    assert_eq!(all.len(), 4, "OrderStatusFilter must have exactly 4 variants");
    for s in all {
        let status: OrderStatusFilter = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        let round = serde_json::to_string(&status).unwrap();
        assert_eq!(round, format!("\"{s}\""), "serialize round-trip for {s}");
    }
}

#[test]
fn order_side_variant_count() {
    // 2 variants, but 4 accepted string values (aliases)
    let buy: OrderSide = serde_json::from_str("\"buy\"").unwrap();
    let sell: OrderSide = serde_json::from_str("\"sell\"").unwrap();
    let bid: OrderSide = serde_json::from_str("\"bid\"").unwrap();
    let ask: OrderSide = serde_json::from_str("\"ask\"").unwrap();
    assert_eq!(serde_json::to_string(&buy).unwrap(), "\"buy\"");
    assert_eq!(serde_json::to_string(&sell).unwrap(), "\"sell\"");
    assert_eq!(serde_json::to_string(&bid).unwrap(), "\"buy\"");
    assert_eq!(serde_json::to_string(&ask).unwrap(), "\"sell\"");
}

#[test]
fn order_type_variant_count() {
    let all = ["market", "limit"];
    assert_eq!(all.len(), 2, "OrderType must have exactly 2 variants");
    for s in all {
        let ty: OrderType = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        assert_eq!(serde_json::to_string(&ty).unwrap(), format!("\"{s}\""));
    }
}

#[test]
fn volume_unit_variant_count() {
    let all = ["base", "quote"];
    assert_eq!(all.len(), 2, "VolumeUnit must have exactly 2 variants");
    for s in all {
        let vu: VolumeUnit = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        assert_eq!(serde_json::to_string(&vu).unwrap(), format!("\"{s}\""));
    }
}

#[test]
fn fiat_direction_variant_count() {
    let all = ["deposit", "withdraw"];
    assert_eq!(all.len(), 2, "FiatDirection must have exactly 2 variants");
    for s in all {
        let fd: FiatDirection = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        assert_eq!(serde_json::to_string(&fd).unwrap(), format!("\"{s}\""));
    }
}

#[test]
fn asset_type_variant_count() {
    let all = ["coin", "fiat"];
    assert_eq!(all.len(), 2, "AssetType must have exactly 2 named variants");
    for s in all {
        let at: AssetType = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        assert_eq!(serde_json::to_string(&at).unwrap(), format!("\"{s}\""));
    }
    // + the forward-compatible fallback.
    let unknown: AssetType = serde_json::from_str("\"token\"").unwrap();
    assert_eq!(serde_json::to_string(&unknown).unwrap(), "\"unknown\"");
}

#[test]
fn deposit_type_variant_count() {
    let all = ["coin", "fiat"];
    assert_eq!(all.len(), 2, "DepositType must have exactly 2 named variants");
    for s in all {
        let dt: DepositType = serde_json::from_str(&format!("\"{s}\"")).expect("must deserialize");
        assert_eq!(serde_json::to_string(&dt).unwrap(), format!("\"{s}\""));
    }
    // + the forward-compatible fallback.
    let unknown: DepositType = serde_json::from_str("\"token\"").unwrap();
    assert_eq!(serde_json::to_string(&unknown).unwrap(), "\"unknown\"");
}

/// Regression (found by the mock-upstream suite): `deserialize_with`
/// suppresses Option's missing→None special case, so an ABSENT `block_number` /
/// `confirmations` used to fail the whole Deposit. The docs declare `string|null`
/// — absence is a legal wire shape; the fields now carry `#[serde(default)]`.
#[test]
fn deposit_tolerates_absent_block_metadata() {
    let d: Deposit = serde_json::from_str(
        r#"{"id":"1","currency":"usd","type":"fiat","amount":"5","fee":"0","txid":null,"status":"succeed","address":"4111111111111111","created_at":"2026-01-01T00:00:00Z"}"#,
    )
    .expect("absent block_number/confirmations must deserialize to None");
    assert_eq!(d.block_number, None);
    assert_eq!(d.confirmations, None);

    let w: Withdrawal = serde_json::from_str(
        r#"{"id":"1","currency":"usdt","amount":"5","fee":"0","address":null,"status":"succeed","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"}"#,
    )
    .expect("absent block_number must deserialize to None");
    assert_eq!(w.block_number, None);
}

// The docs' own place-order example returns volume/price as JSON NUMBERS (live sends
// strings) — a docs-documented shape must deserialize; pinned since the wire-form hardening.
#[test]
fn order_deserializes_docs_example_numeric_volume_price() {
    let order: Order = serde_json::from_str(
        r#"{"id":"468","client_order_id":"7055855","symbol":"solisk","remaining_volume":"9.4","executed_volume":"0.8","volume":4,"side":"buy","type":"limit","status":"partially_filled","price":712,"funds_received":"0.5","funds_fee":"0.3","trades_count":6,"avg_price":1,"executed_amount":"0.7","quote_amount":"0.1","created_at":"2025-10-16T12:48:34Z","updated_at":"2025-10-16T12:48:34Z"}"#,
    )
    .expect("docs example must deserialize");
    assert_eq!(order.volume, "4");
    assert_eq!(order.price, "712");
    assert_eq!(order.trades_count, 6);
}

// Display forms for every variant — these strings go into query parameters and
// prompt text; a wrong form is a wire-format bug (P7 Display-arm completion).
#[test]
fn deposit_status_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::DepositStatus as D;
    let all = [
        (D::Submitted, "submitted"),
        (D::Rejected, "rejected"),
        (D::Accepted, "accepted"),
        (D::Suspected, "suspected"),
        (D::Fraudulent, "fraudulent"),
        (D::Processing, "processing"),
        (D::Pending, "pending"),
        (D::Canceled, "canceled"),
        (D::Review, "review"),
    ];
    for (variant, expected) in all {
        assert_eq!(variant.to_string(), expected);
    }
}

#[test]
fn withdrawal_status_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::WithdrawalStatus as W;
    let all = [
        (W::Prepared, "prepared"),
        (W::Submitted, "submitted"),
        (W::Rejected, "rejected"),
        (W::Accepted, "accepted"),
        (W::Suspected, "suspected"),
        (W::Processing, "processing"),
        (W::Pending, "pending"),
        (W::Queued, "queued"),
        (W::Succeed, "succeed"),
        (W::Canceled, "canceled"),
        (W::Failed, "failed"),
        (W::Review, "review"),
        (W::Confirming, "confirming"),
        (W::Blocked, "blocked"),
    ];
    for (variant, expected) in all {
        assert_eq!(variant.to_string(), expected);
    }
}

#[test]
fn sort_order_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::SortOrder as S;
    assert_eq!(S::Desc.to_string(), "DESC");
    assert_eq!(S::Asc.to_string(), "ASC");
}

#[test]
fn asset_type_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::AssetType as A;
    assert_eq!(A::Fiat.to_string(), "fiat");
    assert_eq!(A::Coin.to_string(), "coin");
    assert_eq!(A::Unknown.to_string(), "unknown");
}

#[test]
fn string_bool_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::StringBool as B;
    assert_eq!(B::True.to_string(), "true");
    assert_eq!(B::False.to_string(), "false");
}

#[test]
fn deposit_type_display_forms() {
    use single_tenant_crypto_exchange_mcp_server::types::DepositType as D;
    assert_eq!(D::Coin.to_string(), "coin");
    assert_eq!(D::Fiat.to_string(), "fiat");
    assert_eq!(D::Unknown.to_string(), "unknown");
}

// ── lenient-visitor error arms (coverage campaign Phase 1) ──────────────
// The count / opt-string / DecimalNumber deserializers' ERROR paths plus
// the float-rounding success path. The non-finite visit_f64 guard is
// deliberately NOT probed: serde_json cannot emit NaN/∞, so that arm is
// defensive-only and stays uncovered by design.

use serde::Deserialize;
use single_tenant_crypto_exchange_mcp_server::types::DecimalNumber;
use single_tenant_crypto_exchange_mcp_server::types::decimal::{
    count_from_number_or_string, opt_string_from_number_or_string,
};

#[derive(Debug, Deserialize)]
struct CountProbe {
    #[serde(deserialize_with = "count_from_number_or_string")]
    n: i64,
}

#[derive(Debug, Deserialize)]
struct OptStringProbe {
    #[serde(deserialize_with = "opt_string_from_number_or_string")]
    v: Option<String>,
}

// DecimalNumber implements Deserialize directly — no probe struct needed
// (and none possible without a dead-field warning: the *_err paths never
// read the field, and dead-code analysis ignores the derived Debug).

#[test]
fn decimal_number_visitor_rejects_garbage_and_empty_strings() {
    // The visitor's custom text is "invalid decimal number: {v}" — asserted
    // verbatim (quoted from decimal.rs visit_str/visit_f64), not paraphrased.
    for bad in ["garbage", ""] {
        let err =
            serde_json::from_value::<DecimalNumber>(serde_json::json!(bad)).expect_err("non-numeric strings must fail");
        assert!(err.to_string().contains("invalid decimal number"), "got: {err}");
    }
}

fn count_err(value: serde_json::Value) -> String {
    serde_json::from_value::<CountProbe>(value)
        .expect_err("garbage counts must fail deserialization")
        .to_string()
}

#[test]
fn count_visitor_rejects_garbage_strings() {
    let err = count_err(serde_json::json!({ "n": "garbage" }));
    assert!(err.contains("invalid count"), "got: {err}");
}

#[test]
fn count_visitor_rejects_empty_strings() {
    let err = count_err(serde_json::json!({ "n": "" }));
    assert!(err.contains("invalid count"), "got: {err}");
}

#[test]
fn count_visitor_rejects_u64_overflow() {
    // u64::MAX parses as a JSON number but cannot narrow to i64 — the
    // documented "count out of range" arm of visit_u64.
    let err = count_err(serde_json::json!({ "n": u64::MAX }));
    assert!(err.contains("out of range"), "got: {err}");
}

#[test]
fn count_visitor_rounds_float_counts() {
    let p: CountProbe =
        serde_json::from_value(serde_json::json!({ "n": 1.6 })).expect("float counts round via Decimal");
    assert_eq!(p.n, 2);
}

#[test]
fn opt_string_visitor_maps_null_number_and_float_forms() {
    let none: OptStringProbe = serde_json::from_value(serde_json::json!({ "v": null })).expect("null → None");
    assert_eq!(none.v, None);
    let num: OptStringProbe = serde_json::from_value(serde_json::json!({ "v": 7 })).expect("int → stringified");
    assert_eq!(num.v, Some("7".to_string()));
    let float: OptStringProbe =
        serde_json::from_value(serde_json::json!({ "v": 1.25 })).expect("float → shortest-repr string");
    assert_eq!(float.v, Some("1.25".to_string()));
}

#[test]
fn decimal_string_to_decimal_rejects_garbage() {
    use single_tenant_crypto_exchange_mcp_server::types::DecimalString;
    let ds = DecimalString("not-a-number".to_string());
    assert!(ds.to_decimal().is_err(), "parse failure must surface as Err, not panic");
}

// ── the id deserializers + the u64 integer form ─────────────────────

use single_tenant_crypto_exchange_mcp_server::types::decimal::{
    id_from_number_or_string, id_string_from_number_or_string,
};

#[derive(Debug, Deserialize)]
struct IdStringProbe {
    #[serde(deserialize_with = "id_string_from_number_or_string")]
    v: String,
}

#[derive(Debug, Deserialize)]
struct IdProbe {
    #[serde(deserialize_with = "id_from_number_or_string")]
    v: i64,
}

#[test]
fn id_string_visitor_maps_string_int_and_u64_forms() {
    let s: IdStringProbe =
        serde_json::from_value(serde_json::json!({ "v": "B1C5F3" })).expect("hex string ids pass through");
    assert_eq!(s.v, "B1C5F3");
    let n: IdStringProbe = serde_json::from_value(serde_json::json!({ "v": 7 })).expect("ints stringify");
    assert_eq!(n.v, "7");
    let wide: IdStringProbe =
        serde_json::from_value(serde_json::json!({ "v": u64::MAX })).expect("u64 ids stringify exactly");
    assert_eq!(wide.v, "18446744073709551615", "no float64 corruption");
}

#[test]
fn id_visitor_maps_int_string_hex_and_wide_u64_forms() {
    let i: IdProbe = serde_json::from_value(serde_json::json!({ "v": 7 })).expect("int id");
    assert_eq!(i.v, 7);
    let s: IdProbe = serde_json::from_value(serde_json::json!({ "v": "42" })).expect("numeric string id");
    assert_eq!(s.v, 42);
    // The hex fallback arm (source: i64::from_str_radix(s, 16)) — "ff" is hex 255.
    let hex: IdProbe =
        serde_json::from_value(serde_json::json!({ "v": "ff" })).expect("hex string ids parse via radix");
    assert_eq!(hex.v, 255);
    let wide: IdProbe = serde_json::from_value(serde_json::json!({ "v": 4294967296_u64 })).expect("u64-beyond-i32 id");
    assert_eq!(wide.v, 4294967296);
    // The u64 overflow arm — exact source text: E::custom("id out of range").
    let err = serde_json::from_value::<IdProbe>(serde_json::json!({ "v": u64::MAX }))
        .expect_err("u64::MAX cannot narrow to i64");
    assert!(err.to_string().contains("id out of range"), "got: {err}");
}

#[test]
fn decimal_number_accepts_u64_integers_exactly() {
    let v: DecimalNumber = serde_json::from_value(serde_json::json!(u64::MAX)).expect("u64 integers are exact");
    assert_eq!(v.to_decimal().to_string(), "18446744073709551615");
}

// ── remaining visitor type-dispatch arms ────────────────────────────
// The uncovered 17 functions (67.92% → target ~90%) break down as:
// (a) opt_string's visit_str (plain-string passthrough) + visit_u64
//     (u64-range numbers) — neither is reached by the Phase 2 probes
// (b) count's visit_str SUCCESS path ("2.7" → 3 — Phase 2 only tested
//     the ERROR arms for strings) + visit_i64 explicit (struct tests
//     exercise it indirectly, but not via the direct probe)
// (c) all 5 expecting() methods — each fires only when serde encounters
//     a JSON type no visit_* arm handles (bool, array, map); the message
//     text is the visitor's own `expecting` string, asserted verbatim

#[test]
fn opt_string_visitor_maps_string_and_wide_u64_forms() {
    // visit_str: a plain string passes through (the Phase 2 probes tested
    // null/int/float but not the direct-string shape).
    let s: OptStringProbe = serde_json::from_value(serde_json::json!({ "v": "82805402" })).expect("string passthrough");
    assert_eq!(s.v, Some("82805402".to_string()));
    // visit_u64: a u64-range number stringifies exactly — the live
    // confirmations/block_number values could exceed i64.
    let wide: OptStringProbe = serde_json::from_value(serde_json::json!({ "v": u64::MAX })).expect("u64 stringify");
    assert_eq!(wide.v, Some("18446744073709551615".to_string()));
}

#[test]
fn count_visitor_accepts_decimal_string_counts() {
    // visit_str success path: a decimal-string count rounds via Decimal
    // ("2.7" → 3). Phase 2 exercised only the garbage/empty error arms.
    let p: CountProbe = serde_json::from_value(serde_json::json!({ "n": "2.7" })).expect("decimal-string counts round");
    assert_eq!(p.n, 3);
}

#[test]
fn count_visitor_accepts_plain_integers_directly() {
    // visit_i64 via the direct probe: the struct-level tests exercise it
    // through Order/Kline deserialization, but the probe makes it explicit.
    let p: CountProbe = serde_json::from_value(serde_json::json!({ "n": 5 })).expect("int counts pass through");
    assert_eq!(p.n, 5);
}

// ── expecting() methods: type-mismatch errors with the visitor's own text ──

#[test]
fn decimal_number_visitor_rejects_booleans() {
    let err = serde_json::from_value::<DecimalNumber>(serde_json::json!(true))
        .expect_err("bool is not a JSON number or numeric string");
    assert!(
        err.to_string().contains("a JSON number or a numeric string"),
        "got: {err}"
    );
}

#[test]
fn count_visitor_rejects_booleans() {
    let err = count_err(serde_json::json!({ "n": true }));
    assert!(err.contains("an integer or a decimal-string count"), "got: {err}");
}

#[test]
fn opt_string_visitor_rejects_booleans() {
    let err = serde_json::from_value::<OptStringProbe>(serde_json::json!({ "v": true }))
        .expect_err("bool is not a string, number, or null")
        .to_string();
    assert!(err.contains("a string, a number, or null"), "got: {err}");
}

#[test]
fn id_visitor_rejects_booleans() {
    let err = serde_json::from_value::<IdProbe>(serde_json::json!({ "v": true }))
        .expect_err("bool is not an integer or ID string")
        .to_string();
    assert!(err.contains("an integer or an ID string"), "got: {err}");
}

#[test]
fn id_string_visitor_rejects_booleans() {
    let err = serde_json::from_value::<IdStringProbe>(serde_json::json!({ "v": true }))
        .expect_err("bool is not an identifier string or number")
        .to_string();
    assert!(err.contains("an identifier string or number"), "got: {err}");
}
