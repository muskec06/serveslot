//! Fuzz target: serveslot_core::fuzz::manifest (see that module).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| serveslot_core::fuzz::manifest(data));
