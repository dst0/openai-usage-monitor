//! P6: the duplicate auto-heal keeps apart two workspaces of one ChatGPT
//! sign-in, which share its refresh and ID tokens.

use super::deduplicate_accounts;
use crate::distribution::test_shared_sign_in::*;

#[test]
fn workspaces_sharing_one_sign_in_are_never_merged() {
    let mut plus = plus_account();
    plus.tokens = live_after_switch().tokens.unwrap();
    for mut accounts in [
        vec![team_account(), plus.clone()],
        vec![plus.clone(), team_account()],
    ] {
        let merged = deduplicate_accounts(&mut accounts);
        // No account was merged or renamed.
        assert!(merged.is_empty());
        assert_eq!(accounts.len(), 2);
        let mut workspaces: Vec<&str> = accounts.iter().map(|a| a.account_id.as_str()).collect();
        workspaces.sort_unstable();
        assert_eq!(workspaces, [PLUS, TEAM]);
    }
}

#[test]
fn a_duplicate_of_one_workspace_still_merges_past_a_sibling_workspace() {
    let mut plus = plus_account();
    plus.tokens = live_after_switch().tokens.unwrap();
    // A legacy entry of the Plus workspace without a canonical ID or a
    // workspace of its own, holding the same sign-in.
    let mut legacy = plus.clone();
    legacy.id = "main".into();
    legacy.account_id = "default".into();
    let mut accounts = vec![team_account(), plus.clone(), legacy];

    let merged = deduplicate_accounts(&mut accounts);

    assert_eq!(accounts.len(), 2);
    assert!(merged
        .values()
        .any(|survivor| *survivor == id_of(EMAIL, PLUS)));
    assert_eq!(accounts[0].tokens, team_account().tokens);
    assert_eq!(accounts[1].id, id_of(EMAIL, PLUS));
    assert_eq!(accounts[1].tokens, plus.tokens);
}

#[test]
fn an_entry_without_a_workspace_is_not_merged_into_one_of_several_holders() {
    let mut plus = plus_account();
    plus.tokens = live_after_switch().tokens.unwrap();
    // A legacy entry that names no workspace at all, holding the refresh
    // token both workspaces of the sign-in share: it cannot tell which one
    // it duplicates.
    let mut legacy = team_account();
    legacy.id = "main".into();
    legacy.account_id = "default".into();
    legacy.tokens.account_id = None;
    legacy.tokens.access_token = "legacy-access".into();
    let mut accounts = vec![team_account(), plus.clone(), legacy];

    deduplicate_accounts(&mut accounts);

    assert_eq!(accounts.len(), 3);
    assert_eq!(accounts[0].tokens, team_account().tokens);
    assert_eq!(accounts[1].tokens, plus.tokens);
}
