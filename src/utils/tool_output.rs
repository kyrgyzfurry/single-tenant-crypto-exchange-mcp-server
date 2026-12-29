use schemars::JsonSchema;
use serde::Serialize;

use rmcp::handler::server::tool::IntoCallToolResult;
use rmcp::model::{CallToolResponse, CallToolResult};

use crate::client::ClientError;

/// Tool output wrapper that preserves structured-output schemas while
/// allowing **in-band tool execution errors**.
///
/// The rmcp `#[tool]` macro derives a tool's `outputSchema` from any return
/// type whose last path segment is `Json<T>` — it emits
/// `schema_for_output::<T>()` for the success payload. This enum keeps that
/// property (so the schema still describes the success shape) while letting
/// the `Ok` value be *either* the structured payload *or* a tool-level
/// error result the LLM can see and react to, per the MCP spec:
///
/// - **Tool-level error** — `Ok(Json::Error(..))`: the request was valid and
///   routed, but executing it failed (exchange 5xx, timeout, parse error).
///   The message reaches the model as tool content (`isError: true`).
/// - **Protocol error** — `Err(McpError)`: input validation (`-32602`) and
///   server-level failures (`-32603`) stay protocol errors.
///
/// (Naming the type `Json` is deliberate: see the macro note above.)
pub enum Json<T> {
    /// Successful structured output — same semantics as `rmcp::Json<T>`.
    Output(rmcp::Json<T>),
    /// In-band tool execution error, rendered to the caller as tool content.
    Error(CallToolResult),
}

impl<T> Json<T> {
    /// Wrap a [`ClientError`] as an in-band tool execution error.
    pub(crate) fn error(e: &ClientError) -> Self {
        Json::Error(crate::utils::errors::tool_execution_error(e))
    }
}

impl<T: Serialize + JsonSchema + 'static> IntoCallToolResult for Json<T> {
    fn into_call_tool_result(self) -> Result<CallToolResponse, rmcp::ErrorData> {
        match self {
            Json::Output(inner) => inner.into_call_tool_result(),
            Json::Error(err) => Ok(err.into()),
        }
    }
}
