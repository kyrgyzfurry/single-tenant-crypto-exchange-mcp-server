use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::exchange::endpoints;
use crate::types::*;
use crate::utils::address_masker::{MaskKind, address_masking_note, mask_sensitive};
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_i64, query_param_val};
use crate::utils::validators::{validate_chain_name, validate_currency, validate_deposit_address_id};

#[tool_router(router = deposits_router, vis = "pub")]
impl TokenSpotServer {
    // ========== DEPOSIT TOOLS ==========

    #[tool(
        name = "tokenspot_create_deposit_address",
        description = "Generate a new crypto deposit address for a currency (auth required).

Creates a unique deposit address on the specified blockchain network. Use for receiving cryptocurrency.

When address masking is enabled (default), the returned address is displayed as first4...last3 (e.g., bc1q...mdq). Set EXCHANGE_MASK_ADDRESSES=false to disable.

Example: Create a BTC deposit address: currency='btc', chain='bitcoin'",
        annotations(
            title = "Create Deposit Address",
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_create_deposit_address(
        &self,
        Parameters(params): Parameters<CreateDepositAddressParams>,
    ) -> Result<Json<DepositAddress>, McpError> {
        validate_currency(&params.currency)?;
        validate_chain_name(&params.chain)?;
        let body = vec![
            query_param_val("currency", &params.currency),
            query_param_val("chain", &params.chain),
        ];
        // Hand-written (not tool_call_with_mask!): multi-field post-processing —
        // the address mask plus the masking disclosure note (house convention).
        match self
            .client
            .private_post::<DepositAddress>(endpoints::DEPOSIT_ADDRESS_CREATE, &body)
            .await
        {
            Ok(mut data) => {
                data.address = mask_sensitive(data.address.as_deref(), MaskKind::Crypto);
                data.masking_note = address_masking_note(
                    "The address is masked (first4...last3) — a masked address cannot be used for a deposit.",
                );
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_deposit_address",
        description = "Get crypto deposit address details by its ID (auth required).

Returns the address string (masked as first4...last3 for crypto), network/chain, and creation info.
Pass the id exactly as returned by tokenspot_get_deposit_addresses or tokenspot_get_active_address (a hex string such as 'D56CD78863490A') — it is forwarded verbatim, never converted.
Set EXCHANGE_MASK_ADDRESSES=false to see full addresses.

Example: Get the address with id D56CD78863490A: id='D56CD78863490A'",
        annotations(
            title = "Get Deposit Address",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_deposit_address(
        &self,
        Parameters(params): Parameters<DepositAddressIdParams>,
    ) -> Result<Json<DepositAddress>, McpError> {
        validate_deposit_address_id(&params.id)?;
        let q = vec![query_param("id", &Some(params.id))];
        // Hand-written — see the create tool's note (mask + disclosure).
        match self
            .client
            .private_get::<DepositAddress>(endpoints::DEPOSIT_ADDRESS_INFO, &q)
            .await
        {
            Ok(mut data) => {
                data.address = mask_sensitive(data.address.as_deref(), MaskKind::Crypto);
                data.masking_note = address_masking_note(
                    "The address is masked (first4...last3) — a masked address cannot be used for a deposit.",
                );
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_deposit_addresses",
        description = "List all your crypto deposit addresses, filtered by currency or chain (auth required).

At least one of `chain` or `currency` MUST be provided — the API rejects unfiltered requests (500s).
Returns matching deposit addresses. By default, addresses are masked (first4...last3 for crypto).
Set EXCHANGE_MASK_ADDRESSES=false to see full addresses.

Example: Get all BTC deposit addresses: currency='btc'",
        annotations(
            title = "Get Deposit Addresses",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_deposit_addresses(
        &self,
        Parameters(params): Parameters<DepositAddressHistoryParams>,
    ) -> Result<Json<DepositAddressListResult>, McpError> {
        // Docs: at least one of chain/currency is required (XOR — either suffices).
        // Without one, the upstream 500s; guard here so the LLM gets -32602 instead.
        if params.chain.is_none() && params.currency.is_none() {
            return Err(McpError::invalid_params(
                "Either 'chain' or 'currency' must be provided (the API rejects unfiltered requests)".to_string(),
                None,
            ));
        }
        if let Some(ref chain) = params.chain {
            if chain.is_empty() {
                return Err(McpError::invalid_params(
                    "chain cannot be an empty string".to_string(),
                    None,
                ));
            }
            validate_chain_name(chain)?;
        }
        if let Some(ref currency) = params.currency {
            if currency.is_empty() {
                return Err(McpError::invalid_params(
                    "currency cannot be an empty string".to_string(),
                    None,
                ));
            }
            validate_currency(currency)?;
        }
        let q = build_query(vec![
            query_param("currency", &params.currency),
            query_param("chain", &params.chain),
        ]);
        match self
            .client
            .private_get::<Vec<DepositAddress>>(endpoints::DEPOSIT_ADDRESS_HISTORY, &q)
            .await
        {
            Ok(data) => Ok(Json::Output(rmcp::Json(DepositAddressListResult {
                addresses: data
                    .into_iter()
                    .map(|mut a| {
                        a.address = mask_sensitive(a.address.as_deref(), MaskKind::Crypto);
                        a
                    })
                    .collect(),
                // One disclosure per response (never per row).
                masking_note: address_masking_note(
                    "Addresses are masked (first4...last3) — masked addresses cannot be used for deposits.",
                ),
            }))),
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_active_address",
        description = "Get your active (most recent) deposit address for a given currency and chain (auth required).

Returns the last generated deposit address. Address is masked by default (first4...last3 for crypto).
Set EXCHANGE_MASK_ADDRESSES=false to disable. Useful to check if you already have an address before creating a new one.

Example: Get active BTC address: currency='btc', chain='bitcoin'",
        annotations(
            title = "Get Active Address",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_active_address(
        &self,
        Parameters(params): Parameters<ActiveAddressParams>,
    ) -> Result<Json<DepositAddress>, McpError> {
        validate_currency(&params.currency)?;
        validate_chain_name(&params.chain)?;
        let q = build_query(vec![
            query_param("currency", &Some(params.currency)),
            query_param("chain", &Some(params.chain)),
        ]);
        // Hand-written — see the create tool's note (mask + disclosure).
        match self
            .client
            .private_get::<DepositAddress>(endpoints::DEPOSIT_ADDRESS_LAST, &q)
            .await
        {
            Ok(mut data) => {
                data.address = mask_sensitive(data.address.as_deref(), MaskKind::Crypto);
                data.masking_note = address_masking_note(
                    "The address is masked (first4...last3) — a masked address cannot be used for a deposit.",
                );
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_deposit_history",
        description = "Get deposit history with pagination (auth required).

Returns incoming deposits with status tracking (pending, confirmed, etc.). Addresses and transaction hashes are masked by default (crypto: first4...last3, fiat/bank: first6...last4 per PCI-DSS). Set EXCHANGE_MASK_ADDRESSES=false to see full data.
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.

Example: Get last 20 BTC deposits: currency='btc', pagination.limit=20",
        annotations(
            title = "Get Deposit History",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_deposit_history(
        &self,
        Parameters(params): Parameters<DepositHistoryParams>,
    ) -> Result<Json<DepositListResult>, McpError> {
        if let Some(ref currency) = params.currency {
            validate_currency(currency)?;
        }
        let q = build_query(vec![
            query_param("currency", &params.currency),
            query_param("chain", &params.chain),
            query_param_display("status", &params.status),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        match self
            .client
            .private_get::<Vec<Deposit>>(endpoints::DEPOSIT_HISTORY, &q)
            .await
        {
            Ok(data) => Ok(Json::Output(rmcp::Json(DepositListResult {
                deposits: data
                    .into_iter()
                    .map(|mut d| {
                        let kind = if d.deposit_type == DepositType::Fiat {
                            MaskKind::Fiat
                        } else {
                            MaskKind::Crypto
                        };
                        d.address = mask_sensitive(d.address.as_deref(), kind);
                        d.txid = mask_sensitive(d.txid.as_deref(), MaskKind::Crypto);
                        d
                    })
                    .collect(),
                masking_note: address_masking_note(
                    "Addresses and transaction ids are masked (crypto: first4...last3; fiat: first6...last4).",
                ),
            }))),
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_deposit_info",
        description = "Get details of a specific deposit by ID or transaction hash (auth required).

Provide either 'id' (deposit record ID) or 'txid' (blockchain transaction hash).
When providing `id` or `txid`, the value must not be an empty string.
Addresses and txid are masked by default (crypto: first4...last3, fiat: first6...last4 per PCI-DSS). Set EXCHANGE_MASK_ADDRESSES=false to see full data.

Example: Get deposit by transaction hash: txid='abc123...'",
        annotations(
            title = "Get Deposit Info",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_deposit_info(
        &self,
        Parameters(params): Parameters<DepositInfoParams>,
    ) -> Result<Json<Deposit>, McpError> {
        if params.id.is_none() && params.txid.is_none() {
            return Err(McpError::invalid_params(
                "Either 'id' or 'txid' must be provided".to_string(),
                None,
            ));
        }
        if let Some(ref id) = params.id
            && id.is_empty()
        {
            return Err(McpError::invalid_params("id cannot be an empty string", None));
        }
        if let Some(ref txid) = params.txid
            && txid.is_empty()
        {
            return Err(McpError::invalid_params("txid cannot be an empty string", None));
        }
        let q = build_query(vec![query_param("id", &params.id), query_param("txid", &params.txid)]);
        match self.client.private_get::<Deposit>(endpoints::DEPOSIT_INFO, &q).await {
            Ok(mut d) => {
                let kind = if d.deposit_type == DepositType::Fiat {
                    MaskKind::Fiat
                } else {
                    MaskKind::Crypto
                };
                d.address = mask_sensitive(d.address.as_deref(), kind);
                d.txid = mask_sensitive(d.txid.as_deref(), MaskKind::Crypto);
                d.masking_note = address_masking_note(
                    "The address and transaction id are masked (crypto: first4...last3; fiat: first6...last4).",
                );
                Ok(Json::Output(rmcp::Json(d)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::handler::server::wrapper::Parameters;

    // chain validated on the create path (destructive-ish) and
    // the read-only active-address lookup.
    #[tokio::test]
    async fn create_deposit_address_rejects_invalid_chain() {
        let server = TokenSpotServer::new();
        for bad in ["Ethereum", "eth; drop table", ""] {
            let result = server
                .tokenspot_create_deposit_address(Parameters(CreateDepositAddressParams {
                    currency: "eth".to_string(),
                    chain: bad.to_string(),
                }))
                .await;
            assert!(result.is_err(), "chain '{bad}' must be rejected");
        }
    }

    #[tokio::test]
    async fn get_active_address_rejects_invalid_chain() {
        let server = TokenSpotServer::new();
        let result = server
            .tokenspot_get_active_address(Parameters(ActiveAddressParams {
                currency: "btc".to_string(),
                chain: "BTC".to_string(),
            }))
            .await;
        assert!(result.is_err(), "uppercase chain must be rejected");
    }

    // ── at-least-one-filter guard (docs: chain XOR currency, either suffices) ──

    fn history_params(chain: Option<&str>, currency: Option<&str>) -> Parameters<DepositAddressHistoryParams> {
        Parameters(DepositAddressHistoryParams {
            chain: chain.map(str::to_string),
            currency: currency.map(str::to_string),
        })
    }

    #[tokio::test]
    async fn get_deposit_addresses_rejects_no_filter() {
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_get_deposit_addresses(history_params(None, None))
            .await
            .err()
            .expect("param-less call must be rejected before any HTTP");
        assert!(
            err.to_string().contains("must be provided"),
            "must explain the requirement: {err}"
        );
    }

    #[tokio::test]
    async fn get_deposit_addresses_rejects_empty_string_filter() {
        let server = TokenSpotServer::new();
        // Empty-string chain: build_query would silently drop it, sending an
        // unfiltered request that 500s upstream — the same bug as no filter.
        let err = server
            .tokenspot_get_deposit_addresses(history_params(Some(""), None))
            .await
            .err()
            .expect("empty-string chain must be rejected");
        assert!(err.to_string().contains("empty"), "got: {err}");

        let err = server
            .tokenspot_get_deposit_addresses(history_params(None, Some("")))
            .await
            .err()
            .expect("empty-string currency must be rejected");
        assert!(err.to_string().contains("empty"), "got: {err}");
    }

    #[tokio::test]
    async fn get_deposit_addresses_accepts_either_filter_alone() {
        // Validation-level proof: either param alone passes the guard.
        // (No HTTP is made — the mock isn't consulted for validation-only paths;
        // the integration tests cover the full loop with the mock upstream.)
        let server = TokenSpotServer::new();
        // With currency only: validation passes (may fail later on auth/network,
        // but the at-least-one guard must NOT fire)
        if let Err(e) = server
            .tokenspot_get_deposit_addresses(history_params(None, Some("btc")))
            .await
        {
            assert!(
                !e.to_string().contains("must be provided"),
                "currency-only must pass the at-least-one guard, got: {e}"
            );
        }

        // With chain only: same
        if let Err(e) = server
            .tokenspot_get_deposit_addresses(history_params(Some("tron"), None))
            .await
        {
            assert!(
                !e.to_string().contains("must be provided"),
                "chain-only must pass the at-least-one guard, got: {e}"
            );
        }
    }
}
