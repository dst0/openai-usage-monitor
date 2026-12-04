use super::{invoked_as_codex, shim_arguments};

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[test]
fn a_bare_codex_from_path_runs_the_shim() {
    // Regression: a shell passes the bare command word as argv[0], so the old
    // `ends_with("/codex")` check parsed `codex resume <id>` as a cxi command.
    assert!(invoked_as_codex("codex"));
    assert!(invoked_as_codex("/Users/me/.local/bin/codex"));
    assert!(invoked_as_codex("./codex"));
}

#[test]
fn other_invocations_are_cxi_commands() {
    for arg0 in [
        "cxi",
        "codex-mon",
        "/usr/local/bin/cxi",
        "/Users/me/.local/bin/codex-mon",
        "codex-cli",
        "xcodex",
        "codex/cxi",
        "",
        "/",
    ] {
        assert!(!invoked_as_codex(arg0), "{arg0}");
    }
}

#[test]
fn the_shim_receives_every_argument_after_its_own_name() {
    let resume = argv(&["codex", "resume", "019d4e9f-6555-79f1-84b6-000000000001"]);
    assert_eq!(shim_arguments(&resume), Some(&resume[1..]));
    let by_path = argv(&["/Users/me/.local/bin/codex", "--version"]);
    assert_eq!(shim_arguments(&by_path), Some(&by_path[1..]));
    // No arguments is still the shim: it starts the interactive CLI.
    assert_eq!(shim_arguments(&argv(&["codex"])), Some(&[][..]));
}

#[test]
fn a_cxi_command_line_is_not_handed_to_the_shim() {
    // `codex` as an argument, not as the program name, changes nothing.
    for words in [
        &["cxi", "resume", "codex"][..],
        &["codex-mon", "codex"][..],
        &["/usr/local/bin/cxi", "wrap", "codex"][..],
        &[][..],
    ] {
        assert_eq!(shim_arguments(&argv(words)), None, "{words:?}");
    }
}
