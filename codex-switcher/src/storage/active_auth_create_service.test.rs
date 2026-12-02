use super::ActiveAuthCreateService;
use crate::distribution::test_helper::TestEnv;
use crate::models::AuthJson;
use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;

fn auth() -> AuthJson {
    serde_json::from_value(serde_json::json!({
        "auth_mode": "chatgpt",
        "tokens": { "access_token": "synthetic-access" }
    }))
    .unwrap()
}

/// Runs `create_if_absent` with `last_probe` executed by the probe that
/// immediately precedes the hard link.
fn create_with(last_probe: impl Fn()) -> Result<(), String> {
    let probes = Cell::new(0);
    ActiveAuthCreateService::create_if_absent(&auth(), || {
        probes.set(probes.get() + 1);
        if probes.get() == 2 {
            last_probe();
        }
        Ok(false)
    })
}

/// EEXIST is the race the message has always named; keep it.
#[test]
fn a_file_created_before_the_link_is_reported_as_appeared() {
    let env = TestEnv::new("auth_create_appeared");
    let path = crate::storage::auth_json_path();
    let result = create_with(|| std::fs::write(&path, b"{}").unwrap());
    drop(env);
    assert_eq!(
        result,
        Err("Active credential file appeared before first switch commit".into())
    );
}

/// Any other link failure names its errno instead of claiming a race.
#[test]
fn another_link_failure_names_its_cause() {
    // SAFETY: geteuid has no inputs and does not access Rust-managed memory.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    struct RestoreMode(std::path::PathBuf);
    impl Drop for RestoreMode {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
        }
    }
    let env = TestEnv::new("auth_create_link_cause");
    let restore = RestoreMode(env.home().to_path_buf());
    let result = create_with(|| {
        std::fs::set_permissions(&restore.0, std::fs::Permissions::from_mode(0o500)).unwrap()
    });
    drop(restore);
    let missing = !crate::storage::auth_json_path().exists();
    drop(env);
    assert_eq!(
        result,
        Err(
            "Active credential file could not be linked before first switch commit (EACCES)".into()
        )
    );
    assert!(missing);
}
