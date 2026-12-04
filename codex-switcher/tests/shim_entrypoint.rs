/// `main` decides between the `codex` shim and a `cxi` command line. The
/// decision itself is unit-tested in `src/shim_invocation.test.rs`; this pins
/// that `main` uses it, because a test cannot start the real Codex CLI.
#[test]
fn main_asks_the_shim_whether_it_was_started_as_codex() {
    let main = include_str!("../src/main.rs");
    assert!(
        main.contains("if let Some(codex_args) = shim::shim_arguments(&raw_args) {"),
        "main must take the shim's arguments from shim::shim_arguments"
    );
    assert!(main.contains("shim::run_codex_with_auto_switch(codex_args)"));
    // Regression: a bare `codex` from PATH has no slash in argv[0].
    assert!(
        !main.contains("ends_with(\"/codex\")"),
        "main must not decide by a `/codex` suffix"
    );
    assert_eq!(
        main.matches("run_codex_with_auto_switch").count(),
        1,
        "the shim has exactly one entry in main"
    );
}
