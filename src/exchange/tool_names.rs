//! The wire names of the tools that prompts and error messages reference by name.
//! Prompt instructions cite these constants (never fresh literals) so a tool rename
//! cannot leave a dangling cross-reference behind; `names_follow_convention` in
//! `tests/integration_tests.rs` pins the prefix convention on the router itself.

pub(crate) const GET_MARKETS: &str = "tokenspot_get_markets";
pub(crate) const GET_KLINE: &str = "tokenspot_get_kline";
pub(crate) const GET_DEPTH: &str = "tokenspot_get_depth";
pub(crate) const GET_MARKET_TRADES: &str = "tokenspot_get_market_trades";
pub(crate) const GET_BALANCE_LIST: &str = "tokenspot_get_balance_list";
pub(crate) const GET_MY_TRADES: &str = "tokenspot_get_my_trades";
pub(crate) const GET_ORDER_HISTORY: &str = "tokenspot_get_order_history";
pub(crate) const PLACE_ORDER: &str = "tokenspot_place_order";
pub(crate) const CANCEL_ORDER: &str = "tokenspot_cancel_order";
pub(crate) const CANCEL_ALL_ORDERS: &str = "tokenspot_cancel_all_orders";
pub(crate) const GET_DEPOSIT_ADDRESSES: &str = "tokenspot_get_deposit_addresses";
pub(crate) const GET_ORDER_INFO: &str = "tokenspot_get_order_info";
pub(crate) const CREATE_DEPOSIT_ADDRESS: &str = "tokenspot_create_deposit_address";
pub(crate) const GET_DEPOSIT_HISTORY: &str = "tokenspot_get_deposit_history";
pub(crate) const CREATE_WITHDRAWAL: &str = "tokenspot_create_withdrawal";
pub(crate) const GET_WITHDRAW_FEES: &str = "tokenspot_get_withdraw_fees";
