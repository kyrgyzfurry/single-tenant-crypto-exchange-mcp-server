//! The MCP resource URIs this server serves — static resources, templates, and the
//! embedded-prompt URIs. Static resources and templates are advertised to clients
//! (`mcp_resources::handlers`); the embedded ones ride inside prompt results
//! (`mcp_prompts::handlers`). Prefix constants back the `strip_prefix` dispatch in
//! `read_resource`; the templates double as the completion `ref` match arms.

pub(crate) const SYSTEM_STATUS: &str = "system://status";
pub(crate) const MARKET_SPOT_LIST: &str = "market://spot/list";
pub(crate) const CURRENCIES: &str = "tokenspot://currencies";
pub(crate) const BLOCKCHAINS: &str = "tokenspot://blockchains";
pub(crate) const TRADES_RECENT: &str = "tokenspot://trades/recent";

pub(crate) const MARKET_TEMPLATE: &str = "tokenspot://market/{symbol}";
pub(crate) const ASSET_TEMPLATE: &str = "tokenspot://asset/{id}";
pub(crate) const ORDERBOOK_TEMPLATE: &str = "tokenspot://orderbook/{symbol}";
pub(crate) const KLINE_TEMPLATE: &str = "tokenspot://kline/{pair}/{interval}";

pub(crate) const MARKET_PREFIX: &str = "tokenspot://market/";
pub(crate) const ASSET_PREFIX: &str = "tokenspot://asset/";
pub(crate) const ORDERBOOK_PREFIX: &str = "tokenspot://orderbook/";
pub(crate) const KLINE_PREFIX: &str = "tokenspot://kline/";

pub(crate) const EMBED_BALANCES: &str = "tokenspot://balances/current";
pub(crate) const EMBED_MYTRADES: &str = "tokenspot://mytrades/recent";
pub(crate) const EMBED_ORDERS: &str = "tokenspot://orders/open";
pub(crate) const EMBED_ANALYSIS_PREFIX: &str = "tokenspot://analysis/";
