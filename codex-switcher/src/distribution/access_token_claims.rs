use crate::models::AuthTokens;

const AUTH_CLAIM: &str = "https://api.openai.com/auth";

/// What an access token says about its workspace, user, and plan. Desktop
/// reissues the access token when it selects another workspace, while the ID
/// token can still describe the workspace of the original sign-in.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AccessTokenClaims {
    pub workspace: Option<String>,
    pub user: Option<String>,
    pub plan: Option<String>,
}

impl AccessTokenClaims {
    pub fn of(tokens: &AuthTokens) -> Self {
        let Some(auth) = crate::oauth::jwt_claims(&tokens.access_token)
            .and_then(|claims| claims.get(AUTH_CLAIM).cloned())
        else {
            return Self::default();
        };
        let text = |key: &str| {
            auth.get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        Self {
            workspace: text("chatgpt_account_id"),
            user: text("chatgpt_user_id").or_else(|| text("user_id")),
            plan: text("chatgpt_plan_type"),
        }
    }
}
