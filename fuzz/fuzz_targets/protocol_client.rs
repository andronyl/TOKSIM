//! What a server reads from an untrusted station: frames, messages, proofs.
#![no_main]
use libfuzzer_sys::fuzz_target;
use toksim_app::net::proto;

fuzz_target!(|data: &[u8]| {
    let mut r = data;
    while let Ok((kind, payload)) = proto::read_frame(&mut r, proto::client_limit) {
        if kind == proto::kind::JSON
            && let Ok(proto::ClientMsg::Hello { name, proof, protocol_min, protocol_max, .. }) = proto::decode_client(&payload)
        {
            let _ = proto::negotiate(protocol_min, protocol_max);
            let _ = proto::verify("pw", "nonce", &name, &proof);
        }
    }
});
