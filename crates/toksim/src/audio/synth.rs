//! Real-time synthesis: plant ambience, alarm signals, one-shot events and PA
//! voice playback.  All sources are generated, not sampled.
use std::collections::VecDeque;
use std::f32::consts::TAU;

/// Parameters set from the plant state (20 Hz) and smoothed per sample.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ambient {
    pub hum: f32,
    pub cryo: f32,
    pub pumps: f32,
    pub turbine: f32,
    pub hv: f32,
    pub gas: f32,
    pub hvac: f32,
    pub ups: f32,
    /// SBR-1 heard from its control room: RCPs, turbine hall, steam lines
    pub smr: f32,
    pub smr_steam: f32,
    /// collider: klystrons and cryo compressors
    pub col: f32,
    /// central cryoplant compressor station (screw compressors)
    pub util: f32,
    /// cooling tower fans and falling water
    pub towers: f32,
    /// SRR-1 research reactor hall: primary pump, N-16 diffuser, pool water
    pub rr: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    High,
    Medium,
    Low,
    Trip,
    Klaxon,
    // Japanese public-alert style (tokamak): bell chimes instead of horns
    JHigh,
    JMedium,
    JLow,
    JTrip,
    JAlert,
    // site utilities: electronic warble
    UHigh,
    UMedium,
    ULow,
    // research reactor: soft vibraphone bells, descending
    RHigh,
    RMedium,
    RLow,
    // collider: marimba motifs
    CHigh,
    CMedium,
    CLow,
    /// the broadcaster's alert chime (original)
    Broadcast,
}

#[derive(Clone, Copy, Debug)]
pub enum OneShot {
    Thump(f32),
    Rumble(f32),
    Pellet,
    Chime,
    /// steam blowing through a relief valve or a break (seconds)
    Steam(f32),
    /// research reactor pulse: the transient rod fired by compressed air and the pool's thump
    Pulse,
}

struct Noise(u32);
impl Noise {
    fn white(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

#[derive(Default, Clone, Copy)]
struct OnePole {
    y: f32,
}
impl OnePole {
    fn lp(&mut self, x: f32, a: f32) -> f32 {
        self.y += a * (x - self.y);
        self.y
    }
}

/// RBJ biquad.
#[derive(Default, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    pub fn bandpass(sr: f32, f0: f32, q: f32) -> Self {
        let w = TAU * f0 / sr;
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self { b0: alpha / a0, b1: 0.0, b2: -alpha / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }
    pub fn lowpass(sr: f32, f0: f32, q: f32) -> Self {
        let w = TAU * f0 / sr;
        let alpha = w.sin() / (2.0 * q);
        let c = w.cos();
        let a0 = 1.0 + alpha;
        Self { b0: (1.0 - c) / 2.0 / a0, b1: (1.0 - c) / a0, b2: (1.0 - c) / 2.0 / a0, a1: -2.0 * c / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }
    pub fn highpass(sr: f32, f0: f32, q: f32) -> Self {
        let w = TAU * f0 / sr;
        let alpha = w.sin() / (2.0 * q);
        let c = w.cos();
        let a0 = 1.0 + alpha;
        Self {
            b0: f32::midpoint(1.0, c) / a0,
            b1: -(1.0 + c) / a0,
            b2: f32::midpoint(1.0, c) / a0,
            a1: -2.0 * c / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Small-room Schroeder reverb (control room / PA loudspeaker in a hall).
pub struct Reverb {
    combs: Vec<(Vec<f32>, usize, f32)>,
    aps: Vec<(Vec<f32>, usize)>,
}

impl Reverb {
    pub fn new(sr: f32, size: f32, fb: f32) -> Self {
        let ms = |m: f32| ((m * size) * sr / 1000.0) as usize + 1;
        Self {
            combs: [29.7, 37.1, 41.1, 43.7].iter().map(|&m| (vec![0.0; ms(m)], 0, fb)).collect(),
            aps: [5.0, 1.7].iter().map(|&m| (vec![0.0; ((m * sr / 1000.0) as usize).max(1)], 0)).collect(),
        }
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let mut s = 0.0;
        for (buf, i, fb) in &mut self.combs {
            let y = buf[*i];
            buf[*i] = x + y * *fb;
            *i = (*i + 1) % buf.len();
            s += y;
        }
        let mut y = s * 0.25;
        for (buf, i) in &mut self.aps {
            let b = buf[*i];
            let out = -y + b;
            buf[*i] = y + b * 0.5;
            *i = (*i + 1) % buf.len();
            y = out;
        }
        y
    }
}

/// An alarm signal pattern in progress.
struct Pattern {
    sig: Signal,
    t: f32,
    dur: f32,
    /// heard from another part of the site: quieter and muffled by the walls
    far: bool,
}

pub struct Synth {
    pub sr: f32,
    pub target: Ambient,
    cur: Ambient,
    pub vol: [f32; 3],
    pub mute: bool,
    noise: Noise,
    ph: [f32; 64],
    lp: [OnePole; 8],
    bq: [Biquad; 6],
    patterns: Vec<Pattern>,
    pub siren: bool,
    /// the siren as a slow, pure wail (Japanese civil-defence style)
    pub siren_jp: bool,
    siren_level: f32,
    siren_ph: f32,
    shots: Vec<(OneShot, f32)>,
    voice: VecDeque<f32>,
    /// broadcast bulletins (the television in the control room)
    news: VecDeque<f32>,
    /// news loudness for this place
    pub news_gain: f32,
    voice_chime: f32,
    pub voice_active: bool,
    duck: f32,
    room: Reverb,
    t: f64,
    /// SMR annunciator alarm bell (electric, clapper on a gong) and ringback buzzer
    pub bell: f32,
    pub buzzer: f32,
    bell_amp: [f32; 5],
    bell_t: f32,
    buzz_t: f32,
    steam_bq: Biquad,
}

impl Synth {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            target: Ambient::default(),
            cur: Ambient::default(),
            vol: [0.6, 0.9, 0.9],
            mute: false,
            noise: Noise(0x1234_5678),
            ph: [0.0; 64],
            lp: [OnePole::default(); 8],
            bq: [
                Biquad::bandpass(sr, 420.0, 1.2),
                Biquad::highpass(sr, 2500.0, 0.7),
                Biquad::lowpass(sr, 1100.0, 0.7),
                Biquad::bandpass(sr, 180.0, 2.0),
                Biquad::bandpass(sr, 820.0, 8.0),
                Biquad::lowpass(sr, 900.0, 0.7),
            ],
            patterns: Vec::new(),
            siren: false,
            siren_jp: false,
            siren_level: 0.0,
            siren_ph: 0.0,
            shots: Vec::new(),
            voice: VecDeque::new(),
            news: VecDeque::new(),
            news_gain: 0.8,
            voice_chime: 0.0,
            voice_active: false,
            duck: 1.0,
            room: Reverb::new(sr, 0.6, 0.55),
            t: 0.0,
            bell: 0.0,
            buzzer: 0.0,
            bell_amp: [0.0; 5],
            bell_t: 0.0,
            buzz_t: 0.0,
            steam_bq: Biquad::bandpass(sr, 3200.0, 0.6),
        }
    }

    pub fn signal(&mut self, s: Signal) {
        let dur = match s {
            Signal::High => 2.0,
            Signal::Medium => 1.6,
            Signal::Low => 0.9,
            Signal::Trip => 0.45,
            Signal::Klaxon => 2.4,
            Signal::JHigh => 2.9,
            Signal::JMedium => 1.5,
            Signal::JLow => 1.1,
            Signal::JTrip => 0.8,
            Signal::JAlert => 2.0,
            Signal::UHigh => 2.2,
            Signal::UMedium => 1.4,
            Signal::ULow => 0.7,
            Signal::RHigh => 2.6,
            Signal::RMedium => 1.6,
            Signal::RLow => 1.2,
            Signal::CHigh => 2.4,
            Signal::CMedium => 1.3,
            Signal::CLow => 0.9,
            Signal::Broadcast => 3.6,
        };
        if self.patterns.iter().any(|p| p.sig == s && p.t < 0.2) {
            return;
        }
        self.patterns.push(Pattern { sig: s, t: 0.0, dur, far: false });
    }

    /// An alarm from a facility you are not at: through the walls.
    pub fn signal_far(&mut self, s: Signal) {
        let n = self.patterns.len();
        self.signal(s);
        if self.patterns.len() > n
            && let Some(p) = self.patterns.last_mut()
        {
            p.far = true;
        }
    }

    /// A sequence of struck bell notes (start, frequency): a bright partial
    /// set with a fast attack and exponential decay. Phases come from each
    /// note's own start time, so overlapping notes never share an oscillator.
    fn chimes(notes: &[(f32, f32)], tv: f32, tau: f32) -> f32 {
        let mut v = 0.0;
        for (t0, f) in notes {
            let t = tv - t0;
            if !(0.0..tau * 6.0).contains(&t) {
                continue;
            }
            let env = (t / 0.004).min(1.0) * (-t / tau).exp();
            v += env
                * ((TAU * f * t).sin()
                    + 0.3 * (TAU * 2.0 * f * t).sin() * (-t / (tau * 0.4)).exp()
                    + 0.08 * (TAU * 5.4 * f * t).sin() * (-t / (tau * 0.15)).exp());
        }
        v
    }

    pub fn shot(&mut self, s: OneShot) {
        if self.shots.len() < 32 {
            self.shots.push((s, 0.0));
        }
    }

    pub fn stop_alarms(&mut self) {
        self.patterns.clear();
        self.siren = false;
    }

    pub fn push_voice(&mut self, pcm: &[f32]) {
        self.voice.extend(pcm.iter().copied());
    }

    pub fn clear_voice(&mut self) {
        self.voice.clear();
        self.news.clear();
    }

    /// Queue a broadcast bulletin.
    pub fn push_news(&mut self, pcm: &[f32]) {
        self.news.extend(pcm.iter().copied());
    }

    /// Seconds of bulletin still to play.
    pub fn news_backlog(&self) -> f32 {
        self.news.len() as f32 / self.sr
    }

    pub fn voice_backlog(&self) -> f32 {
        self.voice.len() as f32 / self.sr
    }

    #[inline]
    fn osc(&mut self, i: usize, f: f32) -> f32 {
        self.ph[i] = (self.ph[i] + f / self.sr).fract();
        (self.ph[i] * TAU).sin()
    }

    #[inline]
    fn square(&mut self, i: usize, f: f32) -> f32 {
        self.ph[i] = (self.ph[i] + f / self.sr).fract();
        if self.ph[i] < 0.5 { 1.0 } else { -1.0 }
    }

    #[inline]
    fn saw(&mut self, i: usize, f: f32) -> f32 {
        self.ph[i] = (self.ph[i] + f / self.sr).fract();
        2.0 * self.ph[i] - 1.0
    }

    /// One stereo frame.
    pub fn next_sample(&mut self) -> (f32, f32) {
        let dt = 1.0 / self.sr;
        self.t += f64::from(dt);
        // parameter smoothing (~50 ms; faster on loss of power)
        let k = 1.0 - (-dt / 0.08).exp();
        let c = &mut self.cur;
        let t = self.target;
        for (a, b) in [
            (&mut c.hum, t.hum),
            (&mut c.cryo, t.cryo),
            (&mut c.pumps, t.pumps),
            (&mut c.turbine, t.turbine),
            (&mut c.hv, t.hv),
            (&mut c.gas, t.gas),
            (&mut c.hvac, t.hvac),
            (&mut c.ups, t.ups),
            (&mut c.smr, t.smr),
            (&mut c.smr_steam, t.smr_steam),
            (&mut c.col, t.col),
            (&mut c.util, t.util),
            (&mut c.towers, t.towers),
            (&mut c.rr, t.rr),
        ] {
            let kk = if b < *a { k * 0.5 } else { k };
            *a += (b - *a) * kk;
        }
        let a = self.cur;
        let w = self.noise.white();
        // ---- ambience (heard through walls)
        let mains = 50.0;
        let wobble = 1.0 + 0.002 * (self.t as f32 * 0.3 * TAU).sin();
        let hum =
            a.hum * (0.5 * self.osc(0, mains * wobble) + 0.3 * self.osc(1, 2.0 * mains) + 0.18 * self.osc(2, 3.0 * mains) + 0.08 * self.osc(3, 6.0 * mains));
        let knock = (self.t as f32 * 2.0 * TAU).sin().max(0.0).powi(8);
        let brown = self.lp[0].lp(w, 0.02);
        let cryo = a.cryo * (0.35 * self.osc(4, 24.5) + 0.25 * self.osc(5, 49.0) * (0.6 + 0.4 * knock) + 2.0 * brown);
        let pump_n = self.bq[0].run(w);
        let pumps = a.pumps * (0.25 * self.osc(6, 147.5) + 0.12 * self.osc(7, 295.0) + 0.5 * pump_n);
        let turb_n = self.bq[3].run(w);
        let turbine = a.turbine * (0.3 * self.osc(8, 50.0) + 0.2 * self.osc(9, 100.0) + 0.8 * turb_n);
        let hv = a.hv * (0.05 * self.osc(10, 2210.0) + 0.03 * self.osc(11, 4420.0) + 0.02 * self.square(12, 600.0));
        let hiss = a.gas * self.bq[1].run(w) * 0.6;
        let through_wall = self.bq[2].run(hum + cryo + pumps + turbine) + 0.5 * hv + 0.4 * hiss;
        let pink = self.lp[1].lp(w, 0.08);
        let hvac = a.hvac * 0.35 * self.bq[5].run(pink * 3.0);
        let ups = a.ups * 0.03 * self.osc(13, 3150.0);
        // SMR: two RCP motors (1485 rpm, 24.75 Hz) beating, turbine hall, steam lines
        let rcp = 0.30 * self.osc(24, 24.75) + 0.22 * self.osc(25, 49.5) + 0.10 * self.osc(26, 24.9) + 0.08 * self.osc(27, 148.5);
        let steam_n = self.steam_bq.run(self.noise.white());
        let smr = a.smr * (rcp + 0.4 * self.lp[4].lp(w, 0.03)) + a.smr_steam * 0.5 * steam_n;
        // collider: klystron modulators (300 Hz buzz) and the cryo compressors
        let col = a.col
            * (0.05 * (self.osc(28, 300.0) + 0.25 * self.osc(39, 600.0)) * (0.6 + 0.4 * self.osc(29, 0.7))
                + 0.18 * self.osc(30, 37.0)
                + 0.6 * self.lp[5].lp(w, 0.015));
        // central cryoplant: 2-pole motors (49.5 Hz) driving 6-lobe screws (297 Hz whine)
        let util = a.util * (0.22 * self.osc(40, 49.5) + 0.07 * self.osc(41, 297.0) * (0.7 + 0.3 * self.osc(42, 0.35)) + 0.9 * self.lp[5].lp(w, 0.02));
        // cooling towers: slow fan blade beat over falling water
        let towers = a.towers * (0.6 * pink * (0.8 + 0.2 * self.osc(43, 0.9)) + 0.25 * self.bq[1].run(w));
        // research reactor hall: pump motor (49.2 Hz), water rushing through the diffuser, faint pool hum
        let rr = a.rr * (0.18 * self.osc(48, 49.2) + 0.06 * self.osc(49, 98.4) + 0.5 * self.lp[7].lp(w, 0.05) + 0.03 * self.osc(50, 147.6));
        let mut amb = (through_wall + hvac + ups + self.bq[2].run(smr) * 0.8 + col * 0.7 + self.bq[2].run(util) * 0.8 + towers * 0.5 + rr * 0.8) * 0.32;
        // ---- one-shots (structure-borne)
        let mut shots_out = 0.0;
        let mut i = 0;
        while i < self.shots.len() {
            self.shots[i].1 += dt;
            let (s, tv) = self.shots[i];
            let (v, done) = match s {
                OneShot::Thump(g) => {
                    let env = (-tv / 0.9).exp();
                    let rattle = self.lp[2].lp(self.noise.white(), 0.05) * (-tv / 0.25).exp();
                    (g * (env * (TAU * 33.0 * tv).sin() * 0.9 + 3.0 * rattle), tv > 4.0)
                }
                OneShot::Rumble(g) => {
                    let env = (tv / 0.8).min(1.0) * (-(tv - 0.8).max(0.0) / 4.0).exp();
                    let r = self.lp[3].lp(self.noise.white(), 0.01) * 6.0;
                    (g * env * (r + 0.3 * (TAU * 28.0 * tv).sin()), tv > 18.0)
                }
                OneShot::Pellet => {
                    let env = (-tv / 0.02).exp();
                    (0.25 * env * self.bq[4].run(if tv < 0.002 { 1.0 } else { 0.0 }) * 8.0, tv > 0.15)
                }
                OneShot::Steam(d) => {
                    let env = (tv / 0.15).min(1.0) * if tv > d { (-(tv - d) / 0.6).exp() } else { 1.0 };
                    (0.7 * env * self.steam_bq.run(self.noise.white() * 2.0), tv > d + 3.0)
                }
                OneShot::Pulse => {
                    // a sharp pneumatic crack, then the pool's deep thud
                    let crack = (-tv / 0.03).exp() * self.noise.white();
                    let thud = (-tv / 0.5).exp() * (TAU * 41.0 * tv).sin();
                    let hiss = if tv < 0.6 { 0.3 * (-tv / 0.3).exp() * self.bq[1].run(self.noise.white()) } else { 0.0 };
                    (0.9 * crack + 1.1 * thud + hiss, tv > 3.0)
                }
                OneShot::Chime => {
                    let f = if tv < 0.55 { 659.25 } else { 523.25 };
                    let t0 = if tv < 0.55 { tv } else { tv - 0.55 };
                    let env = (t0 / 0.01).min(1.0) * (-t0 / 0.45).exp();
                    (0.25 * env * ((TAU * f * t0).sin() + 0.3 * (TAU * 2.0 * f * t0).sin()), tv > 1.4)
                }
            };
            match s {
                OneShot::Chime => {}
                _ => shots_out += v,
            }
            if let OneShot::Chime = s {
                self.voice_chime = v;
            }
            if done {
                self.shots.swap_remove(i);
            } else {
                i += 1;
            }
        }
        amb += shots_out * 0.8;
        // ---- alarm signals (harsh, in the control room)
        let mut alarm = 0.0;
        let mut far_sum = 0.0;
        let mut pi = 0;
        while pi < self.patterns.len() {
            let sig = self.patterns[pi].sig;
            let far = self.patterns[pi].far;
            self.patterns[pi].t += dt;
            let tv = self.patterns[pi].t;
            let dur = self.patterns[pi].dur;
            let v = match sig {
                Signal::High => {
                    // 5 bursts of a square-wave two-tone
                    let cyc = (tv / 0.3).floor() as i32;
                    let on = tv % 0.3 < 0.18 && cyc < 6;
                    let f = if cyc % 2 == 0 { 1046.0 } else { 880.0 };
                    if on { 0.55 * self.square(14, f) + 0.25 * self.square(15, f * 1.498) } else { 0.0 }
                }
                Signal::Medium => {
                    let on = (tv < 0.35) || (tv > 0.55 && tv < 0.9);
                    if on { 0.35 * self.square(16, 740.0) + 0.35 * self.square(17, 784.0) } else { 0.0 }
                }
                Signal::Low => {
                    let f = if tv < 0.4 { 784.0 } else { 587.0 };
                    let t0 = if tv < 0.4 { tv } else { tv - 0.4 };
                    0.5 * (-t0 / 0.3).exp() * (self.osc(18, f) + 0.25 * self.osc(23, 2.0 * f))
                }
                Signal::Trip => {
                    let f = if tv < 0.15 { 988.0 } else { 740.0 };
                    if tv % 0.15 < 0.12 { 0.4 * self.square(19, f) } else { 0.0 }
                }
                Signal::Klaxon => {
                    let f = 380.0 + 60.0 * (tv * 4.0).fract();
                    let trem = 0.6 + 0.4 * (TAU * 22.0 * tv).sin();
                    if tv % 0.8 < 0.65 { 0.6 * trem * self.saw(20, f) } else { 0.0 }
                }
                // two bright rising arpeggios, then a higher one: urgent but musical
                Signal::JHigh => {
                    const N: [(f32, f32); 11] = [
                        (0.00, 880.0),
                        (0.09, 1108.7),
                        (0.18, 1318.5),
                        (0.27, 1760.0),
                        (0.62, 880.0),
                        (0.71, 1108.7),
                        (0.80, 1318.5),
                        (0.89, 1760.0),
                        (1.30, 1108.7),
                        (1.39, 1318.5),
                        (1.48, 2217.5),
                    ];
                    0.55 * Self::chimes(&N, tv, 0.45)
                }
                // "pin-pon": the falling two-note doorbell chime
                Signal::JMedium => 0.62 * Self::chimes(&[(0.0, 1318.5), (0.42, 1046.5)], tv, 0.6),
                Signal::JLow => 0.55 * Self::chimes(&[(0.0, 784.0)], tv, 0.55),
                Signal::JTrip => 0.55 * Self::chimes(&[(0.0, 1174.7), (0.12, 1174.7), (0.24, 1174.7)], tv, 0.18),
                // fast alternating bells for a disruption
                Signal::JAlert => {
                    let mut n = [(0.0f32, 0.0f32); 10];
                    for (k, x) in n.iter_mut().enumerate() {
                        *x = (k as f32 * 0.16, if k % 2 == 0 { 1480.0 } else { 1046.5 });
                    }
                    0.5 * Self::chimes(&n, tv, 0.22)
                }
                // site utilities: a sine warble between two tones
                Signal::UHigh => {
                    let on = tv % 0.55 < 0.42;
                    let f = if (tv * 9.0) as i32 % 2 == 0 { 620.0 } else { 930.0 };
                    if on { 0.5 * (self.osc(44, f) + 0.3 * self.osc(45, 3.0 * f)) } else { 0.0 }
                }
                Signal::UMedium => {
                    let on = tv < 0.5 || (0.75..1.25).contains(&tv);
                    let f = 700.0 + 120.0 * (TAU * 5.0 * tv).sin();
                    if on { 0.4 * self.osc(46, f) } else { 0.0 }
                }
                Signal::ULow => {
                    let f = 500.0 + 500.0 * (tv / 0.25).min(1.0);
                    0.35 * (-((tv - 0.25).max(0.0)) / 0.15).exp() * self.osc(47, f)
                }
                // research reactor: slow descending vibraphone bells with tremolo
                Signal::RHigh => {
                    let trem = 0.8 + 0.2 * (TAU * 5.5 * tv).sin();
                    0.5 * trem * Self::chimes(&[(0.0, 1567.98), (0.28, 1318.51), (0.56, 1046.5), (1.1, 1567.98), (1.38, 1318.51), (1.66, 1046.5)], tv, 0.6)
                }
                Signal::RMedium => {
                    let trem = 0.8 + 0.2 * (TAU * 5.5 * tv).sin();
                    0.5 * trem * Self::chimes(&[(0.0, 1174.66), (0.35, 987.77)], tv, 0.7)
                }
                Signal::RLow => 0.45 * Self::chimes(&[(0.0, 987.77)], tv, 0.8),
                // collider: dry marimba-like motif (fast decay, wooden partials)
                Signal::CHigh => {
                    let n = [
                        (0.0, 523.25),
                        (0.11, 659.25),
                        (0.22, 783.99),
                        (0.33, 1046.5),
                        (0.44, 783.99),
                        (0.9, 523.25),
                        (1.01, 659.25),
                        (1.12, 783.99),
                        (1.23, 1046.5),
                        (1.34, 1318.51),
                    ];
                    0.6 * Self::chimes(&n, tv, 0.12)
                }
                Signal::CMedium => 0.6 * Self::chimes(&[(0.0, 783.99), (0.14, 1046.5), (0.28, 783.99)], tv, 0.14),
                Signal::CLow => 0.55 * Self::chimes(&[(0.0, 659.25), (0.14, 783.99)], tv, 0.14),
                // the broadcaster's alert chime: two rising fifths, then a held bright chord
                Signal::Broadcast => {
                    let n = [(0.0, 587.33), (0.2, 880.0), (0.55, 659.25), (0.75, 987.77), (1.2, 739.99), (1.2, 1108.73), (1.2, 1479.98)];
                    let vib = 1.0 + 0.004 * (TAU * 5.0 * tv).sin();
                    0.5 * Self::chimes(&n, tv * vib, if tv > 1.2 { 0.9 } else { 0.35 })
                }
            };
            if far {
                far_sum += v;
            } else {
                alarm += v;
            }
            if tv >= dur {
                self.patterns.swap_remove(pi);
            } else {
                pi += 1;
            }
        }
        // alarms from elsewhere on the site, through the walls
        alarm += 0.4 * self.lp[6].lp(far_sum, 0.06) * 2.5;
        // evacuation siren (rise and fall, 6 s cycle)
        let st = if self.siren { 1.0 } else { 0.0 };
        self.siren_level += (st - self.siren_level) * (dt / 0.6).min(1.0);
        if self.siren_level > 1e-4 {
            if self.siren_jp {
                // slow, nearly pure wail: 3 s up, 4 s held, 3 s down
                self.siren_ph = (self.siren_ph + dt / 10.0) % 1.0;
                let x = self.siren_ph * 10.0;
                let s = if x < 3.0 {
                    (x / 3.0 * std::f32::consts::FRAC_PI_2).sin()
                } else if x < 7.0 {
                    1.0
                } else {
                    ((10.0 - x) / 3.0 * std::f32::consts::FRAC_PI_2).sin()
                };
                let f = 420.0 + 560.0 * s;
                alarm += self.siren_level * 0.7 * (0.8 * self.osc(21, f) + 0.2 * self.osc(22, 2.0 * f));
            } else {
                self.siren_ph += dt / 6.0;
                let s = (self.siren_ph * TAU).sin() * 0.5 + 0.5;
                let f = 450.0 + 750.0 * s;
                alarm += self.siren_level * 0.75 * (0.7 * self.saw(21, f) + 0.3 * self.square(22, f * 1.005));
            }
        }
        // SMR annunciator bell: a clapper striking a gong about 18 times a second
        if self.bell > 0.01 {
            self.bell_t += dt;
            if self.bell_t > 1.0 / 18.0 {
                self.bell_t = 0.0;
                for a in &mut self.bell_amp {
                    *a = (*a + 0.55).min(1.0);
                }
            }
        }
        const BELL_F: [f32; 5] = [1020.0, 1622.0, 2183.0, 2346.0, 3195.0];
        const BELL_TAU: [f32; 5] = [0.45, 0.30, 0.20, 0.18, 0.10];
        let mut bell = 0.0;
        for k in 0..5 {
            self.bell_amp[k] *= (-dt / BELL_TAU[k]).exp();
            bell += self.bell_amp[k] * self.osc(31 + k, BELL_F[k]) * [0.5, 0.3, 0.25, 0.2, 0.12][k];
        }
        alarm += bell * self.bell.min(1.0) * 0.9;
        // ringback buzzer: harsh 120 Hz rasp, half a second on, one off
        if self.buzzer > 0.01 {
            self.buzz_t = (self.buzz_t + dt) % 1.5;
            if self.buzz_t < 0.5 {
                let b = self.square(36, 120.0) * 0.6 + self.square(37, 240.3) * 0.25 + self.saw(38, 360.0) * 0.15;
                alarm += self.buzzer.min(1.0) * 0.35 * b;
            }
        }
        // ---- PA voice (already filtered when queued)
        let vs = self.voice.pop_front().unwrap_or(0.0) + self.voice_chime;
        // the bulletin waits while the PA speaks
        let ns = if self.voice.is_empty() { self.news.pop_front().unwrap_or(0.0) } else { 0.0 };
        self.voice_chime = 0.0;
        self.voice_active = !self.voice.is_empty();
        let speaking = self.voice_active || alarm.abs() > 0.01 || !self.news.is_empty();
        let dk = if speaking { 0.35 } else { 1.0 };
        self.duck += (dk - self.duck) * (dt / 0.2).min(1.0);
        let wet = self.room.run(alarm * 0.3 + vs * 0.4);
        let (gv_amb, gv_al, gv_v) = if self.mute { (0.0, 0.0, 0.0) } else { (self.vol[0], self.vol[1], self.vol[2]) };
        let mix = amb * gv_amb * self.duck + (alarm + 0.25 * wet) * gv_al * 0.8 + (vs + 0.3 * wet) * gv_v + ns * gv_v * self.news_gain;
        let out = (mix * 1.2).tanh() * 0.9;
        let out = if out.is_finite() { out } else { 0.0 };
        (out, out)
    }
}

/// The four-note announcement chime used before (rising) and after (falling)
/// a PA call in the Japanese public-address style, as PCM at `sr`.
pub fn pa_chime(sr: f32, rising: bool) -> Vec<f32> {
    let mut notes = [698.5f32, 880.0, 1046.5, 1396.9];
    if !rising {
        notes.reverse();
    }
    let n = (sr * 1.9) as usize;
    let mut out = vec![0.0f32; n];
    for (k, f) in notes.iter().enumerate() {
        let t0 = k as f32 * 0.32;
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 / sr - t0;
            if t < 0.0 {
                continue;
            }
            let env = (t / 0.004).min(1.0) * (-t / 0.7).exp();
            *o += 0.3 * env * ((TAU * f * t).sin() + 0.25 * (TAU * 2.0 * f * t).sin() * (-t / 0.25).exp());
        }
    }
    out
}
