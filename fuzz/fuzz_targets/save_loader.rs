//! Loading saved plants, sites, initial conditions and settings.
#![no_main]
use libfuzzer_sys::fuzz_target;
use toksim_app::persist::format::{self, kind};

fuzz_target!(|data: &[u8]| {
    // the first byte splits the input into a plant file and a site file
    let Some((&cut, rest)) = data.split_first() else { return };
    let at = (usize::from(cut) * rest.len()) / 256;
    let (plant, site) = rest.split_at(at);
    let _ = format::decode_site(plant, site);
    let _ = format::open(kind::IC, rest);
    if let Ok((v, _)) = format::open(kind::SETTINGS, rest) {
        let _ = serde_json::from_value::<toksim_app::app::menu::Settings>(v);
    }
});
