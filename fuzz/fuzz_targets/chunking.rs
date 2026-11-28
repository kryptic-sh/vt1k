#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| vt1k_fuzz::chunking(data));
