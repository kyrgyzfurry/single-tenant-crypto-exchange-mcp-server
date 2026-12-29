use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::exchange::endpoints;
use crate::types::*;
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_i64, query_param_val};
use crate::utils::validators::{validate_currency, validate_positive_decimal, validate_symbol};

/// Shared guard for tools that look up an order by exchange ID or client ID
///: at least one must be present, and neither may be an empty
/// string — `build_query` silently drops empty values, which would otherwise
/// send the request with no identifier at all.
fn require_id_or_client_order_id(params: &OrderIdParams) -> Result<(), McpError> {
    if params.id.is_none() && params.client_order_id.is_none() {
        return Err(McpError::invalid_params(
            "Either 'id' or 'client_order_id' must be provided".to_string(),
            None,
        ));
    }
    if let Some(ref id) = params.id
        && id.is_empty()
    {
        return Err(McpError::invalid_params(
            "id cannot be an empty string".to_string(),
            None,
        ));
    }
    if let Some(ref id) = params.client_order_id
        && id.is_empty()
    {
        return Err(McpError::invalid_params(
            "client_order_id cannot be an empty string".to_string(),
            None,
        ));
    }
    Ok(())
}

#[tool_router(router = trading_router, vis = "pub")]
impl TokenSpotServer {
    // ========== TRADING TOOLS ==========

    #[tool(
        name = "tokenspot_get_my_trades",
        description = "Get your personal trade history (auth required).

Returns your executed trades with pagination support. Filter by trading pair symbol and time range.
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.
When providing `symbol`, it must be lowercase (e.g., 'btcusd', not 'BTCUSD').
Note: the `side` field returns 'sell' or 'buy' (not 'ask'/'bid').

Example: Get last 20 trades for BTC/USD: symbol='btcusd', pagination.limit=20",
        annotations(
            title = "Get My Trades",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_my_trades(
        &self,
        Parameters(params): Parameters<MyTradesParams>,
    ) -> Result<Json<MyTradeListResult>, McpError> {
        if let Some(ref symbol) = params.symbol {
            validate_symbol(symbol)?;
        }
        let q = build_query(vec![
            query_param("symbol", &params.symbol),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        tool_call!(
            self.client,
            private_get,
            endpoints::SPOT_MY_TRADES,
            &q,
            Vec<MyTrade>,
            |d| { MyTradeListResult { trades: d } }
        )
    }

    #[tool(
        name = "tokenspot_place_order",
        description = "⚠️ DESTRUCTIVE: places a real order on your account — confirm every parameter with the user before calling. Verified against the live API (order placement); request/response types follow the live wire. See the repo README for details.

Place a buy or sell order on the TokenSpot spot market (auth required).

⚠️ DESTRUCTIVE ACTION: Places a real order on the exchange. Funds will be committed. Volume/side/price must be exact — orders cannot be reversed automatically.

Supports market orders (immediate execution at current price) and limit orders (execute when price reaches target).
The input `side` parameter accepts 'buy' or 'sell'. The response `side` field returns 'ask' or 'bid' (the API uses different naming for input vs. response).
The `avg_price` field is a decimal string for exact precision — cast to a decimal type before arithmetic.

Examples:
- Market buy 100 USDT of BTC: symbol='btcusdt', side='buy', type='market', volume='100', volume_unit='quote'
- Limit sell 0.01 BTC at 65000 USDT: symbol='btcusdt', side='sell', type='limit', volume='0.01', volume_unit='base', price='65000'

Notes:
- For limit orders: (buy + base volume_unit) and (sell + quote volume_unit) combinations are NOT allowed
- volume_unit='quote' means volume is in the counter currency (e.g., USDT spent)
- volume_unit='base' means volume is in the base currency (e.g., BTC amount)

⚠️ TIMEOUT WARNING: This tool has a 30-second HTTP timeout. If the API takes longer, you may receive a timeout error even though the order was successfully placed. If you get a timeout or connection error, use tokenspot_get_order_info or tokenspot_get_order_history to verify whether the order was created before retrying.

💡 IDEMPOTENCY: Providing a `client_order_id` enables automatic retry on transient errors (timeouts, connection failures). Without it, the tool will NOT retry to avoid duplicate orders.",
        annotations(title = "Place Order", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_place_order(
        &self,
        Parameters(params): Parameters<PlaceOrderParams>,
    ) -> Result<Json<Order>, McpError> {
        validate_symbol(&params.symbol)?;
        validate_positive_decimal(&params.volume, "volume")?;
        if let Some(ref price) = params.price {
            validate_positive_decimal(price, "price")?;
        }

        // Validate: limit orders require a price
        if matches!(params.r#type, crate::types::OrderType::Limit) && params.price.is_none() {
            return Err(McpError::invalid_params(
                "Price is required for limit orders".to_string(),
                None,
            ));
        }

        // Validate: limit orders have side/volume_unit constraints
        // API rejects: (buy, base) and (sell, quote) for limit orders
        if matches!(params.r#type, crate::types::OrderType::Limit) {
            match (&params.side, &params.volume_unit) {
                (OrderSide::Buy, VolumeUnit::Base) => {
                    return Err(McpError::invalid_params(
                        "Limit buy orders cannot use volume_unit 'base'. Use 'quote' instead.".to_string(),
                        None,
                    ));
                }
                (OrderSide::Sell, VolumeUnit::Quote) => {
                    return Err(McpError::invalid_params(
                        "Limit sell orders cannot use volume_unit 'quote'. Use 'base' instead.".to_string(),
                        None,
                    ));
                }
                _ => {}
            }
        }

        let mut body: Vec<(String, String)> = vec![
            query_param_val("symbol", &params.symbol),
            query_param_val("side", &params.side.to_string()),
            query_param_val("volume", &params.volume),
            query_param_val("type", &params.r#type.to_string()),
            query_param_val("volume_unit", &params.volume_unit.to_string()),
        ];
        if let Some(price) = params.price {
            body.push(query_param_val("price", &price));
        }
        let has_client_order_id = params.client_order_id.is_some();
        if let Some(ref client_order_id) = params.client_order_id {
            body.push(query_param_val("client_order_id", client_order_id));
        }
        let result = if has_client_order_id {
            // Idempotent: safe to retry with client_order_id
            self.client
                .private_post_with_retry::<Order>(endpoints::SPOT_ORDER, &body)
                .await
        } else {
            // Non-idempotent: no retry to avoid duplicate orders
            self.client.private_post::<Order>(endpoints::SPOT_ORDER, &body).await
        };
        match result {
            Ok(order) => Ok(Json::Output(rmcp::Json(order))),
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_order_info",
        description = "Get order details by ID or client_order_id (auth required).

Returns order status, filled amount, price, and other details. Provide either 'id' or 'client_order_id'.
When providing `id` or `client_order_id`, the value must not be an empty string.
Note: the `side` field returns 'ask' or 'bid' (not 'sell'/'buy'). The `avg_price` field is a decimal string for exact precision — cast to a decimal type before arithmetic.

Example: Get order by ID: id='12345'",
        annotations(
            title = "Get Order Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_order_info(
        &self,
        Parameters(params): Parameters<OrderIdParams>,
    ) -> Result<Json<Order>, McpError> {
        require_id_or_client_order_id(&params)?;
        let q = build_query(vec![
            query_param("id", &params.id),
            query_param("client_order_id", &params.client_order_id),
        ]);
        tool_call!(self.client, private_get, endpoints::SPOT_ORDER_INFO, &q, Order, |d| d)
    }

    #[tool(
        name = "tokenspot_cancel_order",
        description = "⚠️ DESTRUCTIVE: cancels a real open order — confirm the order id with the user before calling. Verified against the live API (cancellation by id); request/response types follow the live wire. See the repo README for details.

Cancel a specific open order (auth required).

⚠️ DESTRUCTIVE ACTION: Cancels a pending order. Provide either 'id' or 'client_order_id'.
The order must be in 'open' or 'partially_filled' status to be cancelled.
Note: the response `side` field returns 'ask' or 'bid' (not 'sell'/'buy'). The `avg_price` field is a decimal string for exact precision — cast to a decimal type before arithmetic.

Example: Cancel order by ID: id='12345'",
        annotations(title = "Cancel Order", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_cancel_order(
        &self,
        Parameters(params): Parameters<OrderIdParams>,
    ) -> Result<Json<Order>, McpError> {
        require_id_or_client_order_id(&params)?;
        let q = build_query(vec![
            query_param("id", &params.id),
            query_param("client_order_id", &params.client_order_id),
        ]);
        tool_call!(
            self.client,
            private_post_retry,
            endpoints::SPOT_CANCEL_ORDER,
            &q,
            Order,
            |d| d
        )
    }

    #[tool(
        name = "tokenspot_cancel_all_orders",
        description = "⚠️ DESTRUCTIVE: cancels every matching open order — an empty filter means ALL of them; confirm the scope with the user before calling. Verified against the live API (cancel-all); request/response types follow the live wire. See the repo README for details.

Cancel all open orders, optionally filtered by symbol, currency, or side (auth required).

⚠️ DESTRUCTIVE ACTION: Cancels ALL matching open orders. Use filters to limit scope.
Filters are optional — calling without filters cancels ALL open orders.
The input `side` filter accepts 'buy' or 'sell'. The response `side` field returns 'ask' or 'bid'. The `avg_price` field in each order is a decimal string — cast to a decimal type before arithmetic.

Examples (the empty-filter case first, unmissable):
- Cancel EVERY open order on the account (no scope at all): omit all params
- Cancel all BTC/USDT orders: symbol='btcusdt'
- Cancel all BTC/USDT sell orders: symbol='btcusdt', side='sell'
- Cancel all USDT-denominated sell orders: currency='usdt', side='sell'",
        annotations(title = "Cancel All Orders", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_cancel_all_orders(
        &self,
        Parameters(params): Parameters<CancelAllParams>,
    ) -> Result<Json<OrderListResult>, McpError> {
        if let Some(ref currency) = params.currency {
            validate_currency(currency)?;
        }
        let q = build_query(vec![
            query_param("symbol", &params.symbol),
            query_param("currency", &params.currency),
            query_param_display("side", &params.side),
        ]);
        tool_call!(
            self.client,
            private_post_retry,
            endpoints::SPOT_CANCEL_ALL,
            &q,
            Vec<Order>,
            |d| OrderListResult { orders: d }
        )
    }

    #[tool(
        name = "tokenspot_get_order_history",
        description = "Get order history with pagination and filters (auth required).

Returns all orders (open, filled, canceled) for a trading pair. Use status filter to narrow results.
Symbol must be lowercase (e.g., 'btcusd', not 'BTCUSD').
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.
Note: the `side` field returns 'ask' or 'bid' (not 'sell'/'buy'). The `avg_price` field in each order is a decimal string — cast to a decimal type before arithmetic.

Example: Get last 20 cancelled orders for BTC/USD: symbol='btcusd', status='canceled', pagination.limit=20",
        annotations(
            title = "Get Order History",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_order_history(
        &self,
        Parameters(params): Parameters<OrderHistoryParams>,
    ) -> Result<Json<OrderListResult>, McpError> {
        validate_symbol(&params.symbol)?;
        let q = build_query(vec![
            query_param("symbol", &Some(params.symbol)),
            query_param_display("status", &params.status),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        tool_call!(
            self.client,
            private_get,
            endpoints::SPOT_ORDER_HISTORY,
            &q,
            Vec<Order>,
            |d| { OrderListResult { orders: d } }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::handler::server::wrapper::Parameters;

    fn order_params(id: Option<&str>, client_order_id: Option<&str>) -> Parameters<OrderIdParams> {
        Parameters(OrderIdParams {
            id: id.map(|s| s.to_string()),
            client_order_id: client_order_id.map(|s| s.to_string()),
        })
    }

    // ── empty-id guards (validation fires before any HTTP) ──

    #[tokio::test]
    async fn order_info_rejects_missing_ids() {
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_get_order_info(order_params(None, None))
            .await
            .err()
            .expect("both ids missing must be rejected");
        assert!(err.to_string().contains("must be provided"), "got: {err}");
    }

    #[tokio::test]
    async fn order_info_rejects_empty_id_string() {
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_get_order_info(order_params(Some(""), None))
            .await
            .err()
            .expect("empty id must be rejected");
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[tokio::test]
    async fn order_info_rejects_empty_client_order_id_string() {
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_get_order_info(order_params(None, Some("")))
            .await
            .err()
            .expect("empty client_order_id must be rejected");
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[tokio::test]
    async fn cancel_order_rejects_empty_id_string() {
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_cancel_order(order_params(Some(""), None))
            .await
            .err()
            .expect("empty id must be rejected before any destructive call");
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[test]
    fn helper_accepts_valid_ids() {
        assert!(
            require_id_or_client_order_id(&OrderIdParams {
                id: Some("12345".to_string()),
                client_order_id: None,
            })
            .is_ok()
        );
        assert!(
            require_id_or_client_order_id(&OrderIdParams {
                id: None,
                client_order_id: Some("abc-1".to_string()),
            })
            .is_ok()
        );
    }
}
