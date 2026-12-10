//! What a station reads from an untrusted host: frames, messages, site state.
#![no_main]
use libfuzzer_sys::fuzz_target;
use toksim_app::net::{decode_state, proto};

fuzz_target!(|data: &[u8]| {
    let mut r = data;
    while let Ok((kind, payload)) = proto::read_frame(&mut r, proto::server_limit) {
        match kind {
            proto::kind::JSON => {
                let _ = proto::decode_server(&payload);
            }
            proto::kind::STATE => {
                let _ = decode_state(&payload);
            }
            _ => {
                if let Some((&f, rest)) = payload.split_first() {
                    let _ = toksim_core::engine::Trend::from_bytes(rest, usize::from(f % 80));
                }
            }
        }
    }
});
