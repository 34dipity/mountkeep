//! Several files name the version of one tool, and they have to agree.
#![cfg(test)]

use std::fs;
use std::path::Path;

const IMAGE: &str = "verification/tools/Dockerfile";

/// The version that follows `marker` in a file of the project.
fn version(file: &str, marker: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    let text = fs::read_to_string(path).expect("a project file");
    let (_, rest) = text.split_once(marker).expect("a marked version");
    rest.chars()
        .take_while(|character| character.is_ascii_digit() || ".-".contains(*character))
        .collect::<String>()
        .trim_end_matches('-')
        .to_owned()
}

#[test]
fn the_tool_image_uses_the_toolchain_of_the_project() {
    let channel = version("rust-toolchain.toml", "channel = \"");
    assert_eq!(version("mise.toml", "rust = { version = \""), channel);
    assert_eq!(version(IMAGE, "FROM rust:"), channel);
    assert_eq!(version(IMAGE, "RUSTUP_TOOLCHAIN="), channel);
}

#[test]
fn renovate_looks_up_samba_in_the_alpine_release_of_the_server_image() {
    let release = version("verification/samba/Dockerfile", "FROM alpine:");
    let branch = version(".github/renovate.json", "alpine?branch=v");
    assert_eq!(release, branch);
}

#[test]
fn the_fuzz_task_uses_the_nightly_of_the_tool_image() {
    let nightly = version(IMAGE, "toolchain install nightly-");
    assert_eq!(version("mise.toml", "cargo +nightly-"), nightly);
}
