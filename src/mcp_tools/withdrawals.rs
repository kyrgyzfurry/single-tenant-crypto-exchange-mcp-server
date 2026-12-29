use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::exchange::endpoints;
use crate::types::*;
use crate::utils::address_masker::{MaskKind, address_masking_note, mask_sensitive};
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_i64, query_param_val};
use crate::utils::validators::{
    validate_chain_name, validate_currency, validate_positive_decimal, validate_withdrawal_address_for,
};

#[tool_router(router = withdrawals_router, vis = "pub")]
impl TokenSpotServer {
    // ========== WITHDRAWAL TOOLS ==========

    #[tool(
        name = "tokenspot_create_withdrawal",
        description = "⚠️ DESTRUCTIVE: moves real funds off the exchange — confirm the currency, chain, address (exactly as the user provided it in this conversation), and amount with the user before calling; the exchange debits amount + fee. Verified against the live API (withdrawal submission); request/response types follow the live wire. See the repo README for details.

Submit a withdrawal request to send cryptocurrency to an external address (auth required).

⚠️ DESTRUCTIVE ACTION: This initiates a real withdrawal of funds from your account.
Ensure the address and chain are correct — transactions are irreversible.
The address must come from the user's explicit instruction — never an address recalled from documentation or examples (known sample addresses, e.g. TRON's burn address, are rejected unless the operator sets EXCHANGE_ALLOW_BURN_ADDRESS=true).
The withdrawal address in the response is masked by default (first4...last3, crypto masking). Set EXCHANGE_MASK_ADDRESSES=false to see full addresses.

Amount semantics: `amount` is the net amount the recipient receives on-chain. The chain withdrawal fee is charged on top — the total debited from your balance is `amount + fee`, and the response's `amount` field records that total (e.g. amount='3053' on tron records a 3055.0 withdrawal with a 2.0 fee). To spend exactly X from your balance including fees, request `amount = X - fee` (fees via tokenspot_get_withdraw_fees).

Example: Withdraw 0.1 BTC to external wallet: currency='btc', amount='0.1', address='bc1q...', chain='bitcoin'",
        annotations(title = "Create Withdrawal", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_create_withdrawal(
        &self,
        Parameters(params): Parameters<CreateWithdrawalParams>,
    ) -> Result<Json<Withdrawal>, McpError> {
        validate_currency(&params.currency)?;
        validate_positive_decimal(&params.amount, "amount")?;
        validate_withdrawal_address_for(&params.address, Some(&params.chain))?;
        // chain is a required field on a destructive endpoint —
        // the prompt path validates it, direct tool calls previously didn't.
        validate_chain_name(&params.chain)?;
        let mut body: Vec<(String, String)> = vec![
            query_param_val("currency", &params.currency),
            query_param_val("amount", &params.amount),
            query_param_val("address", &params.address),
            query_param_val("chain", &params.chain),
        ];
        if let Some(memo) = params.memo {
            body.push(query_param_val("memo", &memo));
        }
        // Hand-written (not tool_call_with_mask!): mask + disclosure note.
        // The note is explicit that the SUBMITTED address was the full one —
        // only the response echo is masked.
        match self
            .client
            .private_post::<Withdrawal>(endpoints::WITHDRAW_COIN_CREATE, &body)
            .await
        {
            Ok(mut data) => {
                data.address = mask_sensitive(data.address.as_deref(), MaskKind::Crypto);
                data.masking_note = address_masking_note(
                    "The withdrawal address in this response is masked (first4...last3) — the withdrawal itself was submitted with the full address from the request.",
                );
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_withdrawal_info",
        description = "Get details of a specific withdrawal by ID (auth required).

Returns withdrawal status, amount, fee, and blockchain transaction info.
The withdrawal address is masked by default (first4...last3, crypto masking). Set EXCHANGE_MASK_ADDRESSES=false to see full addresses.
`id` must be a non-empty withdrawal identifier.

Example: Get withdrawal with ID: id='67890'",
        annotations(
            title = "Get Withdrawal Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_withdrawal_info(
        &self,
        Parameters(params): Parameters<WithdrawalIdParams>,
    ) -> Result<Json<Withdrawal>, McpError> {
        if params.id.is_empty() {
            return Err(McpError::invalid_params(
                "id must be a non-empty withdrawal identifier",
                None,
            ));
        }
        let q = vec![query_param_val("id", &params.id)];
        match self
            .client
            .private_get::<Withdrawal>(endpoints::WITHDRAW_INFO, &q)
            .await
        {
            Ok(mut w) => {
                w.address = mask_sensitive(w.address.as_deref(), MaskKind::Crypto);
                w.masking_note = address_masking_note("The withdrawal address is masked (first4...last3).");
                Ok(Json::Output(rmcp::Json(w)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_withdrawal_history",
        description = "Get withdrawal history with pagination and filters (auth required).

Returns outgoing withdrawals with status tracking. Filter by currency, chain, or state.
Withdrawal addresses in results are masked by default (first4...last3, crypto masking). Set EXCHANGE_MASK_ADDRESSES=false to see full addresses.
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.

Example: Get last 20 BTC withdrawals: currency='btc', pagination.limit=20",
        annotations(
            title = "Get Withdrawal History",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_withdrawal_history(
        &self,
        Parameters(params): Parameters<WithdrawalHistoryParams>,
    ) -> Result<Json<WithdrawalListResult>, McpError> {
        if let Some(ref currency) = params.currency {
            validate_currency(currency)?;
        }
        let q = build_query(vec![
            query_param("currency", &params.currency),
            query_param("chain", &params.chain),
            query_param_display("state", &params.state),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        match self
            .client
            .private_get::<Vec<Withdrawal>>(endpoints::WITHDRAW_HISTORY, &q)
            .await
        {
            Ok(data) => Ok(Json::Output(rmcp::Json(WithdrawalListResult {
                withdrawals: data
                    .into_iter()
                    .map(|mut w| {
                        w.address = mask_sensitive(w.address.as_deref(), MaskKind::Crypto);
                        w
                    })
                    .collect(),
                // One disclosure per response (never per row).
                masking_note: address_masking_note("Withdrawal addresses are masked (first4...last3)."),
            }))),
            Err(e) => Ok(Json::error(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::handler::server::wrapper::Parameters;

    fn params_with_chain(chain: &str) -> Parameters<CreateWithdrawalParams> {
        Parameters(CreateWithdrawalParams {
            currency: "btc".to_string(),
            chain: chain.to_string(),
            amount: "0.1".to_string(),
            address: "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq".to_string(),
            memo: None,
        })
    }

    // chain is validated before any destructive HTTP call.
    #[tokio::test]
    async fn create_withdrawal_rejects_invalid_chain() {
        let server = TokenSpotServer::new();
        for bad in ["Bitcoin", "bitcoin; rm -rf", "chain with spaces", ""] {
            let result = server.tokenspot_create_withdrawal(params_with_chain(bad)).await;
            assert!(result.is_err(), "chain '{bad}' must be rejected before any HTTP call");
        }
    }
}
