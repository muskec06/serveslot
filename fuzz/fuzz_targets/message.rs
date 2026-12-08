//! Fuzz target: serveslot_core::fuzz::message (see that module).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| serveslot_core::fuzz::message(data));
