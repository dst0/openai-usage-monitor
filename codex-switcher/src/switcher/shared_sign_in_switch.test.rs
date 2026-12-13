//! P6: a direct switch between two workspaces of one ChatGPT sign-in is
//! refused before any change; ChatGPT switches the workspace itself.

use super::{switch_to_account_with, SwitchTrigger};
use crate::distribution::test_shared_sign_in::*;
use crate::storage::test_codex_home::TestCodexHome;
use crate::storage::{auth_json_path, load_accounts, save_accounts, write_active_auth_json};

#[test]
fn a_direct_switch_between_workspaces_of_one_sign_in_is_refused() {
    let home = TestCodexHome::new("shared_sign_in_switch");
    save_accounts(&bound_registry()).unwrap();
    write_active_auth_json(&live_after_switch()).unwrap();
    let auth_before = std::fs::read(auth_json_path()).unwrap();
    let registry_before = snapshot(&load_accounts().unwrap());

    // Fake process probes: the live process table must never decide a test.
    for desktop_running in [false, true] {
        let error = switch_to_account_with(
            &id_of(EMAIL, TEAM),
            true,
            false,
            false,
            SwitchTrigger::User,
            || Ok(desktop_running),
            || Ok(desktop_running),
        )
        .unwrap_err();
        assert!(
            error.contains("another workspace of the active ChatGPT sign-in"),
            "desktop_running={desktop_running}: {error}"
        );
        assert!(error.contains("Switch the workspace in ChatGPT"), "{error}");
    }

    assert_eq!(std::fs::read(auth_json_path()).unwrap(), auth_before);
    assert_eq!(snapshot(&load_accounts().unwrap()), registry_before);
    assert!(!home.path().join("direct-switch-journal.json").exists());
}
