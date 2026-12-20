#![cfg(test)]

mod checks;

use std::fs;
use std::path::Path;

/// Replays every committed input of one fuzz target.
fn replay(target: &str, check: fn(&[u8])) {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fuzz/corpus")
        .join(target);
    let mut replayed = 0_usize;
    for entry in fs::read_dir(&corpus).expect("a committed corpus") {
        let path = entry.expect("a corpus entry").path();
        check(&fs::read(&path).expect("a readable input"));
        replayed = replayed.saturating_add(1);
    }
    assert_ne!(replayed, 0, "{} is empty", corpus.display());
}

#[test]
fn the_address_corpus_holds() {
    replay("address", checks::address);
}

#[test]
fn the_config_corpus_holds() {
    replay("config", checks::config);
}

#[test]
fn the_table_corpus_holds() {
    replay("table", checks::table);
}
