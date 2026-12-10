//! Benchmarks of the simulation's hot paths. CI compares them with the
//! target branch and fails on a slowdown over 10 % (tools/bench_gate.py).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use toksim_core::config::resolve;
use toksim_core::engine::{Command, Engine, Role};
use toksim_core::site::Site;

fn burning_tokamak() -> Engine {
    let mut e = Engine::new(resolve("large-sc-tokamak").unwrap(), 3, false);
    e.info.role = Role::Instructor;
    let _ = e.command(Command::TfEnergise);
    e.advance(400.0);
    let _ = e.command(Command::StartPulse);
    e.advance(120.0);
    e
}

fn benches(c: &mut Criterion) {
    let mut g = c.benchmark_group("plant");
    g.sample_size(20);
    let mut e = burning_tokamak();
    g.bench_function("tokamak_step_with_plasma", |b| b.iter(|| e.step()));
    let mut s = Site::new(Engine::new(resolve("large-sc-tokamak").unwrap(), 5, false), 5);
    s.advance(10.0);
    g.bench_function("site_step", |b| b.iter(|| s.step()));
    let mut k = toksim_core::smr::props::Kinetics::equilibrium(1.0, true);
    g.bench_function("point_kinetics_step", |b| b.iter(|| k.step(black_box(0.0001), 0.01)));
    let tr = &s.tok.trend;
    g.bench_function("historian_encode", |b| b.iter(|| black_box(tr.to_bytes(20_000))));
    g.finish();
    let mut g = c.benchmark_group("scenario");
    g.sample_size(10);
    g.bench_function("start_offsite_exercise", |b| b.iter(|| black_box(toksim_core::scenario::start("C12-SBR-OFFSITE", 7).unwrap())));
    g.finish();
}

criterion_group!(plant, benches);
criterion_main!(plant);
