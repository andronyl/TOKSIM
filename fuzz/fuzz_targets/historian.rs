//! Decoding historian records from disk or the network.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for nch in [toksim_core::engine::snapshot::NCH, 3, 0] {
        let _ = toksim_core::engine::Trend::from_bytes(data, nch);
    }
});
