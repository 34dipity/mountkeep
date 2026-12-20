#![cfg(target_os = "macos")]
#![cfg(test)]

use std::process::{Command, Output};

fn mountkeep(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mountkeep"))
        .args(arguments)
        .output()
        .expect("the program runs")
}

#[test]
fn the_program_prints_its_version() {
    let output = mountkeep(&["--version"]);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!("mountkeep ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert!(output.status.success());
}

#[test]
fn a_missing_share_is_reported_on_standard_error() {
    let home = tempfile::tempdir().expect("a temporary directory");
    let config = home.path().join("config.toml");
    let share = "[[share]]\nname = \"absent\"\nurl = \"smb://127.0.0.1:1/absent\"\n";
    std::fs::write(&config, share).expect("a configuration");
    let config = config.to_str().expect("a text path");
    let output = mountkeep(&["status", "--config", config]);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "absent: 127.0.0.1:1 is unreachable\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn the_agent_status_is_printed_on_standard_output() {
    let output = mountkeep(&["agent", "status"]);
    let line = String::from_utf8_lossy(&output.stdout);
    assert!(line == "not loaded\n" || line.starts_with("loaded from /"));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn a_problem_is_reported_with_its_cause() {
    let output = mountkeep(&["status", "--config", "/nonexistent/config.toml"]);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "mountkeep: can't read /nonexistent/config.toml: No such file or directory (os error 2)\n"
    );
    assert_eq!(output.status.code(), Some(1));
}
