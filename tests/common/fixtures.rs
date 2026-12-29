//! The fixture table — the single source of truth for canned upstream bodies,
//! shaped by the README "API Type Inconsistencies" drift table. When the drift
//! table changes, THIS table changes in the same PR — nowhere else.

/// A canned response blueprint.
#[derive(Debug, Clone, Copy)]
pub struct Blueprint {
    pub status: u16,
    pub body: &'static str,
}

impl Blueprint {
    /// 200 OK with a JSON body.
    pub fn ok(body: &'static str) -> Self {
        Self { status: 200, body }
    }

    /// A non-2xx status carrying a TokenSpot-shaped error envelope — the same
    /// shape the live API's error responses take, so client parse paths are
    /// exercised for real.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            body: r#"{"error":{"code":"scripted.error","message":"scripted response"}}"#,
        }
    }
    /// Infrastructure-style failure (gateway/proxy): a NON-JSON body. The client's
    /// `process_response` can't parse an envelope, so it synthesizes the retryable
    /// `HTTP {status}` Api code — the shape real 5xx/429 outages produce. Contrast
    /// `status()`: a well-formed envelope on the same HTTP status is a deliberate
    /// application-level error and is NOT retried (pinned by test).
    /// (Unused in some per-binary suites — `common/` compiles per test target.)
    #[allow(dead_code)]
    pub fn gateway(status: u16) -> Self {
        Self {
            status,
            body: "<html><body>Bad Gateway</body></html>",
        }
    }
}

/// Two markets, lowercase symbols/units — the convention every validator
/// enforces and completions rely on.
const MARKETS: &str = r#"[
    {"symbol":"btcusd","name":"BTC/USD","ask_unit":"usd","bid_unit":"btc","min_ask":"0.000001","min_bid":"0.000001","maker_fee":"0.1","taker_fee":"0.1"},
    {"symbol":"usdtkgs","name":"USDT/KGS","ask_unit":"kgs","bid_unit":"usdt","min_ask":"0.01","min_bid":"0.01","maker_fee":"0.1","taker_fee":"0.1"}
]"#;

/// Drift row 1 (README): docs claim a numeric `id`; the live wire sends hex
/// strings. BOTH shapes ride this fixture — the lenient id visitor
/// must absorb each, stringifying numeric forms verbatim.
const MARKET_TRADES: &str = r#"[
    {"id":"5F471E0A1B2C3D","price":"65000.50","amount":"0.001","total":"65.00505","symbol":"btcusd","created_at":"2026-09-11T13:00:09Z"},
    {"id":42,"price":"64999.00","amount":"0.002","total":"129.998","symbol":null,"created_at":"2026-09-11T12:59:44Z"}
]"#;

/// Order book with decimal STRINGS (live wire form) — the tool passes them
/// through unchanged for exact-precision consumers.
const DEPTH: &str = r#"{"timestamp":1781098253,"asks":[{"price":"65100.00","volume":"0.500","amount":"32550.00"}],"bids":[{"price":"64900.00","volume":"0.250","amount":"16225.00"}]}"#;

/// Mixed wire forms BY DESIGN: candle 1 uses decimal strings,
/// candle 2 uses JSON numbers — the lenient `DecimalNumber` visitor must
/// absorb both, keeping "0.1" exact and normalizing 64200.5 via shortest-repr.
const KLINE: &str = r#"[
    {"close":"0.1","high":"65100.00","low":"64800.00","open":"65000.50","time":1781097600,"volume":"12.345"},
    {"close":64200.5,"high":64300,"low":64100,"open":64200,"time":1781094000,"volume":8}
]"#;

const KLINE_PENDING: &str = r#"{"k":[{"close":"65000.50","high":"65100.00","low":"64800.00","open":"64900.00","time":1781097600,"volume":"12.345"}],"trades":[{"id":"5F471E0A1B2C3D"}]}"#;

/// A coin asset carrying one chain (only required Chain fields) plus a fiat
/// asset with an empty chain list.
const ASSETS: &str = r#"[
    {"id":"btc","symbol":"BTC","chains":[{"withdraw_fee":"0.00005","title":"Bitcoin","deposit_status":"active","withdraw_status":"active","blockchain":"bitcoin","min_deposit_amount":"0.0001","min_withdraw_amount":"0.0002"}],"type":"coin","precision":8},
    {"id":"usd","symbol":"USD","chains":[],"type":"fiat","precision":2}
]"#;

/// Deliberately carries an UNDOCUMENTED extra field (`can_withdraw`) — the
/// live API returned richer payloads than the docs; response
/// structs must absorb unknown fields silently.
const ASSET_INFO: &str = r#"{"id":"btc","symbol":"BTC","chains":[{"withdraw_fee":"0.00005","title":"Bitcoin","deposit_status":"active","withdraw_status":"active","blockchain":"bitcoin","min_deposit_amount":"0.0001","min_withdraw_amount":"0.0002"}],"type":"coin","precision":8,"can_withdraw":true}"#;

const BLOCKCHAINS: &str = r#"[{"key":"bitcoin","explorer_transaction":"https://blockchair.com/bitcoin/transaction/","explorer_address":"https://blockchair.com/bitcoin/address/","min_confirmations":2,"hold_timeout_minutes":30}]"#;

const WITHDRAW_FEES: &str =
    r#"[{"currency":"btc","min_amount":"0.0002","fee":[{"type":"complex","value":"0.00005"}]}]"#;

// ── Private (auth-required) endpoints ───────────────────────────────
// Numeric catalog ids (FiatMethod.id) stay NUMBERS by the documented id
// boundary rule; large opaque ids ride as hex strings per the drift table.

const API_KEY_INFO: &str = r#"{"uid":"test-key-uid","name":"Lotlux-Namfix-8274","network_mask":"214.147.64.188/24,e6d8:e997:14e9:1a8e:f25a:6ce9:b4d2:d2c7/125","trading_permitted":true,"withdrawals_permitted":true,"p2p_permitted":false}"#;

const ACCOUNT_INFO: &str = r#"{"uid":"test-key-uid","email":"user@example.test","nickname":"Fernande","balances":[{"currency":"usdt","balance":"1499.2675"}],"trading_permitted":true,"withdrawals_permitted":true,"p2p_permitted":false,"coin_withdrawals_permitted":false,"fiat_withdrawals_permitted":true}"#;

const BALANCES: &str = r#"[
    {"currency":"usdt","balance":"1499.2675","available_to_withdraw":"1499.2675"},
    {"currency":"btc","balance":"0.00123456","available_to_withdraw":"0.00123456"}
]"#;

const BALANCE: &str = r#"{"currency":"usdt","balance":"1499.2675","available_to_withdraw":"1499.2675"}"#;

const FIAT_METHODS: &str = r#"[{"id":1,"direction":"deposit","currency":"usd","title":"Bank card","min_amount":"10.00","max_amount":"100000.00","rounding":"2","fee":"1.5","fee_fixed":"0.00","fee_limit":"50.00"}]"#;

const MY_TRADES: &str = r#"[{"id":"B1C5F3FFA1B23C","order_id":"DEADBEEF000001","symbol":"btcusdt","is_maker":true,"price":"65000.50","amount":"0.001","total":"65.00505","fee":"0.000065","fee_size":"0.001","created_at":"2026-09-11T12:00:00Z","side":"bid"}]"#;

/// `trades_count` as `"1.0"` and `avg_price` as a decimal STRING — both live
/// drift rows. Status uses the snake_case response enum (`filled`).
const ORDER: &str = r#"{"id":"B1C5F3FFA1B23C","symbol":"btcusdt","remaining_volume":"0.0005","executed_volume":"0.0005","volume":"0.001","side":"buy","type":"limit","status":"filled","price":"65000.50","funds_received":"65.005","funds_fee":"0.065","trades_count":"1.0","avg_price":"65000.50","executed_amount":"0.0005","quote_amount":"65.00","created_at":"2026-09-11T12:00:00Z","updated_at":"2026-09-11T12:01:00Z"}"#;

const ORDERS: &str = r#"[{"id":"B1C5F3FFA1B23C","symbol":"btcusdt","remaining_volume":"0.0005","executed_volume":"0.0005","volume":"0.001","side":"buy","type":"limit","status":"filled","price":"65000.50","funds_received":"65.005","funds_fee":"0.065","trades_count":"1.0","avg_price":"65000.50","executed_amount":"0.0005","quote_amount":"65.00","created_at":"2026-09-11T12:00:00Z","updated_at":"2026-09-11T12:01:00Z"}]"#;

/// `/deposit_address/info` shape — `currency` is absent on this endpoint only.
const DEPOSIT_ADDRESS: &str = r#"{"id":"D56CD78863490A","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","blockchain":"tron","created_at":"2026-09-11T13:19:39.365Z"}"#;

/// `/deposit_address/last` shape — a SINGLE address object (history is the
/// array endpoint; last is not).
const DEPOSIT_ADDRESS_LAST: &str = r#"{"id":"D56CD78863490A","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","blockchain":"tron","created_at":"2026-09-11T13:19:39.365Z","currency":"usdt"}"#;

/// history/last shape — bare addresses (docs examples wrongly show URLs) that
/// the tool layer must MASK before returning (first4...last3 for crypto).
const DEPOSIT_ADDRESSES: &str = r#"[
    {"id":"D56CD78863490A","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","blockchain":"tron","created_at":"2026-09-11T13:19:39.365Z","currency":"usdt"},
    {"id":"87F989FB59447E","address":"0x61d894a142adaecf7654e0b6fb4e2722ec07188a","blockchain":"ethereum","created_at":"2026-08-24T17:29:38.916Z","currency":"usdt"}
]"#;

/// `block_number`/`confirmations` as JSON NUMBERS (live drift rows 5–6); the
/// fiat row exercises type-aware address masking (first6...last4).
const DEPOSITS: &str = r#"[
    {"id":"DEADBEF0000001","currency":"usdt","type":"coin","amount":"100.00","fee":"0.00","txid":"0xabc123def4567890abc123def4567890abc123def","block_number":82805402,"confirmations":82240449,"status":"succeed","chain":"tron","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","created_at":"2026-09-10T10:00:00Z","completed_at":"2026-09-10T10:05:00Z"},
    {"id":"DEADBEF0000002","currency":"usd","type":"fiat","amount":"500.00","fee":"2.50","txid":null,"status":"succeed","address":"4111111111111111","created_at":"2026-09-09T10:00:00Z"}
]"#;

const DEPOSIT: &str = r#"{"id":"DEADBEF0000001","currency":"usdt","type":"coin","amount":"100.00","fee":"0.00","txid":"0xabc123def4567890abc123def4567890abc123def","block_number":82805402,"confirmations":82240449,"status":"succeed","chain":"tron","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","created_at":"2026-09-10T10:00:00Z","completed_at":"2026-09-10T10:05:00Z"}"#;

const WITHDRAWAL: &str = r#"{"id":"FEEDFACE000001","currency":"usdt","amount":"50.00","fee":"1.00","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","status":"succeed","chain":"tron","txid":"0xfeedbeefcafe0000feedbeefcafe0000feedbeef","block_number":82805500,"created_at":"2026-09-11T09:00:00Z","updated_at":"2026-09-11T09:10:00Z"}"#;

const WITHDRAWALS: &str = r#"[{"id":"FEEDFACE000001","currency":"usdt","amount":"50.00","fee":"1.00","address":"TJGdkmFwMTZ5CZuWaqBwTLUskRaHFqmzsw","status":"succeed","chain":"tron","txid":"0xfeedbeefcafe0000feedbeefcafe0000feedbeef","block_number":82805500,"created_at":"2026-09-11T09:00:00Z","updated_at":"2026-09-11T09:10:00Z"}]"#;

/// Codes read back VERBATIM (unmasked `code` — masking applies at create-time
/// only; this fixture pins that deliberate asymmetry). `client_id` rides per
/// the docs (present on all five /code/* endpoints) and is PII-masked by the
/// tool layer.
const CODE: &str = r#"{"id":"CODE0000000001","code":"TS-AAAA-BBBB-CCCC-DDDD","client_id":"59262577580","currency":"usdt","amount":"25.00","used":false,"created_at":"2026-09-11T08:00:00Z"}"#;

const CODES: &str = r#"[{"id":"CODE0000000001","code":"TS-AAAA-BBBB-CCCC-DDDD","client_id":"59262577580","currency":"usdt","amount":"25.00","used":false,"created_at":"2026-09-11T08:00:00Z"},{"id":"CODE0000000002","code":"PEDCZ***************","client_id":"86811511654","currency":"uyu","amount":"9.50","used":true,"created_at":"2026-01-28T19:49:41Z"}]"#;

const CODE_FEES: &str = r#"[{"currency":"usdt","withdraw_fee":"1.00","deposit_fee":"0.00"}]"#;

/// The fixture router — layer 4 of the mock's middleware pipeline, and the
/// fallback truth behind the sequence/override layers.
// Docs' own place-order example — numbers for volume/price (the docs-vs-live divergence
// Order's lenient fields absorb). Kept verbatim as the canonical docs-shape fixture.
const ORDER_DOCS_EXAMPLE: &str = r#"{"id":"468","client_order_id":"7055855","symbol":"solisk","remaining_volume":"9.4","executed_volume":"0.8","volume":4,"side":"buy","type":"limit","status":"partially_filled","price":712,"funds_received":"0.5","funds_fee":"0.3","trades_count":6,"avg_price":1,"executed_amount":"0.7","quote_amount":"0.1","created_at":"2025-10-16T12:48:34Z","updated_at":"2025-10-16T12:48:34Z"}"#;
// cancel_all response: array with ask/bid sides and the short "cancel" status
// (OrderStatus's `#[serde(other)] Unknown` absorbs the latter at tool level).
const ORDERS_CANCELLED: &str = r#"[{"id":"973","client_order_id":"9377053","symbol":"ltcxbc","remaining_volume":"7.4","executed_volume":"0.4","volume":"5.1","side":"ask","type":"limit","status":"cancel","price":"4.6","funds_received":"0.6","funds_fee":"0.8","trades_count":1,"avg_price":5,"executed_amount":"0.7","quote_amount":"0.7","created_at":"2026-03-30T00:58:20Z","updated_at":"2026-06-05T16:48:00Z"},{"id":"974","symbol":"ltcxbc","remaining_volume":"0","executed_volume":"1.0","volume":"1.0","side":"bid","type":"market","status":"cancel","price":"4.5","funds_received":"0","funds_fee":"0","trades_count":0,"avg_price":"4.5","executed_amount":"1.0","quote_amount":"4.5","created_at":"2026-03-30T01:00:00Z","updated_at":"2026-06-05T16:48:00Z"}]"#;
// Create response carries the full code + fee; the tool masks `code` (first5+stars).
const CODE_CREATED: &str = r#"{"id":"CODE0000000002","code":"MXUKMABCDEFGHIJKLMNO","client_id":"63778697127","currency":"huf","amount":"20.4992","used":false,"fee":"0.5","created_at":"2026-09-11T14:00:00Z"}"#;

pub fn route(path: &str) -> Blueprint {
    match path {
        // The live endpoint returns a BARE JSON string; the tool deserializes `String`.
        "/system/timestamp" => Blueprint::ok(r#""1781098253000""#),
        "/system/ip" => Blueprint::ok(r#""203.0.113.7""#), // TEST-NET-3, docs-safe
        "/markets" => Blueprint::ok(MARKETS),
        "/spot/depth" => Blueprint::ok(DEPTH),
        "/spot/kline" => Blueprint::ok(KLINE),
        "/spot/kline_pending" => Blueprint::ok(KLINE_PENDING),
        "/spot/market_trades" => Blueprint::ok(MARKET_TRADES),
        "/asset/list" => Blueprint::ok(ASSETS),
        "/asset/info" => Blueprint::ok(ASSET_INFO),
        "/asset/blockchains" => Blueprint::ok(BLOCKCHAINS),
        "/withdraw/fees_crypto" => Blueprint::ok(WITHDRAW_FEES),
        // ── private (auth) endpoints ──
        "/account/api_key" => Blueprint::ok(API_KEY_INFO),
        "/account/info" => Blueprint::ok(ACCOUNT_INFO),
        "/asset/balance_list" => Blueprint::ok(BALANCES),
        "/asset/balance" => Blueprint::ok(BALANCE),
        "/asset/methods_fiat" => Blueprint::ok(FIAT_METHODS),
        "/spot/my_trades" => Blueprint::ok(MY_TRADES),
        "/spot/order_info" => Blueprint::ok(ORDER),
        "/spot/order_history" => Blueprint::ok(ORDERS),
        "/deposit_address/info" => Blueprint::ok(DEPOSIT_ADDRESS),
        "/deposit_address/history" => Blueprint::ok(DEPOSIT_ADDRESSES),
        "/deposit_address/last" => Blueprint::ok(DEPOSIT_ADDRESS_LAST),
        "/deposit/history" => Blueprint::ok(DEPOSITS),
        "/deposit/info" => Blueprint::ok(DEPOSIT),
        "/withdraw/info" => Blueprint::ok(WITHDRAWAL),
        "/withdraw/history" => Blueprint::ok(WITHDRAWALS),
        "/code/fees" => Blueprint::ok(CODE_FEES),
        "/code/details" => Blueprint::ok(CODE),
        "/code/history" => Blueprint::ok(CODES),
        // POST endpoints (destructive request-shape proofs)
        "/spot/order" => Blueprint::ok(ORDER_DOCS_EXAMPLE),
        "/spot/cancel_order" => Blueprint::ok(ORDER_DOCS_EXAMPLE),
        "/spot/cancel_all" => Blueprint::ok(ORDERS_CANCELLED),
        "/code/create" => Blueprint::ok(CODE_CREATED),
        "/code/deposit" => Blueprint::ok(CODE),
        "/code/cancel" => Blueprint::ok(CODE),
        "/withdraw/coin/create" => Blueprint::ok(WITHDRAWAL),
        "/deposit_address/create" => Blueprint::ok(DEPOSIT_ADDRESS_LAST),
        _ => Blueprint::status(404), // drift-shaped error envelope
    }
}
