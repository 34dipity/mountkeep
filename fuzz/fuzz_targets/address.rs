#![no_main]

#[expect(dead_code, reason = "each target runs one of the shared checks")]
#[path = "../../crates/mountkeep/tests/checks/mod.rs"]
mod checks;

libfuzzer_sys::fuzz_target!(|input: &[u8]| checks::address(input));
