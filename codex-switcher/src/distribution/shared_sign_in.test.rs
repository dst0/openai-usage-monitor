//! P6: which live tokens form a shared sign-in, and which saved accounts
//! belong to it.

use super::SharedSignIn;
use crate::distribution::desktop_binding_refusal::DesktopBindingRefusal;
use crate::distribution::test_shared_sign_in::*;
use crate::models::AuthTokens;

fn email_of(tokens: &AuthTokens) -> Option<String> {
    crate::oauth::consistent_jwt_email(tokens).unwrap()
}

fn live_tokens() -> AuthTokens {
    live_after_switch().tokens.unwrap()
}

#[test]
fn only_a_confirmed_workspace_with_a_login_owner_forms_a_shared_sign_in() {
    let live = live_tokens();
    let email = email_of(&live);
    assert!(SharedSignIn::of(&live, email.as_deref()).unwrap().is_some());

    let without_owner = with_login_owner(live.clone(), None);
    assert!(SharedSignIn::of(&without_owner, email.as_deref())
        .unwrap()
        .is_none());

    let mut default_workspace = live.clone();
    default_workspace.account_id = Some("default".into());
    assert!(SharedSignIn::of(&default_workspace, email.as_deref())
        .unwrap()
        .is_none());

    let mut unclaimed = live.clone();
    unclaimed.access_token = "header.e30.signature".into();
    assert!(SharedSignIn::of(&unclaimed, email.as_deref())
        .unwrap()
        .is_none());

    assert!(SharedSignIn::of(&live, Some("user@openai.com"))
        .unwrap()
        .is_none());
    assert!(SharedSignIn::of(&live, None).unwrap().is_none());
}

#[test]
fn a_contradicting_workspace_claim_is_refused_even_without_a_login_owner() {
    // Older Desktop builds wrote no login owner; a token whose selected
    // workspace contradicts its own access token still never binds.
    let mut tokens = with_login_owner(SignIn::team_login().tokens(TEAM, "team", "x"), None);
    tokens.account_id = Some(PLUS.into());
    let email = email_of(&tokens);
    assert_eq!(
        SharedSignIn::of(&tokens, email.as_deref()).err(),
        Some(DesktopBindingRefusal::WorkspaceClaimsConflict)
    );
}

fn binding(
    accounts: &[crate::models::AccountConfig],
) -> Result<super::SignInBinding, DesktopBindingRefusal> {
    let live = live_tokens();
    let email = email_of(&live);
    SharedSignIn::of(&live, email.as_deref())
        .unwrap()
        .unwrap()
        .binding(accounts)
}

#[test]
fn an_account_without_a_login_owner_joins_only_through_a_shared_token() {
    let mut shares_id = team_account();
    shares_id.tokens = with_login_owner(shares_id.tokens, None);
    shares_id.tokens.refresh_token = Some("rt-login-a-0".into());
    let mut shares_nothing = shares_id.clone();
    shares_nothing.tokens.id_token = Some(jwt(EMAIL, TEAM, "team", USER, "id-other"));

    let joined = binding(&[plus_account(), shares_id]).unwrap();
    assert_eq!(joined.selected, Some(0));
    assert_eq!(joined.siblings, vec![1]);
    let ignored = binding(&[plus_account(), shares_nothing]).unwrap();
    assert!(ignored.siblings.is_empty());
}

#[test]
fn another_email_with_the_same_login_owner_is_never_a_sibling() {
    let mut stranger = colleague_account();
    stranger.tokens = with_login_owner(stranger.tokens, Some(LOGIN_A));
    let found = binding(&[team_account(), plus_account(), stranger]).unwrap();
    assert_eq!(found.selected, Some(1));
    assert_eq!(found.siblings, vec![0]);
}

#[test]
fn a_sibling_of_another_user_is_skipped_or_refused() {
    let mut other_user = team_account();
    other_user.tokens.access_token = jwt(EMAIL, TEAM, "team", "user-someone-else", "team-1");
    let mut unrelated = other_user.clone();
    unrelated.tokens.refresh_token = Some("rt-unrelated".into());
    unrelated.tokens.id_token = Some(jwt(EMAIL, TEAM, "team", "user-someone-else", "id-x"));

    assert!(binding(&[plus_account(), unrelated])
        .unwrap()
        .siblings
        .is_empty());
    assert_eq!(
        binding(&[plus_account(), other_user]).err(),
        Some(DesktopBindingRefusal::TokenSavedUnderOtherAccount)
    );
}

#[test]
fn a_saved_email_in_another_case_is_the_same_account() {
    let mut plus = plus_account();
    plus.email = "Owner@Example.TEST".into();
    assert_eq!(binding(&[team_account(), plus]).unwrap().selected, Some(1));
}

#[test]
fn a_duplicate_of_the_selected_workspace_is_never_a_sibling() {
    let mut duplicate = plus_account();
    duplicate.id = "legacy-plus".into();
    let found = binding(&[plus_account(), team_account(), duplicate.clone()]).unwrap();
    assert_eq!(found.selected, Some(0));
    assert_eq!(found.siblings, vec![1]);

    duplicate.tokens.refresh_token = SignIn::team_login().refresh.into();
    assert_eq!(
        binding(&[plus_account(), team_account(), duplicate]).err(),
        Some(DesktopBindingRefusal::TokenSavedUnderSeveralAccounts)
    );
}

#[test]
fn a_blank_refresh_token_is_never_shared_or_copied() {
    let mut live = live_tokens();
    live.refresh_token = Some("  ".into());
    let email = email_of(&live);
    let sign_in = SharedSignIn::of(&live, email.as_deref()).unwrap().unwrap();
    let mut blank = team_account();
    blank.tokens = with_login_owner(blank.tokens, None);
    blank.tokens.refresh_token = Some("  ".into());
    blank.tokens.id_token = None;

    let mut accounts = vec![plus_account(), blank];
    let found = sign_in.binding(&accounts).unwrap();
    assert!(found.siblings.is_empty());

    let mut team = team_account();
    team.tokens.refresh_token = Some("rt-login-a-0".into());
    accounts[1] = team;
    let found = sign_in.binding(&accounts).unwrap();
    assert_eq!(found.siblings, vec![1]);
    assert!(!sign_in.share_sign_in(&mut accounts, &found.siblings));
    assert_eq!(
        accounts[1].tokens.refresh_token.as_deref(),
        Some("rt-login-a-0")
    );
}

#[test]
fn sharing_fills_a_missing_login_owner_so_the_link_survives_rotation() {
    let live = live_tokens();
    let email = email_of(&live);
    let sign_in = SharedSignIn::of(&live, email.as_deref()).unwrap().unwrap();
    let mut team = team_account();
    team.tokens = with_login_owner(team.tokens, None);
    let mut accounts = vec![plus_account(), team];
    let found = sign_in.binding(&accounts).unwrap();

    assert!(sign_in.share_sign_in(&mut accounts, &found.siblings));
    assert_eq!(
        accounts[1].tokens.extra.get("login_owner_id"),
        Some(&serde_json::Value::from(LOGIN_A))
    );
    assert!(!sign_in.share_sign_in(&mut accounts, &found.siblings));
}
