use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tasker"));
    command.env_clear();
    // Keep an instrumented child in the same coverage run, without inheriting
    // DISPLAY, WAYLAND_DISPLAY or any other desktop session state.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command.args(args).output().unwrap()
}

#[test]
fn command_line_without_display() {
    for (flag, expected) in [
        ("--version", env!("CARGO_PKG_VERSION")),
        ("--help", "--snapshot"),
        ("--licenses", "Third-party components"),
        ("--snapshot", "Сокеты TCP/UDP"),
    ] {
        let out = run(&[flag]);
        assert!(out.status.success(), "unexpected failure of {flag}");
        let text = std::str::from_utf8(&out.stdout).unwrap();
        assert!(text.contains(expected));
        if flag == "--snapshot" {
            assert!(text.contains("CPU ") && text.contains("RAM ") && text.contains("Процессы "));
        }
    }
}

#[test]
fn invalid_options_and_missing_display_return_a_hint() {
    for args in [
        &[][..],
        &["--page", "other"],
        &["--interval", "0"],
        &["--interval"],
        &["--interval", "many"],
        &["--scale"],
        &["--backend"],
        &["--backend", "invalid"],
        &["--backend", "wayland"],
        &[
            "--page",
            "performance",
            "--light",
            "--portable",
            "--interval",
            "500",
            "--scale",
            "0.7",
        ],
        &["--page", "connections", "--backend", "x11"],
        &["--page", "processes", "--scale", "2.0"],
        &["--scale", "NaN"],
        &["--invalid-flag"],
    ] {
        let out = run(args);
        assert!(!out.status.success());
        let error = std::str::from_utf8(&out.stderr).unwrap();
        assert!(error.starts_with("Tasker"));
        if args.is_empty() {
            assert!(error.contains("--snapshot"));
        }
    }
}
