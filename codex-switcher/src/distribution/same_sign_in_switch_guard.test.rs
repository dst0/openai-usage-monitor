//! P6: which moves the Monitor refuses because only ChatGPT can switch the
//! workspace inside one sign-in.

use super::SameSignInSwitchGuard;
use crate::distribution::distribution_plan::DistributionPlan;
use crate::distribution::test_shared_sign_in::*;
use crate::models::AccountConfig;

fn without_owner(mut account: AccountConfig) -> AccountConfig {
    account.tokens = with_login_owner(account.tokens, None);
    account
}

#[test]
fn workspaces_of_one_sign_in_are_one_sign_in_in_either_order() {
    let file = bound_registry();
    let (team, plus) = (find(&file, EMAIL, TEAM), find(&file, EMAIL, PLUS));
    assert!(SameSignInSwitchGuard::same_sign_in(team, plus));
    assert!(SameSignInSwitchGuard::same_sign_in(plus, team));
    assert!(!SameSignInSwitchGuard::same_sign_in(plus, plus));
}

#[test]
fn separate_sign_ins_of_one_email_may_switch() {
    // Team (login A) and Plus (login B) before Desktop moved login A.
    assert!(!SameSignInSwitchGuard::same_sign_in(
        &team_account(),
        &plus_account()
    ));
    let file = registry(vec![team_account(), plus_account()], TEAM);
    assert_eq!(
        SameSignInSwitchGuard::refusal(
            &file,
            Some(id_of(EMAIL, TEAM).as_str()),
            Some(id_of(EMAIL, PLUS).as_str())
        ),
        None
    );
}

#[test]
fn without_login_owners_a_shared_refresh_or_id_token_decides() {
    let team = without_owner(team_account());
    let mut plus = without_owner(plus_account());
    assert!(!SameSignInSwitchGuard::same_sign_in(&team, &plus));

    plus.tokens.refresh_token = team.tokens.refresh_token.clone();
    assert!(SameSignInSwitchGuard::same_sign_in(&team, &plus));
    // One side carries an owner, the other none: the shared token decides.
    assert!(SameSignInSwitchGuard::same_sign_in(&team_account(), &plus));

    let mut by_id = without_owner(plus_account());
    by_id.tokens.id_token = team.tokens.id_token.clone();
    assert!(SameSignInSwitchGuard::same_sign_in(&team, &by_id));
}

#[test]
fn different_login_owners_are_never_one_sign_in_even_sharing_a_token() {
    let mut plus = plus_account();
    plus.tokens.refresh_token = team_account().tokens.refresh_token;
    assert!(!SameSignInSwitchGuard::same_sign_in(&team_account(), &plus));
}

#[test]
fn other_emails_are_never_one_sign_in() {
    let mut colleague = colleague_account();
    colleague.tokens = with_login_owner(colleague.tokens, Some(LOGIN_A));
    colleague.tokens.refresh_token = team_account().tokens.refresh_token;
    assert!(!SameSignInSwitchGuard::same_sign_in(
        &team_account(),
        &colleague
    ));
}

fn plan(
    current_cli: String,
    target_cli: String,
    current_app: String,
    target_app: String,
) -> DistributionPlan {
    DistributionPlan {
        current_app_id: Some(current_app),
        current_cli_id: Some(current_cli),
        target_app_id: Some(target_app),
        target_cli_id: Some(target_cli),
        app_switch_needed: true,
        cli_switch_needed: true,
        restart_required: false,
        decision_reason: "test".into(),
        evaluated_candidates: Vec::new(),
    }
}

#[test]
fn a_plan_is_refused_when_either_move_stays_inside_one_sign_in() {
    let file = bound_registry();
    let (team, plus, colleague) = (
        id_of(EMAIL, TEAM),
        id_of(EMAIL, PLUS),
        colleague_account().id,
    );

    let app_only = plan(
        colleague.clone(),
        colleague.clone(),
        plus.clone(),
        team.clone(),
    );
    let refusal = SameSignInSwitchGuard::plan_refusal(&file, &app_only).unwrap();
    assert!(refusal.contains("another workspace of the active ChatGPT sign-in"));
    let cli_only = plan(
        plus.clone(),
        team.clone(),
        colleague.clone(),
        colleague.clone(),
    );
    assert!(SameSignInSwitchGuard::plan_refusal(&file, &cli_only).is_some());
    let leaving = plan(plus.clone(), colleague.clone(), plus, colleague);
    assert_eq!(SameSignInSwitchGuard::plan_refusal(&file, &leaving), None);
}
