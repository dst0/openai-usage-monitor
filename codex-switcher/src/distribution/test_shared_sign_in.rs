//! Synthetic credentials shaped like ChatGPT Desktop 26.1209 after it switched
//! the selected workspace inside one sign-in (P6 in
//! `docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`): the
//! access token and `tokens.account_id` name the newly selected workspace, the
//! ID token still names the workspace of the original sign-in, and the
//! refresh token and `login_owner_id` stay those of that sign-in.

use crate::models::{AccountConfig, AccountsFile, AuthJson, AuthTokens, Settings};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

pub const EMAIL: &str = "owner@example.test";
pub const TEAM: &str = "ws-team";
pub const PLUS: &str = "ws-plus";
pub const EDU: &str = "ws-edu";
pub const USER: &str = "user-owner";
/// The sign-in Desktop holds: started in the Team workspace.
pub const LOGIN_A: &str = "login-owner-a";
/// An earlier, separate sign-in of the same email in the Plus workspace.
pub const LOGIN_B: &str = "login-owner-b";

/// A JWT-shaped token with the claims the Monitor decodes. Its signature is
/// never checked; `generation` keeps otherwise equal tokens distinct.
pub fn jwt(email: &str, workspace: &str, plan: &str, user: &str, generation: &str) -> String {
    let claims = serde_json::json!({
        "email": email,
        "https://api.openai.com/profile": { "email": email },
        "https://api.openai.com/auth": {
            "chatgpt_account_id": workspace,
            "chatgpt_plan_type": plan,
            "chatgpt_user_id": user,
        },
        "generation": generation,
    });
    format!(
        "header.{}.signature",
        URL_SAFE_NO_PAD.encode(claims.to_string())
    )
}

/// One OAuth sign-in: its refresh token, ID token, and login owner are shared
/// by every workspace Desktop selects inside it.
#[derive(Clone)]
pub struct SignIn {
    pub email: &'static str,
    pub user: &'static str,
    pub login_owner: Option<&'static str>,
    pub refresh: String,
    pub id_token: String,
}

impl SignIn {
    pub fn team_login() -> Self {
        Self {
            email: EMAIL,
            user: USER,
            login_owner: Some(LOGIN_A),
            refresh: "rt-login-a-1".into(),
            id_token: jwt(EMAIL, TEAM, "team", USER, "id-a-1"),
        }
    }

    pub fn plus_login() -> Self {
        Self {
            email: EMAIL,
            user: USER,
            login_owner: Some(LOGIN_B),
            refresh: "rt-login-b-1".into(),
            id_token: jwt(EMAIL, PLUS, "plus", USER, "id-b-1"),
        }
    }

    pub fn with_refresh(mut self, refresh: &str) -> Self {
        self.refresh = refresh.into();
        self
    }

    /// The tokens Desktop writes with `workspace` selected.
    pub fn tokens(&self, workspace: &str, plan: &str, generation: &str) -> AuthTokens {
        let mut extra = serde_json::Map::new();
        if let Some(owner) = self.login_owner {
            extra.insert("login_owner_id".into(), owner.into());
        }
        extra.insert(
            "oauth_provenance".into(),
            serde_json::json!({ "issuer": "https://auth.example.test", "client_id": "app" }),
        );
        AuthTokens {
            access_token: jwt(self.email, workspace, plan, self.user, generation),
            refresh_token: Some(self.refresh.clone()),
            id_token: Some(self.id_token.clone()),
            account_id: Some(workspace.into()),
            extra,
        }
    }
}

pub fn id_of(email: &str, workspace: &str) -> String {
    crate::setup::build_predictable_account_id(email, workspace)
}

pub fn account(email: &str, workspace: &str, plan: &str, tokens: AuthTokens) -> AccountConfig {
    AccountConfig {
        id: id_of(email, workspace),
        name: None,
        email: email.into(),
        plan_type: plan.into(),
        account_id: workspace.into(),
        tokens,
        enabled: true,
        priority: 0,
        last_primary_percentage: 100.0,
        last_reset_time: None,
        last_reset_after_seconds: None,
        last_weekly_percentage: None,
        last_weekly_reset_time: None,
        last_weekly_reset_after_seconds: None,
        last_credits: None,
        last_error: None,
        last_checked: None,
        plan_multiplier: None,
        multiplier_is_manual: None,
        last_multiplier_checked: None,
        organization_name: None,
    }
}

/// The registry's Team account, saved from the sign-in Desktop still holds.
pub fn team_account() -> AccountConfig {
    account(
        EMAIL,
        TEAM,
        "team",
        SignIn::team_login().tokens(TEAM, "team", "team-1"),
    )
}

/// The registry's Plus account, saved from an earlier separate sign-in.
pub fn plus_account() -> AccountConfig {
    let mut plus = account(
        EMAIL,
        PLUS,
        "plus",
        SignIn::plus_login().tokens(PLUS, "plus", "plus-1"),
    );
    plus.plan_multiplier = Some(20.0);
    plus
}

/// A colleague in the Team workspace with a sign-in of their own.
pub fn colleague_account() -> AccountConfig {
    let colleague = SignIn {
        email: "colleague@example.test",
        user: "user-colleague",
        login_owner: Some("login-owner-c"),
        refresh: "rt-login-c-1".into(),
        id_token: jwt(
            "colleague@example.test",
            TEAM,
            "team",
            "user-colleague",
            "id-c-1",
        ),
    };
    account(
        "colleague@example.test",
        TEAM,
        "team",
        colleague.tokens(TEAM, "team", "colleague-1"),
    )
}

/// Desktop's `auth.json` after it selected Plus inside the Team sign-in.
pub fn live_after_switch() -> AuthJson {
    auth(SignIn::team_login().tokens(PLUS, "plus", "live-1"))
}

pub fn auth(tokens: AuthTokens) -> AuthJson {
    AuthJson {
        auth_mode: Some("chatgpt".into()),
        openai_api_key: None,
        tokens: Some(tokens),
        last_refresh: None,
        extra: Default::default(),
    }
}

pub fn registry(accounts: Vec<AccountConfig>, active_workspace: &str) -> AccountsFile {
    AccountsFile {
        active_account_id: Some(id_of(EMAIL, active_workspace)),
        settings: Settings::default(),
        accounts,
    }
}

/// The registry after the daemon bound the live Plus selection.
pub fn bound_registry() -> AccountsFile {
    let mut plus = plus_account();
    plus.tokens = live_after_switch().tokens.unwrap();
    registry(vec![team_account(), plus, colleague_account()], PLUS)
}

pub fn find<'a>(file: &'a AccountsFile, email: &str, workspace: &str) -> &'a AccountConfig {
    let id = id_of(email, workspace);
    file.accounts
        .iter()
        .find(|account| account.id == id)
        .unwrap_or_else(|| panic!("no saved account for {workspace}"))
}

pub fn snapshot(file: &AccountsFile) -> serde_json::Value {
    serde_json::to_value(file).unwrap()
}

pub fn with_login_owner(mut tokens: AuthTokens, owner: Option<&str>) -> AuthTokens {
    match owner {
        Some(owner) => tokens.extra.insert("login_owner_id".into(), owner.into()),
        None => tokens.extra.remove("login_owner_id"),
    };
    tokens
}
