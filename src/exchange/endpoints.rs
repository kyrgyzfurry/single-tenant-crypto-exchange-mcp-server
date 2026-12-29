//! The dialect's REST paths — one constant per upstream endpoint. Values are wire
//! truth, mirrored by the mock-upstream fixture router (`tests/common/fixtures.rs`):
//! a change here is a drift event and lands with a drift-table row and a reshaped
//! fixture in the same commit.

// ── Public (unsigned) ───────────────────────────────────────────────────
pub(crate) const SYSTEM_TIMESTAMP: &str = "/system/timestamp";
pub(crate) const SYSTEM_IP: &str = "/system/ip";
pub(crate) const MARKETS: &str = "/markets";
pub(crate) const SPOT_DEPTH: &str = "/spot/depth";
pub(crate) const SPOT_KLINE: &str = "/spot/kline";
pub(crate) const SPOT_KLINE_PENDING: &str = "/spot/kline_pending";
pub(crate) const SPOT_MARKET_TRADES: &str = "/spot/market_trades";
pub(crate) const ASSET_LIST: &str = "/asset/list";
pub(crate) const ASSET_INFO: &str = "/asset/info";
pub(crate) const ASSET_BLOCKCHAINS: &str = "/asset/blockchains";
pub(crate) const WITHDRAW_FEES_CRYPTO: &str = "/withdraw/fees_crypto";

// ── Private (signed) ────────────────────────────────────────────────────
pub(crate) const ACCOUNT_API_KEY: &str = "/account/api_key";
pub(crate) const ACCOUNT_INFO: &str = "/account/info";
pub(crate) const ASSET_BALANCE_LIST: &str = "/asset/balance_list";
pub(crate) const ASSET_BALANCE: &str = "/asset/balance";
pub(crate) const ASSET_METHODS_FIAT: &str = "/asset/methods_fiat";
pub(crate) const SPOT_MY_TRADES: &str = "/spot/my_trades";
pub(crate) const SPOT_ORDER: &str = "/spot/order";
pub(crate) const SPOT_ORDER_INFO: &str = "/spot/order_info";
pub(crate) const SPOT_ORDER_HISTORY: &str = "/spot/order_history";
pub(crate) const SPOT_CANCEL_ORDER: &str = "/spot/cancel_order";
pub(crate) const SPOT_CANCEL_ALL: &str = "/spot/cancel_all";
pub(crate) const DEPOSIT_ADDRESS_CREATE: &str = "/deposit_address/create";
pub(crate) const DEPOSIT_ADDRESS_INFO: &str = "/deposit_address/info";
pub(crate) const DEPOSIT_ADDRESS_HISTORY: &str = "/deposit_address/history";
pub(crate) const DEPOSIT_ADDRESS_LAST: &str = "/deposit_address/last";
pub(crate) const DEPOSIT_HISTORY: &str = "/deposit/history";
pub(crate) const DEPOSIT_INFO: &str = "/deposit/info";
pub(crate) const WITHDRAW_COIN_CREATE: &str = "/withdraw/coin/create";
pub(crate) const WITHDRAW_INFO: &str = "/withdraw/info";
pub(crate) const WITHDRAW_HISTORY: &str = "/withdraw/history";
pub(crate) const CODE_FEES: &str = "/code/fees";
pub(crate) const CODE_CREATE: &str = "/code/create";
pub(crate) const CODE_DEPOSIT: &str = "/code/deposit";
pub(crate) const CODE_CANCEL: &str = "/code/cancel";
pub(crate) const CODE_DETAILS: &str = "/code/details";
pub(crate) const CODE_HISTORY: &str = "/code/history";
