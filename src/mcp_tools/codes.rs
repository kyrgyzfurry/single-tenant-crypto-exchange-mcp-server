use rmcp::{ErrorData as McpError, handler::server::wrapper::Parameters, tool, tool_router};

use crate::utils::tool_output::Json;

use super::TokenSpotServer;
use super::params::*;
use crate::exchange::{endpoints, env_names};
use crate::types::*;
use crate::utils::address_masker::codes_masking_enabled;
use crate::utils::helpers::{build_query, query_param, query_param_display, query_param_i64, query_param_val};
use crate::utils::pii_masker::{PiiMask, pii_masking_note};
use crate::utils::validators::{validate_currency, validate_positive_decimal};

#[tool_router(router = codes_router, vis = "pub")]
impl TokenSpotServer {
    // ========== TOKENSPOT CODES ==========

    #[tool(
        name = "tokenspot_get_code_fees",
        description = "Get TokenSpot code creation/redeeming fees (auth required).

Returns fee percentages or fixed amounts for creating and redeeming TokenSpot codes by currency.

Example: Check the fee schedule before creating a code.",
        annotations(
            title = "Get Code Fees",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_code_fees(&self) -> Result<Json<CodeFeeListResult>, McpError> {
        tool_call!(self.client, private_get, endpoints::CODE_FEES, &[], Vec<CodeFee>, |d| {
            CodeFeeListResult { fees: d }
        })
    }

    #[tool(
        name = "tokenspot_create_code",
        description = "⚠️ EXPERIMENTAL: This tool has not been tested against the live TokenSpot API. Request/response types are based solely on the API documentation and may contain deserialization errors. See the repo README for details.

Create a new TokenSpot code (redeemable voucher) from your balance (auth required).

⚠️ DESTRUCTIVE ACTION: This deducts funds from your balance to create a redeemable code. The code can be shared and redeemed by any TokenSpot user.

Generates a redeemable code for the specified currency and amount.
`amount` must be a positive decimal number (e.g., '100', '50.5').

⚠️ IMPORTANT: When EXCHANGE_MASK_CODES=true (default), this tool REFUSES to create codes — the generated code would be masked (first5+****) and is NOT recoverable through any API, committing your funds to an unusable code. To create codes (e.g. OTC flows), restart the server with EXCHANGE_MASK_CODES=false — the full code is then returned in the response (record it immediately); address masking stays independently active. Alternatively create codes in the TokenSpot exchange UI. The client_id is masked by default — set EXCHANGE_MASK_PII=false to see full values.

⚠️ Funds will be deducted from your balance.

Example: Create a 100 USDT code: currency='usdt', amount='100'",
        annotations(title = "Create Code", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_create_code(
        &self,
        Parameters(params): Parameters<CreateCodeParams>,
    ) -> Result<Json<TokenSpotCode>, McpError> {
        validate_currency(&params.currency)?;
        validate_positive_decimal(&params.amount, "amount")?;
        // Funds-first gate, keyed to the dedicated
        // EXCHANGE_MASK_CODES flag: under code
        // masking (the default) the generated code comes back as first5+***
        // and is NOT recoverable through any API — the call would commit
        // funds to an unusable code. Refuse BEFORE any HTTP, burn-guard
        // style. The only paths to code creation: code-unmasked mode (restart
        // with EXCHANGE_MASK_CODES=false — the deliberate operator action,
        // e.g. OTC flows where codes are the working currency; ADDRESS
        // masking stays independently active; no second opt-in env) or the
        // exchange UI.
        if codes_masking_enabled() {
            return Err(McpError::invalid_params(
                format!(
                    "code creation is blocked while code masking is enabled ({}, default): the generated code would be masked (first5+***) and cannot be recovered through any API — the funds would be committed to an unusable code. Restart the server with {}=false to create codes (the full code is then returned — record it immediately; address masking stays active), or create codes in the TokenSpot exchange UI.",
                    env_names::MASK_CODES,
                    env_names::MASK_CODES
                ),
                None,
            ));
        }
        let mut body: Vec<(String, String)> = vec![
            query_param_val("currency", &params.currency),
            query_param_val("amount", &params.amount),
        ];
        if let Some(client_id) = params.client_id {
            body.push(query_param_val("client_id", &client_id));
        }
        match self
            .client
            .private_post::<TokenSpotCode>(endpoints::CODE_CREATE, &body)
            .await
        {
            Ok(mut c) => {
                // PII: creator client_id (see utils::pii_masker). The `code`
                // itself is NOT masked here — the guard above made this arm
                // reachable only in unmasked sessions, so the full code is
                // returned for the operator to record (reads stay verbatim
                // too: owners must be able to redeem).
                c.mask_pii();
                c.masking_note = pii_masking_note("The client_id is masked.");
                Ok(Json::Output(rmcp::Json(c)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_deposit_code",
        description = "⚠️ EXPERIMENTAL: This tool has not been tested against the live TokenSpot API. Request/response types are based solely on the API documentation and may contain deserialization errors. See the repo README for details.

Redeem a TokenSpot code to add funds to your balance (auth required).

⚠️ DESTRUCTIVE ACTION: Redeems a code, adding funds to your balance. The code will be marked as used.

Enter a valid TokenSpot code string to credit the code's value to your account. The client_id in the response is masked by default — set EXCHANGE_MASK_PII=false to see full values.

Example: Redeem a code: code='ABC123XYZ'",
        annotations(title = "Redeem Code", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_deposit_code(
        &self,
        Parameters(params): Parameters<CodeStringParams>,
    ) -> Result<Json<TokenSpotCode>, McpError> {
        let body = vec![query_param_val("code", &params.code)];
        match self
            .client
            .private_post::<TokenSpotCode>(endpoints::CODE_DEPOSIT, &body)
            .await
        {
            Ok(mut data) => {
                // PII: redeemer client_id (see utils::pii_masker).
                data.mask_pii();
                data.masking_note = pii_masking_note("The client_id is masked.");
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_cancel_code",
        description = "⚠️ EXPERIMENTAL: This tool has not been tested against the live TokenSpot API. Request/response types are based solely on the API documentation and may contain deserialization errors. See the repo README for details.

Cancel an unused TokenSpot code and return funds to your balance (auth required).

⚠️ DESTRUCTIVE ACTION: Cancels the code permanently. Funds return to your balance but the code cannot be re-used.

Only unused codes can be cancelled. Once cancelled, the code can no longer be redeemed. The client_id in the response is masked by default — set EXCHANGE_MASK_PII=false to see full values.

Example: Cancel code with ID: id='999'",
        annotations(title = "Cancel Code", destructive_hint = true, open_world_hint = true)
    )]
    pub async fn tokenspot_cancel_code(
        &self,
        Parameters(params): Parameters<CodeIdParams>,
    ) -> Result<Json<TokenSpotCode>, McpError> {
        let body = vec![query_param_val("id", &params.id)];
        match self
            .client
            .private_post_with_retry::<TokenSpotCode>(endpoints::CODE_CANCEL, &body)
            .await
        {
            Ok(mut data) => {
                // PII: owner client_id (see utils::pii_masker).
                data.mask_pii();
                data.masking_note = pii_masking_note("The client_id is masked.");
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_code_details",
        description = "View TokenSpot code details by its ID (auth required).

Returns code status, amount, currency, and creation/redemption info. The client_id is masked by default — set EXCHANGE_MASK_PII=false to see full values.

Example: Get code details: id='999'",
        annotations(
            title = "Get Code Details",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_code_details(
        &self,
        Parameters(params): Parameters<CodeIdParams>,
    ) -> Result<Json<TokenSpotCode>, McpError> {
        let q = vec![query_param_val("id", &params.id)];
        match self
            .client
            .private_get::<TokenSpotCode>(endpoints::CODE_DETAILS, &q)
            .await
        {
            Ok(mut data) => {
                // PII: owner client_id (see utils::pii_masker).
                data.mask_pii();
                data.masking_note = pii_masking_note("The client_id is masked.");
                Ok(Json::Output(rmcp::Json(data)))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }

    #[tool(
        name = "tokenspot_get_code_history",
        description = "Get TokenSpot code creation/redemption history (auth required).

Returns all codes you've created or redeemed, with pagination and filters. Client IDs are masked by default — set EXCHANGE_MASK_PII=false to see full values.
Supports optional pagination via `pagination` (`limit`, `order_by`, `start_time`, `end_time`, `start_id`, `end_id`). Omit `pagination` to use defaults: `limit=100`, `order_by=DESC`.

Example: Get last 20 codes: pagination.limit=20",
        annotations(
            title = "Get Code History",
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    pub async fn tokenspot_get_code_history(
        &self,
        Parameters(params): Parameters<CodeHistoryParams>,
    ) -> Result<Json<CodeListResult>, McpError> {
        if let Some(ref currency) = params.currency {
            validate_currency(currency)?;
        }
        let q = build_query(vec![
            query_param("currency", &params.currency),
            query_param_display("used", &params.used),
            query_param("start_time", &params.pagination.start_time),
            query_param("end_time", &params.pagination.end_time),
            query_param_display("order_by", &params.pagination.order_by),
            query_param("start_id", &params.pagination.start_id),
            query_param("end_id", &params.pagination.end_id),
            query_param_i64("limit", &params.pagination.limit),
        ]);
        match self
            .client
            .private_get::<Vec<TokenSpotCode>>(endpoints::CODE_HISTORY, &q)
            .await
        {
            Ok(mut data) => {
                // PII: per-code client_ids (see utils::pii_masker).
                data.mask_pii();
                Ok(Json::Output(rmcp::Json(CodeListResult {
                    codes: data,
                    // One disclosure per response (never per row).
                    masking_note: pii_masking_note("Client IDs are masked."),
                })))
            }
            Err(e) => Ok(Json::error(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TokenSpotClient;
    use crate::utils::address_masker::{_test_set_codes_masking_enabled, MASKING_TEST_LOCK};
    use rmcp::handler::server::wrapper::Parameters;

    /// The funds-first gate: under masking (default) code creation is
    /// refused BEFORE any HTTP — a masked code is irrecoverable, so the call
    /// would commit funds to an unusable code.
    #[tokio::test]
    #[expect(
        clippy::await_holding_lock,
        reason = "deliberate: the std guard must span set-flag → guard-read → restore; the awaited \
                  future never takes this lock and the test owns its current-thread runtime, so \
                  the lint's deadlock/starvation concern does not apply — only sibling test \
                  threads block, which is the intended serialization (see MASKING_TEST_LOCK)"
    )]
    async fn create_code_refuses_while_code_masking_is_enabled() {
        // Serialized against the other codes-flag writers — see MASKING_TEST_LOCK.
        let _guard = MASKING_TEST_LOCK.lock().expect("masking test lock");
        _test_set_codes_masking_enabled(true);
        let server = TokenSpotServer::new();
        let err = server
            .tokenspot_create_code(Parameters(CreateCodeParams {
                currency: "usdt".to_string(),
                amount: "100".to_string(),
                client_id: None,
            }))
            .await
            .err()
            .expect("masked code creation must be refused before any HTTP");
        let msg = err.to_string();
        assert!(msg.contains("EXCHANGE_MASK_CODES=false"), "names the opt-out: {msg}");
        assert!(msg.contains("blocked while code masking"), "names the condition: {msg}");
        assert!(msg.contains("unusable code"), "explains WHY (funds committed): {msg}");
    }

    /// The gate OPENS when masking is off — proven by what happens next: the
    /// call proceeds past the guard into the client layer. The client is
    /// constructed with a SHORT secret (<32 bytes), so signing fails cleanly
    /// and deterministically (entropy floor) and the failure surfaces as an
    /// IN-BAND tool error (`Ok(Json::Error(..))`) — no network is ever
    /// touched, yet a protocol error (`Err`, the guard's shape) would fail
    /// the assertion.
    #[tokio::test]
    #[expect(
        clippy::await_holding_lock,
        reason = "deliberate: the std guard must span set-flag → guard-read → restore (the flake \
                  this lock exists for lives inside the await); same safety argument as the \
                  sibling refusal test"
    )]
    async fn create_code_gate_opens_when_code_masking_is_disabled() {
        // Serialized against the other codes-flag writers — see MASKING_TEST_LOCK.
        // Without the lock, a parallel toggler's set/restore can flip the
        // flag between our `false` write and the guard's read (a live
        // llvm-cov failure, exactly this shape).
        let _guard = MASKING_TEST_LOCK.lock().expect("masking test lock");
        _test_set_codes_masking_enabled(false);
        let server = TokenSpotServer::from_client(TokenSpotClient::with_credentials(
            "test-key-uid".to_string(),
            "short-secret".to_string(),
        ));
        let result = server
            .tokenspot_create_code(Parameters(CreateCodeParams {
                currency: "usdt".to_string(),
                amount: "100".to_string(),
                client_id: None,
            }))
            .await;
        // Restore the secure default for any test that runs after this one.
        _test_set_codes_masking_enabled(true);
        match result {
            Ok(Json::Error(e)) => {
                let sc = e.structured_content.expect("in-band error metadata");
                assert_eq!(
                    sc.get("type").and_then(|v| v.as_str()),
                    Some("internal_error"),
                    "the short-secret signing failure — i.e. the call got PAST the guard: {sc}"
                );
            }
            Ok(Json::Output(_)) => panic!("gate opened, but the short secret must fail signing — no success expected"),
            Err(err) => panic!("gate must open when masking is off — got a guard-shaped protocol error: {err}"),
        }
    }
}
