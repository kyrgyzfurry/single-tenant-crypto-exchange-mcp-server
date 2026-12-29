use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::exchange::endpoints;
use crate::types::*;
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_i64, query_param_val};
use crate::utils::validators::{validate_asset_id, validate_kline_period, validate_limit, validate_symbol};

#[tool_router(router = public_router, vis = "pub")]
impl TokenSpotServer {
    // ========== PUBLIC TOOLS ==========

    #[tool(
        name = "tokenspot_get_markets",
        description = "Get a list of all available trading markets on TokenSpot exchange.

Returns market symbols, trading pairs, and price/tick information.
No authentication required — this is a public endpoint.
Use this to discover valid symbol values (e.g., 'btcusd', 'ethusd') before querying other endpoints.

Example: List all pairs, then pick a symbol for tokenspot_get_depth or tokenspot_get_kline.",
        annotations(
            title = "Get Markets",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_markets(&self) -> Result<Json<MarketListResult>, McpError> {
        tool_call!(self.client, public_get, endpoints::MARKETS, &[], Vec<Market>, |d| {
            MarketListResult { markets: d }
        })
    }

    #[tool(
        name = "tokenspot_get_market_trades",
        description = "Get recent market trades for a trading pair.

Returns publicly visible trades executed on the spot market. Useful for analyzing recent trading activity and price movements.
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.

Example: Get last 50 trades for BTC/USDT: symbol='btcusdt', pagination.limit=50",
        annotations(
            title = "Get Market Trades",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_market_trades(
        &self,
        Parameters(params): Parameters<MarketTradesParams>,
    ) -> Result<Json<MarketTradeListResult>, McpError> {
        validate_symbol(&params.symbol)?;
        validate_limit(params.pagination.limit)?;
        let q = build_query(vec![
            query_param("symbol", &Some(params.symbol)),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        tool_call!(
            self.client,
            public_get,
            endpoints::SPOT_MARKET_TRADES,
            &q,
            Vec<MarketTrade>,
            |d| MarketTradeListResult { trades: d }
        )
    }

    #[tool(
        name = "tokenspot_get_depth",
        description = "Get order book depth (asks/bids) for a trading pair.

Returns current buy (bids) and sell (asks) orders in the order book. Use for analyzing market liquidity and supply/demand.

Example: Get order book for BTC/USDT: symbol='btcusdt'",
        annotations(
            title = "Get Depth",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_depth(
        &self,
        Parameters(params): Parameters<SymbolParams>,
    ) -> Result<Json<Depth>, McpError> {
        validate_symbol(&params.symbol)?;
        let q = vec![query_param_val("symbol", &params.symbol)];
        tool_call!(self.client, public_get, endpoints::SPOT_DEPTH, &q, Depth, |d| d)
    }

    #[tool(
        name = "tokenspot_get_kline",
        description = "Get candlestick/kline chart data for a trading pair.

Returns OHLCV data (open, high, low, close, volume) for technical analysis.
Use period parameter for timeframe. Valid period values (in minutes): 1, 5, 15, 30, 60 (1hr), 120, 240 (4hr), 360, 720, 1440 (daily), 4320, 10080 (weekly).
⚠️ Live-API quirk: the upstream ignores `limit` on this endpoint and returns ~100 candles regardless — bound your result with `time_from`/`time_to` instead. The parameter is still validated and forwarded.
Numeric fields (close, high, low, open, volume) are serialized as decimal strings for exact precision. Cast to a decimal type (e.g., BigDecimal, Decimal) before arithmetic.

Example: Get daily BTC/USDT candles for the last 30 periods: symbol='btcusdt', period=1440, limit=30",
        annotations(
            title = "Get Kline",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_kline(
        &self,
        Parameters(params): Parameters<KlineParams>,
    ) -> Result<Json<KlineListResult>, McpError> {
        validate_symbol(&params.symbol)?;
        validate_limit(params.limit)?;
        validate_kline_period(params.period)?;
        let q = build_query(vec![
            query_param("symbol", &Some(params.symbol)),
            query_param_i64("period", &params.period),
            query_param_i64("time_from", &params.time_from),
            query_param_i64("time_to", &params.time_to),
            query_param_i64("limit", &params.limit),
        ]);
        tool_call!(self.client, public_get, endpoints::SPOT_KLINE, &q, Vec<Kline>, |d| {
            KlineListResult { klines: d }
        })
    }

    #[tool(
        name = "tokenspot_get_kline_pending",
        description = "Get candlesticks with pending (incomplete) current period data.

Like tokenspot_get_kline but includes the currently forming candle with pending trades. Useful for real-time analysis.
Valid period values (in minutes): 1, 5, 15, 30, 60 (1hr), 120, 240 (4hr), 360, 720, 1440 (daily), 4320, 10080 (weekly).
⚠️ Live-API quirk: the upstream ignores `limit` on the kline endpoints and returns ~100 candles regardless — bound your result with `time_from`/`time_to` instead. The parameter is still validated and forwarded.
Numeric fields (close, high, low, open, volume) are serialized as decimal strings for exact precision. Cast to a decimal type (e.g., BigDecimal, Decimal) before arithmetic.

Example: Get pending 1-hour candle for BTC/USDT: symbol='btcusdt', period=60, trade_id=0",
        annotations(
            title = "Get Kline Pending",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_kline_pending(
        &self,
        Parameters(params): Parameters<KlinePendingParams>,
    ) -> Result<Json<KlinePending>, McpError> {
        validate_symbol(&params.symbol)?;
        validate_limit(params.limit)?;
        validate_kline_period(params.period)?;
        let q = build_query(vec![
            query_param("symbol", &Some(params.symbol)),
            query_param_i64("trade_id", &Some(params.trade_id)),
            query_param_i64("period", &params.period),
            query_param_i64("time_from", &params.time_from),
            query_param_i64("time_to", &params.time_to),
            query_param_i64("limit", &params.limit),
        ]);
        tool_call!(
            self.client,
            public_get,
            endpoints::SPOT_KLINE_PENDING,
            &q,
            KlinePending,
            |d| d
        )
    }

    #[tool(
        name = "tokenspot_get_assets",
        description = "List supported currencies/assets on TokenSpot.

Returns all tradeable currencies with their types, IDs, and deposit/withdrawal capabilities.
Filter by type: 'coin' for cryptocurrencies, 'fiat' for fiat currencies.

Example: Get only cryptocurrencies: type='coin'",
        annotations(
            title = "Get Assets",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_assets(
        &self,
        Parameters(params): Parameters<AssetTypeParams>,
    ) -> Result<Json<AssetListResult>, McpError> {
        let q = build_query(vec![query_param_display("type", &params.r#type)]);
        tool_call!(self.client, public_get, endpoints::ASSET_LIST, &q, Vec<Asset>, |d| {
            AssetListResult { assets: d }
        })
    }

    #[tool(
        name = "tokenspot_get_asset_info",
        description = "Get details for a specific currency by its ID.

Returns currency name, type, network info, and deposit/withdrawal settings.
Asset IDs must be lowercase per TokenSpot API convention (e.g., 'btc', not 'BTC').

Example: Get BTC info: id='btc'",
        annotations(
            title = "Get Asset Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_asset_info(
        &self,
        Parameters(params): Parameters<AssetIdParams>,
    ) -> Result<Json<Asset>, McpError> {
        validate_asset_id(&params.id)?;
        let q = vec![query_param_val("id", &params.id)];
        tool_call!(self.client, public_get, endpoints::ASSET_INFO, &q, Asset, |d| d)
    }

    #[tool(
        name = "tokenspot_get_blockchains",
        description = "List supported blockchain networks for crypto deposits/withdrawals.

Returns network names, confirmation requirements, and fee structures.
Use before creating deposit addresses or withdrawals to select the correct chain.

Example: List networks, then pass the matching chain name to tokenspot_create_deposit_address.",
        annotations(
            title = "Get Blockchains",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_blockchains(&self) -> Result<Json<BlockchainListResult>, McpError> {
        tool_call!(
            self.client,
            public_get,
            endpoints::ASSET_BLOCKCHAINS,
            &[],
            Vec<Blockchain>,
            |d| BlockchainListResult { blockchains: d }
        )
    }

    #[tool(
        name = "tokenspot_get_withdraw_fees",
        description = "Get current cryptocurrency withdrawal fees.

Returns per-currency withdrawal fees for all supported coins. Use before initiating a withdrawal to estimate costs.

The fee is charged on top of a withdrawal's `amount`: the recipient receives `amount` while the balance is debited `amount + fee`.

Example: Look up the BTC withdrawal fee before calling tokenspot_create_withdrawal.",
        annotations(
            title = "Get Withdraw Fees",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_withdraw_fees(&self) -> Result<Json<WithdrawFeeListResult>, McpError> {
        tool_call!(
            self.client,
            public_get,
            endpoints::WITHDRAW_FEES_CRYPTO,
            &[],
            Vec<WithdrawFee>,
            |d| WithdrawFeeListResult { fees: d }
        )
    }

    #[tool(
        name = "tokenspot_get_server_time",
        description = "Get the TokenSpot server timestamp.

Returns current server time as an ISO-8601 string (e.g. '2026-10-29T20:06:53+00:00' — live-observed; the docs say milliseconds but the wire returns ISO-8601). Useful for debugging time sync issues or validating API connectivity.

Example: Sanity-check connectivity and clock skew before signed requests.",
        annotations(
            title = "Get Server Time",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_server_time(&self) -> Result<Json<ServerTimeResult>, McpError> {
        tool_call!(self.client, public_get, endpoints::SYSTEM_TIMESTAMP, &[], String, |d| {
            ServerTimeResult { server_time: d }
        })
    }

    #[tool(
        name = "tokenspot_get_client_ip",
        description = "Get your client IP address as seen by the TokenSpot server.

Useful for IP whitelist configuration and network troubleshooting.

Example: Fetch the outbound IP to add to an API-key allow-list.",
        annotations(
            title = "Get Client IP",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_client_ip(&self) -> Result<Json<ClientIpResult>, McpError> {
        tool_call!(self.client, public_get, endpoints::SYSTEM_IP, &[], String, |d| {
            ClientIpResult { client_ip: d }
        })
    }
}
