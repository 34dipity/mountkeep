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
fn a_problem_is_reported_with_its_cause() {
    let output = mountkeep(&["status", "--config", "/nonexistent/config.toml"]);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "mountkeep: can't read /nonexistent/config.toml: No such file or directory (os error 2)\n"
    );
    assert_eq!(output.status.code(), Some(1));
}
