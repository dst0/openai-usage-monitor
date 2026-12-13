use crate::models::{AuthTokens, OAuthTokenResponse};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

pub const OAUTH_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
pub const OAUTH_TOKEN_URL: &str = "https://auth.openai.com/oauth/token";

/// The decoded payload of a JWT. Signatures are not verified: these claims
/// only cross-check identities that the Monitor already holds.
pub fn jwt_claims(token: &str) -> Option<Value> {
    let payload_b64 = token.split('.').nth(1)?;
    // Add padding if needed
    let mut padded = payload_b64.to_string();
    while !padded.len().is_multiple_of(4) {
        padded.push('=');
    }
    let decoded_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&padded))
        .ok()?;
    serde_json::from_slice(&decoded_bytes).ok()
}

pub fn extract_jwt_metadata(token: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(json_val) = token.and_then(jwt_claims) else {
        return (None, None);
    };

    let email = json_val
        .get("email")
        .and_then(|v| v.as_str())
        .or_else(|| {
            json_val
                .get("https://api.openai.com/profile")
                .and_then(|p| p.get("email"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string());

    let plan = json_val
        .get("https://api.openai.com/auth")
        .and_then(|a| a.get("chatgpt_plan_type"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    (email, plan)
}

pub fn extract_jwt_metadata_from_tokens(tokens: &AuthTokens) -> (Option<String>, Option<String>) {
    let (id_email, id_plan) = extract_jwt_metadata(tokens.id_token.as_deref());
    let (acc_email, acc_plan) = extract_jwt_metadata(Some(&tokens.access_token));

    let email = id_email.or(acc_email);
    let plan = id_plan.or(acc_plan);

    (email, plan)
}

/// `consistent_jwt_email` refusals; the daemon maps them to binding reasons.
pub const TOKEN_EMAIL_UNUSABLE: &str = "Token email identity is unusable";
pub const TOKEN_EMAILS_CONFLICT: &str = "Token email identities conflict";

/// Returns the decoded email claim for account binding. This checks
/// consistency between local token claims; it does not verify JWT signatures.
pub fn consistent_jwt_email(tokens: &AuthTokens) -> Result<Option<String>, String> {
    let id_email = extract_jwt_metadata(tokens.id_token.as_deref()).0;
    let access_email = extract_jwt_metadata(Some(&tokens.access_token)).0;
    for email in [id_email.as_deref(), access_email.as_deref()]
        .into_iter()
        .flatten()
    {
        let email = email.trim();
        if !email.contains('@')
            || email.eq_ignore_ascii_case("user@openai.com")
            || email.eq_ignore_ascii_case("current-user")
        {
            return Err(TOKEN_EMAIL_UNUSABLE.into());
        }
    }
    if id_email
        .as_deref()
        .zip(access_email.as_deref())
        .is_some_and(|(id, access)| !id.trim().eq_ignore_ascii_case(access.trim()))
    {
        return Err(TOKEN_EMAILS_CONFLICT.into());
    }
    Ok(id_email
        .or(access_email)
        .map(|email| email.trim().to_string()))
}

pub fn refresh_access_token(tokens: &mut AuthTokens) -> Result<(), String> {
    let refresh_token = tokens
        .refresh_token
        .as_ref()
        .ok_or_else(|| "No refresh token available to refresh access token".to_string())?;

    let resp = match ureq::post(OAUTH_TOKEN_URL)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("User-Agent", "Codex/1.0")
        .send_form(&[
            ("client_id", OAUTH_CLIENT_ID),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ]) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            if body.contains("refresh_token_invalidated")
                || body.contains("token_revoked")
                || body.contains("invalid_grant")
                || body.contains("Your session has ended")
            {
                return Err("Session ended (logged out in app). Re-login required.".to_string());
            }
            return Err(format!("OAuth token refresh failed with HTTP {}", code));
        }
        Err(e) => return Err(format!("OAuth token refresh request failed: {}", e)),
    };

    let token_resp: OAuthTokenResponse = resp
        .into_json()
        .map_err(|e| format!("Failed to parse OAuth token response: {}", e))?;

    tokens.access_token = token_resp.access_token;
    if let Some(new_refresh) = token_resp.refresh_token {
        tokens.refresh_token = Some(new_refresh);
    }
    if let Some(new_id) = token_resp.id_token {
        tokens.id_token = Some(new_id);
    }

    Ok(())
}
