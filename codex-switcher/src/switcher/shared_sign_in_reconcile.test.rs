//! P6: switch and distribution handoffs reconcile a live sign-in that Desktop
//! moved to another workspace, and save its refresh token for every workspace
//! of that sign-in.

use super::ActiveAuthRegistrySyncService;
use crate::distribution::test_shared_sign_in::*;
use crate::storage::test_codex_home::TestCodexHome;
use crate::storage::{load_accounts, save_accounts, write_active_auth_json};

#[test]
fn reconcile_binds_the_selected_workspace_of_a_shared_sign_in() {
    let mut file = registry(
        vec![team_account(), plus_account(), colleague_account()],
        TEAM,
    );
    let live = live_after_switch();

    assert_eq!(
        ActiveAuthRegistrySyncService::reconcile(&mut file, &live),
        Ok(true)
    );

    assert_eq!(file.active_account_id, Some(id_of(EMAIL, PLUS)));
    assert_eq!(
        find(&file, EMAIL, PLUS).tokens,
        live.tokens.clone().unwrap()
    );
    assert_eq!(find(&file, EMAIL, TEAM).tokens, team_account().tokens);
}

#[test]
fn reconcile_saves_a_rotated_refresh_token_for_every_workspace_of_the_sign_in() {
    let mut file = bound_registry();
    let rotated = auth(
        SignIn::team_login()
            .with_refresh("rt-login-a-2")
            .tokens(PLUS, "plus", "live-2"),
    );

    assert_eq!(
        ActiveAuthRegistrySyncService::reconcile(&mut file, &rotated),
        Ok(true)
    );

    assert_eq!(
        find(&file, EMAIL, PLUS).tokens,
        rotated.tokens.clone().unwrap()
    );
    let team = find(&file, EMAIL, TEAM);
    assert_eq!(team.tokens.refresh_token.as_deref(), Some("rt-login-a-2"));
    assert_eq!(team.tokens.access_token, team_account().tokens.access_token);
    assert_eq!(
        find(&file, "colleague@example.test", TEAM).tokens,
        colleague_account().tokens
    );
}

#[test]
fn reconcile_still_refuses_a_token_of_another_email_or_login_owner() {
    let live = live_after_switch();
    let mut colleague = colleague_account();
    colleague.tokens.refresh_token = Some(SignIn::team_login().refresh);
    let mut other_owner = team_account();
    other_owner.tokens = with_login_owner(other_owner.tokens, Some("login-owner-z"));
    for file in [
        registry(vec![team_account(), plus_account(), colleague], TEAM),
        registry(vec![other_owner, plus_account()], TEAM),
    ] {
        let mut file = file;
        let before = snapshot(&file);
        assert!(ActiveAuthRegistrySyncService::reconcile(&mut file, &live).is_err());
        assert_eq!(snapshot(&file), before);
    }
}

#[test]
fn reconcile_refuses_a_selected_workspace_the_access_token_contradicts() {
    let mut tokens = SignIn::team_login().tokens(TEAM, "team", "live-4");
    tokens.account_id = Some(PLUS.into());
    let mut file = registry(vec![team_account(), plus_account()], TEAM);
    let before = snapshot(&file);

    assert!(ActiveAuthRegistrySyncService::reconcile(&mut file, &auth(tokens)).is_err());
    assert_eq!(snapshot(&file), before);
}

#[test]
fn a_switch_handoff_persists_the_binding_without_merging_workspaces() {
    let _home = TestCodexHome::new("shared_sign_in_handoff");
    save_accounts(&registry(
        vec![team_account(), plus_account(), colleague_account()],
        TEAM,
    ))
    .unwrap();
    let live = live_after_switch();
    write_active_auth_json(&live).unwrap();
    let mut file = load_accounts().unwrap();

    let observed = ActiveAuthRegistrySyncService::sync_from_disk(&mut file).unwrap();

    assert_eq!(observed, Some(live.clone()));
    let saved = load_accounts().unwrap();
    assert_eq!(saved.accounts.len(), 3);
    assert_eq!(saved.active_account_id, Some(id_of(EMAIL, PLUS)));
    assert_eq!(find(&saved, EMAIL, PLUS).tokens, live.tokens.unwrap());
}
