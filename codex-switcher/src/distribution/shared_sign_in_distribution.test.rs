//! P6: distribution refuses to move between two workspaces of one ChatGPT
//! sign-in before any change, and still moves to another sign-in.

use super::distribution_coordinator::DistributionCoordinator;
use super::distribution_outcome::DistributionStatus;
use super::distribution_request::DistributionRequest;
use super::mock_app_lifecycle::MockAppLifecycle;
use super::test_helper::TestEnv;
use super::test_shared_sign_in::*;
use crate::storage::{
    auth_json_path, load_accounts, read_active_auth_json, save_accounts, write_active_auth_json,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn seed(env: &TestEnv) {
    save_accounts(&bound_registry()).unwrap();
    write_active_auth_json(&live_after_switch()).unwrap();
    assert!(!env.home().join("distribution-journal.json").exists());
}

fn request_cli(target: String) -> DistributionRequest {
    DistributionRequest::user("switch cli")
        .with_preferred_cli(Some(target))
        .with_allow_restart(false)
}

#[test]
fn distribution_between_workspaces_of_one_sign_in_is_refused_before_any_change() {
    let env = TestEnv::new("shared_sign_in_distribution_refused");
    seed(&env);
    let auth_before = std::fs::read(auth_json_path()).unwrap();
    let registry_before = snapshot(&load_accounts().unwrap());
    let mock = Arc::new(MockAppLifecycle::new(false));

    let error = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request_cli(id_of(EMAIL, TEAM)))
        .unwrap_err();

    assert!(
        error.contains("another workspace of the active ChatGPT sign-in"),
        "{error}"
    );
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read(auth_json_path()).unwrap(), auth_before);
    assert_eq!(snapshot(&load_accounts().unwrap()), registry_before);
    assert!(!env.home().join("distribution-journal.json").exists());
}

#[test]
fn distribution_from_a_shared_sign_in_to_another_account_still_works() {
    let env = TestEnv::new("shared_sign_in_distribution_other");
    seed(&env);
    let colleague = colleague_account();
    let mock = Arc::new(MockAppLifecycle::new(false));

    let outcome = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request_cli(colleague.id.clone()))
        .unwrap();

    assert_eq!(outcome.status, DistributionStatus::Success);
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(read_active_auth_json().unwrap().tokens, Some(colleague.tokens));
    let saved = load_accounts().unwrap();
    assert_eq!(saved.active_account_id, Some(colleague.id));
    assert_eq!(saved.accounts.len(), 3);
    // The sign-in that left auth.json stays saved for both of its workspaces.
    let live_tokens = live_after_switch().tokens.unwrap();
    assert_eq!(find(&saved, EMAIL, PLUS).tokens, live_tokens);
    assert_eq!(
        find(&saved, EMAIL, TEAM).tokens.refresh_token,
        live_tokens.refresh_token
    );
}
