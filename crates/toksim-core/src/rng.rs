//! Small, serialisable, seedable PRNG (xoshiro256**), with independent streams per
//! subsystem so that adding a random draw in one subsystem never perturbs another.
use serde::{Deserialize, Serialize};

/// Random stream of the pulse sequencer.
pub const SEQUENCER: u64 = 1;
/// Random stream of the diagnostics (sensor noise).
pub const DIAGNOSTICS: u64 = 2;
/// Random stream of ion cyclotron heating arcs.
pub const ICRH: u64 = 3;
/// Random stream of the plasma model.
pub const PLASMA: u64 = 4;
/// Random stream of component failures.
pub const RELIABILITY: u64 = 5;
/// Random stream of accident progression.
pub const ACCIDENT: u64 = 6;

/// A small deterministic random number generator (xorshift), one stream per purpose.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rng {
    s: [u64; 4],
    spare: Option<f64>,
}

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    /// Create a new rng.
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut x = seed ^ stream.wrapping_mul(0xD1B5_4A32_D192_ED03);
        let s = [splitmix(&mut x), splitmix(&mut x), splitmix(&mut x), splitmix(&mut x)];
        Self { s, spare: None }
    }
    /// Next u64.
    pub fn next_u64(&mut self) -> u64 {
        let r = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        r
    }
    /// Uniform in [0, 1).
    pub fn random(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    /// Gauss.
    pub fn gauss(&mut self, mu: f64, sigma: f64) -> f64 {
        if let Some(z) = self.spare.take() {
            return mu + sigma * z;
        }
        let u1 = self.random().max(1e-300);
        let u2 = self.random();
        let r = (-2.0 * u1.ln()).sqrt();
        let th = 2.0 * std::f64::consts::PI * u2;
        self.spare = Some(r * th.sin());
        mu + sigma * r * th.cos()
    }
    /// Below.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }
    /// Event with constant rate \[1/s\] occurring within dt.
    pub fn chance(&mut self, rate: f64, dt: f64) -> bool {
        rate > 0.0 && self.random() < 1.0 - (-rate * dt).exp()
    }
}
