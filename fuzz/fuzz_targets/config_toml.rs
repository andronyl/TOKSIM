//! Parsing plant configuration files.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data)
        && let Ok(cfg) = toksim_core::config::from_toml_str(text, "fuzz")
    {
        let _ = cfg.validate();
    }
});
