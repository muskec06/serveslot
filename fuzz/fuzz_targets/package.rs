//! Fuzz target: serveslot_core::fuzz::package (see that module).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| serveslot_core::fuzz::package(data));
