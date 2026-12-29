use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::client::ClientError;
use crate::exchange::endpoints;
use crate::types::*;
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_val};
use crate::utils::pii_masker::{PiiMask, pii_masking_note};
use crate::utils::validators::validate_currency;

#[tool_router(router = account_router, vis = "pub")]
impl TokenSpotServer {
    // ========== ACCOUNT TOOLS ==========

    #[tool(
        name = "tokenspot_get_api_key_info",
        description = "Get your API key properties and permissions (auth required).

Returns the API UID, permissions, rate limits, and other configuration details.
No parameters needed — uses the API UID stored in EXCHANGE_API_UID (the value shown as \"API UID\" when you create a key).
The key label and IP allowlist are masked by default — set EXCHANGE_MASK_PII=false to see full values.

To see your API UID, go to TokenSpot → API Keys → select your key → copy the API UID.

Example: Verify key permissions and rate limits before automated trading sessions.",
        annotations(
            title = "Get API Key Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_api_key_info(&self) -> Result<Json<ApiKeyInfo>, McpError> {
        let uid = match self.client.key_uid() {
            Some(uid) => uid,
            None => return Ok(Json::error(&ClientError::NoCredentials)),
        };
        let q = vec![query_param_val("uid", uid)];
        match self
            .client
            .private_get::<ApiKeyInfo>(endpoints::ACCOUNT_API_KEY, &q)
            .await
        {
            Ok(mut data) => {
                // PII: key label + client IP allowlist (see utils::pii_masker).
                data.mask_pii();
                data.masking_note = pii_masking_note("The key label and IP allowlist are masked.");
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_account_info",
        description = "Get account info with all wallet balances (auth required).

Returns complete account overview including all currency balances (available, held, reserved), verification status, trading limits, and permission flags (trading, overall withdrawals, per-rail crypto and fiat withdrawals, P2P). Per-rail withdrawal permissions are `null` when the API does not report them. Account email and nickname are masked by default — set EXCHANGE_MASK_PII=false to see full values.

Example: Use this first to get a full portfolio overview.",
        annotations(
            title = "Get Account Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_account_info(&self) -> Result<Json<AccountInfo>, McpError> {
        match self
            .client
            .private_get::<AccountInfo>(endpoints::ACCOUNT_INFO, &[])
            .await
        {
            Ok(mut data) => {
                // PII: account email + nickname (see utils::pii_masker).
                data.mask_pii();
                data.masking_note = pii_masking_note("Account email and nickname are masked.");
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_balance_list",
        description = "Get all wallet balances across all currencies (auth required).

Returns list of all currency balances with available, held, and reserved amounts for each.

Example: Get the full portfolio overview before a portfolio review.",
        annotations(
            title = "Get Balance List",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_balance_list(&self) -> Result<Json<BalanceListResult>, McpError> {
        tool_call!(
            self.client,
            private_get,
            endpoints::ASSET_BALANCE_LIST,
            &[],
            Vec<Balance>,
            |d| BalanceListResult { balances: d }
        )
    }

    #[tool(
        name = "tokenspot_get_balance",
        description = "Get balance for a specific currency (auth required).

Returns available, held, and reserved amounts for a single currency.
Currency codes must be lowercase as per the TokenSpot API convention (e.g., 'btc', 'usdt', 'usd').

Example: Get BTC balance: currency='btc'",
        annotations(
            title = "Get Balance",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_balance(
        &self,
        Parameters(params): Parameters<CurrencyParams>,
    ) -> Result<Json<Balance>, McpError> {
        validate_currency(&params.currency)?;
        let q = vec![query_param_val("currency", &params.currency)];
        tool_call!(self.client, private_get, endpoints::ASSET_BALANCE, &q, Balance, |d| d)
    }

    #[tool(
        name = "tokenspot_get_fiat_methods",
        description = "Get available fiat deposit/withdrawal methods for a currency (auth required).

Returns supported payment methods (bank cards, transfers, etc.) for fiat currency operations.

Example: Get USD deposit/withdrawal methods: currency='usd'",
        annotations(
            title = "Get Fiat Methods",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_fiat_methods(
        &self,
        Parameters(params): Parameters<FiatMethodsParams>,
    ) -> Result<Json<FiatMethodListResult>, McpError> {
        validate_currency(&params.currency)?;
        let q = build_query(vec![
            query_param("currency", &Some(params.currency)),
            query_param_display("direction", &params.direction),
        ]);
        tool_call!(
            self.client,
            private_get,
            endpoints::ASSET_METHODS_FIAT,
            &q,
            Vec<FiatMethod>,
            |d| FiatMethodListResult { methods: d }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── execution failures are in-band, not protocol errors ──

    #[tokio::test]
    async fn no_credentials_yields_in_band_auth_error() {
        let server = TokenSpotServer::new();
        if server.client.has_credentials() {
            return; // credentials configured in this environment — nothing to assert
        }
        match server.tokenspot_get_account_info().await {
            Ok(Json::Error(result)) => {
                assert_eq!(result.is_error, Some(true), "must carry isError: true");
                let sc = result
                    .structured_content
                    .expect("structured error metadata must be present");
                assert_eq!(
                    sc.get("type").and_then(|v| v.as_str()),
                    Some("auth_required"),
                    "no-credentials must categorize as auth_required"
                );
            }
            Ok(Json::Output(_)) => panic!("expected in-band auth error, got success"),
            Err(e) => panic!("expected in-band auth error, got protocol error: {e}"),
        }
    }
}
