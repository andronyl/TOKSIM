//! Benchmarks of what the server and the save path do with a whole site.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use toksim_app::persist::{SiteRestRef, format};
use toksim_core::engine::Engine;
use toksim_core::site::Site;

fn benches(c: &mut Criterion) {
    let mut s = Site::new(Engine::new(toksim_core::config::resolve("large-sc-tokamak").unwrap(), 9, false), 9);
    s.advance(60.0);
    let mut g = c.benchmark_group("io");
    g.sample_size(20);
    g.bench_function("wire_state", |b| b.iter(|| black_box(toksim_app::net::wire_state(&mut s))));
    let state = toksim_app::net::wire_state(&mut s);
    g.bench_function("decode_state", |b| b.iter(|| black_box(toksim_app::net::decode_state(&state).unwrap())));
    g.bench_function("encode_site_save", |b| b.iter(|| black_box(format::encode(format::kind::SITE, &SiteRestRef::of(&s)).unwrap())));
    g.finish();
}

criterion_group!(io, benches);
criterion_main!(io);
