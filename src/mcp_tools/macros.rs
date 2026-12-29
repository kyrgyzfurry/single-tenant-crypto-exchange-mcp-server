/// Macro for standard TokenSpot API calling pattern.
///
/// All arms map API/transport failures to **in-band tool errors**
/// (`Ok(Json::Error(..))`, `isError: true`) so the LLM sees and can react to
/// the failure message. Input validation stays a protocol
/// error (`-32602`) — that happens before these macros run.
///
/// # Usage
///
/// ```ignore
/// // Simple GET with wrapper struct
/// tool_call!(self.client, private_get, "/spot/my_trades", &q, Vec<MyTrade>,
/// |d| MyTradeListResult { trades: d })
///
/// // Simple GET with identity wrapper (response type IS the result type)
/// tool_call!(self.client, private_get, "/account/info", &[], AccountInfo, |d| d)
///
/// // POST with retry (idempotent operations)
/// tool_call!(self.client, private_post_retry, "/spot/cancel_order", &q, Order, |d| d)
/// ```
#[macro_export]
macro_rules! tool_call {
    // Private GET
    ($client:expr, private_get, $path:expr, $query:expr, $ty:ty, $wrapper:expr) => {{
        match $client.private_get::<$ty>($path, $query).await {
            Ok(data) => Ok($crate::utils::tool_output::Json::Output(rmcp::Json($wrapper(data)))),
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Public GET
    ($client:expr, public_get, $path:expr, $query:expr, $ty:ty, $wrapper:expr) => {{
        match $client.public_get::<$ty>($path, $query).await {
            Ok(data) => Ok($crate::utils::tool_output::Json::Output(rmcp::Json($wrapper(data)))),
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Private POST
    ($client:expr, private_post, $path:expr, $body:expr, $ty:ty, $wrapper:expr) => {{
        match $client.private_post::<$ty>($path, $body).await {
            Ok(data) => Ok($crate::utils::tool_output::Json::Output(rmcp::Json($wrapper(data)))),
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Private POST with retry (idempotent)
    ($client:expr, private_post_retry, $path:expr, $body:expr, $ty:ty, $wrapper:expr) => {{
        match $client.private_post_with_retry::<$ty>($path, $body).await {
            Ok(data) => Ok($crate::utils::tool_output::Json::Output(rmcp::Json($wrapper(data)))),
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
}

/// Like `tool_call!` but applies `mask_sensitive` to a named field before wrapping.
///
/// # Usage
///
/// ```ignore
/// tool_call_with_mask!(self.client, private_post, "/deposit_address/create", &body,
/// DepositAddress, address, MaskKind::Crypto)
/// ```
#[macro_export]
macro_rules! tool_call_with_mask {
    // Private GET
    ($client:expr, private_get, $path:expr, $query:expr, $ty:ty, $field:ident, $mask_kind:expr) => {{
        match $client.private_get::<$ty>($path, $query).await {
            Ok(mut data) => {
                data.$field = $crate::utils::address_masker::mask_sensitive(data.$field.as_deref(), $mask_kind);
                Ok($crate::utils::tool_output::Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Private POST
    ($client:expr, private_post, $path:expr, $body:expr, $ty:ty, $field:ident, $mask_kind:expr) => {{
        match $client.private_post::<$ty>($path, $body).await {
            Ok(mut data) => {
                data.$field = $crate::utils::address_masker::mask_sensitive(data.$field.as_deref(), $mask_kind);
                Ok($crate::utils::tool_output::Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Private POST with retry (idempotent)
    ($client:expr, private_post_retry, $path:expr, $body:expr, $ty:ty, $field:ident, $mask_kind:expr) => {{
        match $client.private_post_with_retry::<$ty>($path, $body).await {
            Ok(mut data) => {
                data.$field = $crate::utils::address_masker::mask_sensitive(data.$field.as_deref(), $mask_kind);
                Ok($crate::utils::tool_output::Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
    // Public GET
    ($client:expr, public_get, $path:expr, $query:expr, $ty:ty, $field:ident, $mask_kind:expr) => {{
        match $client.public_get::<$ty>($path, $query).await {
            Ok(mut data) => {
                data.$field = $crate::utils::address_masker::mask_sensitive(data.$field.as_deref(), $mask_kind);
                Ok($crate::utils::tool_output::Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok($crate::utils::tool_output::Json::error(&e)),
        }
    }};
}
