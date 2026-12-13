//! P6: the daemon follows the workspace ChatGPT Desktop selected inside one
//! sign-in, keeps every workspace of that sign-in on its single-use refresh
//! token, and still refuses tokens of another email or login owner.

use super::daemon_account_sync_service::DaemonAccountSyncService;
use super::desktop_binding_refusal::DesktopBindingRefusal;
use super::test_helper::TestEnv;
use super::test_shared_sign_in::*;
use crate::models::{AccountsFile, AuthJson};
use crate::storage::{load_accounts, save_accounts, write_active_auth_json};

fn sync(file: &mut AccountsFile, live: &AuthJson) -> Result<bool, &'static str> {
    DaemonAccountSyncService::try_sync_active_tokens(file, live)
        .map_err(DesktopBindingRefusal::code)
}

fn refusal(file: &AccountsFile, live: &AuthJson) -> Option<&'static str> {
    DaemonAccountSyncService::binding_refusal(file, live).map(DesktopBindingRefusal::code)
}

fn refresh_of(file: &AccountsFile, email: &str, workspace: &str) -> Option<String> {
    find(file, email, workspace).tokens.refresh_token.clone()
}

#[test]
fn a_workspace_switch_inside_one_sign_in_binds_the_selected_workspace() {
    let mut file = registry(
        vec![team_account(), plus_account(), colleague_account()],
        TEAM,
    );
    let live = live_after_switch();
    let live_tokens = live.tokens.clone().unwrap();
    assert_eq!(refusal(&file, &live), Some("active_account_differs"));

    assert_eq!(sync(&mut file, &live), Ok(true));

    assert_eq!(file.active_account_id, Some(id_of(EMAIL, PLUS)));
    let plus = find(&file, EMAIL, PLUS);
    assert_eq!(plus.tokens, live_tokens);
    // The ID token still names the Team workspace; the access token decides.
    assert_eq!(plus.plan_type, "plus");
    assert_eq!(plus.account_id, PLUS);
    assert_eq!(plus.plan_multiplier, Some(20.0));
    let team = find(&file, EMAIL, TEAM);
    assert_eq!(team.tokens, team_account().tokens);
    assert_eq!(team.plan_type, "team");
    assert_eq!(
        serde_json::to_value(find(&file, "colleague@example.test", TEAM)).unwrap(),
        serde_json::to_value(colleague_account()).unwrap()
    );
    assert_eq!(refusal(&file, &live), None);
    assert_eq!(sync(&mut file, &live), Ok(false));
}

#[test]
fn a_rotated_refresh_token_reaches_every_workspace_of_the_sign_in() {
    // A third workspace of the same email from the separate Plus sign-in.
    let edu = account(
        EMAIL,
        EDU,
        "edu",
        SignIn::plus_login().tokens(EDU, "edu", "edu-1"),
    );
    let mut file = bound_registry();
    file.accounts.push(edu.clone());
    let rotated = auth(
        SignIn::team_login()
            .with_refresh("rt-login-a-2")
            .tokens(PLUS, "plus", "live-2"),
    );

    assert_eq!(sync(&mut file, &rotated), Ok(true));

    assert_eq!(
        find(&file, EMAIL, PLUS).tokens,
        rotated.tokens.clone().unwrap()
    );
    let team = find(&file, EMAIL, TEAM);
    assert_eq!(team.tokens.refresh_token.as_deref(), Some("rt-login-a-2"));
    // Only the single-use refresh token moves; Team keeps its own workspace.
    assert_eq!(team.tokens.access_token, team_account().tokens.access_token);
    assert_eq!(team.tokens.id_token, team_account().tokens.id_token);
    assert_eq!(team.tokens.account_id.as_deref(), Some(TEAM));
    assert_eq!(refresh_of(&file, EMAIL, EDU), edu.tokens.refresh_token);
    assert_eq!(
        refresh_of(&file, "colleague@example.test", TEAM),
        colleague_account().tokens.refresh_token
    );
    assert_eq!(refusal(&file, &rotated), None);
}

#[test]
fn selecting_the_first_workspace_again_binds_it_back() {
    let mut file = bound_registry();
    let back = auth(SignIn::team_login().tokens(TEAM, "team", "live-3"));

    assert_eq!(sync(&mut file, &back), Ok(true));

    assert_eq!(file.active_account_id, Some(id_of(EMAIL, TEAM)));
    assert_eq!(
        find(&file, EMAIL, TEAM).tokens,
        back.tokens.clone().unwrap()
    );
    assert_eq!(
        find(&file, EMAIL, PLUS).tokens,
        live_after_switch().tokens.unwrap()
    );
    assert_eq!(refusal(&file, &back), None);
}

#[test]
fn a_new_workspace_of_the_sign_in_is_saved_as_its_own_account() {
    let mut file = registry(vec![team_account(), colleague_account()], TEAM);
    let live = live_after_switch();

    assert_eq!(sync(&mut file, &live), Ok(true));

    assert_eq!(file.accounts.len(), 3);
    assert_eq!(file.active_account_id, Some(id_of(EMAIL, PLUS)));
    let plus = find(&file, EMAIL, PLUS);
    assert_eq!(plus.tokens, live.tokens.clone().unwrap());
    assert_eq!(plus.plan_type, "plus");
    assert_eq!(find(&file, EMAIL, TEAM).tokens, team_account().tokens);
    assert_eq!(refusal(&file, &live), None);
}

#[test]
fn the_daemon_saves_the_binding_and_the_registry_keeps_both_workspaces() {
    let _env = TestEnv::new("shared_sign_in_daemon");
    save_accounts(&registry(
        vec![team_account(), plus_account(), colleague_account()],
        TEAM,
    ))
    .unwrap();
    let live = live_after_switch();
    write_active_auth_json(&live).unwrap();
    let mut file = load_accounts().unwrap();

    assert_eq!(
        DaemonAccountSyncService::sync_active_tokens(&mut file),
        Ok(true)
    );

    // Loading runs the duplicate auto-heal, which must not merge workspaces
    // that now share one refresh token.
    let saved = load_accounts().unwrap();
    assert_eq!(saved.accounts.len(), 3);
    assert_eq!(saved.active_account_id, Some(id_of(EMAIL, PLUS)));
    assert_eq!(
        find(&saved, EMAIL, PLUS).tokens,
        live.tokens.clone().unwrap()
    );
    assert_eq!(find(&saved, EMAIL, TEAM).tokens, team_account().tokens);
    assert_eq!(
        DaemonAccountSyncService::verify_live_active_binding(&saved),
        Ok(())
    );
}

fn assert_refused(mut file: AccountsFile, live: &AuthJson, code: &'static str) {
    let before = snapshot(&file);
    assert_eq!(sync(&mut file, live), Err(code));
    assert_eq!(snapshot(&file), before);
    assert!(refusal(&file, live).is_some());
}

#[test]
fn a_refresh_token_saved_under_another_email_is_still_refused() {
    let mut colleague = colleague_account();
    colleague.tokens.refresh_token = Some(SignIn::team_login().refresh);
    assert_refused(
        registry(vec![team_account(), plus_account(), colleague], TEAM),
        &live_after_switch(),
        "token_saved_under_other_account",
    );
}

#[test]
fn an_id_token_saved_under_another_email_is_still_refused() {
    let mut colleague = colleague_account();
    colleague.tokens.id_token = Some(SignIn::team_login().id_token);
    assert_refused(
        registry(vec![team_account(), plus_account(), colleague], TEAM),
        &live_after_switch(),
        "token_saved_under_other_account",
    );
}

#[test]
fn a_refresh_token_saved_under_another_login_owner_is_refused() {
    let mut team = team_account();
    team.tokens = with_login_owner(team.tokens, Some("login-owner-z"));
    assert_refused(
        registry(vec![team, plus_account(), colleague_account()], TEAM),
        &live_after_switch(),
        "login_owner_differs",
    );
}

#[test]
fn a_selected_workspace_the_access_token_contradicts_is_refused() {
    let mut tokens = SignIn::team_login().tokens(TEAM, "team", "live-4");
    tokens.account_id = Some(PLUS.into());
    assert_refused(
        registry(vec![team_account(), plus_account()], TEAM),
        &auth(tokens),
        "workspace_claims_conflict",
    );
}

#[test]
fn the_live_access_token_saved_under_another_workspace_is_refused() {
    let live = live_after_switch();
    let mut team = team_account();
    team.tokens.access_token = live.tokens.as_ref().unwrap().access_token.clone();
    assert_refused(
        registry(vec![team, plus_account()], TEAM),
        &live,
        "token_saved_under_other_account",
    );
}

#[test]
fn a_selected_account_of_another_user_is_refused() {
    let mut plus = plus_account();
    plus.tokens.access_token = jwt(EMAIL, PLUS, "plus", "user-someone-else", "plus-1");
    assert_refused(
        registry(vec![team_account(), plus], TEAM),
        &live_after_switch(),
        "saved_identity_differs",
    );
}

#[test]
fn live_tokens_without_a_login_owner_keep_the_strict_rule() {
    let live = auth(with_login_owner(live_after_switch().tokens.unwrap(), None));
    assert_refused(
        registry(vec![team_account(), plus_account()], TEAM),
        &live,
        "saved_identity_differs",
    );
}

#[test]
fn binding_requires_the_selected_workspace_to_be_active_with_the_live_tokens() {
    let live = live_after_switch();
    let mut file = bound_registry();
    assert_eq!(refusal(&file, &live), None);
    file.active_account_id = Some(id_of(EMAIL, TEAM));
    assert_eq!(refusal(&file, &live), Some("active_account_differs"));
}

#[test]
fn binding_after_a_failing_streak_replaces_the_stale_refresh_token_everywhere() {
    // Desktop rotated the sign-in's refresh token while every tick failed,
    // so the Team account still holds an older, already used one.
    let mut team = team_account();
    team.tokens.refresh_token = Some("rt-login-a-0".into());
    let mut file = registry(vec![team, plus_account(), colleague_account()], TEAM);
    let live = live_after_switch();

    assert_eq!(sync(&mut file, &live), Ok(true));

    let live_refresh = SignIn::team_login().refresh;
    assert_eq!(refresh_of(&file, EMAIL, TEAM), Some(live_refresh.clone()));
    assert_eq!(refresh_of(&file, EMAIL, PLUS), Some(live_refresh));
    assert_eq!(
        find(&file, EMAIL, TEAM).tokens.access_token,
        team_account().tokens.access_token
    );
}

#[test]
fn the_replaced_sign_in_of_the_selected_account_reaches_no_other_workspace() {
    // Plus held a separate sign-in (login B), also saved for Edu.
    let edu = account(
        EMAIL,
        EDU,
        "edu",
        SignIn::plus_login().tokens(EDU, "edu", "edu-1"),
    );
    let mut file = registry(vec![team_account(), plus_account(), edu.clone()], TEAM);

    assert_eq!(sync(&mut file, &live_after_switch()), Ok(true));

    let old_plus_refresh = plus_account().tokens.refresh_token;
    assert_ne!(refresh_of(&file, EMAIL, TEAM), old_plus_refresh);
    assert_eq!(find(&file, EMAIL, EDU).tokens, edu.tokens);

    // Edu then holding the live refresh token is another sign-in's copy.
    let mut file = bound_registry();
    let mut edu = edu;
    edu.tokens.refresh_token = Some(SignIn::team_login().refresh);
    file.accounts.push(edu);
    assert_refused(file, &live_after_switch(), "login_owner_differs");
}
