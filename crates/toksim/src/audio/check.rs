//! Offline audio system check: renders the annunciator signal set, the plant
//! ambience and (if a voice backend is installed) a PA announcement to a WAV
//! file, and reports levels per segment.  Used for commissioning a workstation
//! without a sound card and by the test suite.
use super::synth::{Ambient, OneShot, Signal, Synth, pa_chime};
use super::voice;

pub struct Segment {
    pub name: &'static str,
    pub secs: f32,
    pub peak: f32,
    pub rms: f32,
    pub bad: usize,
}

pub struct Rendered {
    pub sr: u32,
    pub frames: Vec<(f32, f32)>,
    pub segments: Vec<Segment>,
}

fn full_plant() -> Ambient {
    Ambient {
        hum: 1.0,
        cryo: 0.85,
        pumps: 1.0,
        turbine: 0.0,
        hv: 0.8,
        gas: 0.3,
        hvac: 0.9,
        ups: 0.15,
        smr: 0.3,
        smr_steam: 0.0,
        col: 0.3,
        util: 0.3,
        towers: 0.2,
        rr: 0.3,
    }
}

/// Render the check sequence.  `pa` is pre-processed PA audio at `sr`.
pub fn render(sr: u32, pa: Option<Vec<f32>>) -> Rendered {
    let mut s = Synth::new(sr as f32);
    let mut frames = Vec::new();
    let mut segments = Vec::new();
    let mut seg = |s: &mut Synth, name: &'static str, secs: f32, setup: &dyn Fn(&mut Synth)| {
        setup(s);
        let n = (secs * sr as f32) as usize;
        let (mut peak, mut sq, mut bad) = (0f32, 0f64, 0usize);
        for _ in 0..n {
            let (l, r) = s.next_sample();
            if !l.is_finite() || !r.is_finite() {
                bad += 1;
            }
            let (l, r) = (if l.is_finite() { l } else { 0.0 }, if r.is_finite() { r } else { 0.0 });
            peak = peak.max(l.abs()).max(r.abs());
            sq += f64::midpoint(f64::from(l) * f64::from(l), f64::from(r) * f64::from(r));
            frames.push((l, r));
        }
        segments.push(Segment { name, secs, peak, rms: (sq / n.max(1) as f64).sqrt() as f32, bad });
    };
    seg(&mut s, "plant ambience (cold, magnets off)", 2.0, &|s| {
        s.target = Ambient { hum: 0.25, cryo: 0.25, pumps: 1.0, hvac: 0.5, ups: 0.15, ..Default::default() }
    });
    seg(&mut s, "plant ambience (flat-top)", 3.0, &|s| s.target = full_plant());
    seg(&mut s, "pellet injection", 1.0, &|s| {
        for _ in 0..3 {
            s.shot(OneShot::Pellet);
        }
    });
    seg(&mut s, "alarm: LOW priority", 1.5, &|s| s.signal(Signal::Low));
    seg(&mut s, "alarm: MEDIUM priority", 2.0, &|s| s.signal(Signal::Medium));
    seg(&mut s, "alarm: HIGH priority", 2.5, &|s| s.signal(Signal::High));
    seg(&mut s, "interlock trip", 1.0, &|s| s.signal(Signal::Trip));
    seg(&mut s, "tokamak JP: low (single chime)", 1.4, &|s| s.signal(Signal::JLow));
    seg(&mut s, "tokamak JP: medium (pin-pon)", 1.8, &|s| s.signal(Signal::JMedium));
    seg(&mut s, "tokamak JP: high (rising arpeggios)", 3.2, &|s| s.signal(Signal::JHigh));
    seg(&mut s, "tokamak JP: trip", 1.0, &|s| s.signal(Signal::JTrip));
    seg(&mut s, "tokamak JP: disruption alert", 2.3, &|s| s.signal(Signal::JAlert));
    seg(&mut s, "tokamak JP: high, heard from another plant", 3.2, &|s| s.signal_far(Signal::JHigh));
    seg(&mut s, "PA chime (rising, before a call)", 1.8, &|s| s.push_voice(&pa_chime(sr as f32, true)));
    seg(&mut s, "site utilities: low", 1.0, &|s| s.signal(Signal::ULow));
    seg(&mut s, "site utilities: medium", 1.7, &|s| s.signal(Signal::UMedium));
    seg(&mut s, "site utilities: high", 2.5, &|s| s.signal(Signal::UHigh));
    seg(&mut s, "disruption", 3.0, &|s| {
        s.shot(OneShot::Thump(1.3));
        s.signal(Signal::Klaxon);
    });
    seg(&mut s, "deflagration", 3.0, &|s| {
        s.stop_alarms();
        s.shot(OneShot::Thump(2.5));
        s.shot(OneShot::Rumble(1.0));
    });
    seg(&mut s, "evacuation siren", 4.0, &|s| s.siren = true);
    seg(&mut s, "tokamak JP: slow wail siren", 5.0, &|s| s.siren_jp = true);
    seg(&mut s, "SMR control room (RCPs, turbine hall)", 2.0, &|s| {
        s.siren = false;
        s.siren_jp = false;
        s.target = Ambient { smr: 1.0, hvac: 0.5, ..Default::default() };
    });
    seg(&mut s, "SMR annunciator bell", 2.5, &|s| s.bell = 1.0);
    seg(&mut s, "SMR ringback buzzer", 2.0, &|s| {
        s.bell = 0.0;
        s.buzzer = 1.0;
    });
    seg(&mut s, "SMR relief valve lift", 3.0, &|s| {
        s.buzzer = 0.0;
        s.shot(OneShot::Steam(2.0));
    });
    seg(&mut s, "collider (klystrons, cryo)", 2.0, &|s| s.target = Ambient { col: 1.0, hvac: 0.5, ..Default::default() });
    seg(&mut s, "cryoplant and cooling towers", 2.0, &|s| s.target = Ambient { util: 1.0, towers: 1.0, hvac: 0.5, ..Default::default() });
    seg(&mut s, "station blackout (loss of class IV)", 3.0, &|s| {
        s.stop_alarms();
        s.target = Ambient { hum: 0.03, ups: 1.0, ..Default::default() };
        s.bell = 0.0;
    });
    if let Some(pcm) = pa {
        let secs = pcm.len() as f32 / sr as f32 + 2.5;
        s.target = full_plant();
        s.push_voice(&pcm);
        seg(&mut s, "PA announcement", secs, &|_| {});
    }
    Rendered { sr, frames, segments }
}

pub fn write_wav(path: &std::path::Path, r: &Rendered) -> std::io::Result<()> {
    use std::io::Write;
    let n = r.frames.len() as u32;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data = n * 4;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?; // PCM
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&r.sr.to_le_bytes())?;
    w.write_all(&(r.sr * 4).to_le_bytes())?;
    w.write_all(&4u16.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())?;
    for &(l, rr) in &r.frames {
        for x in [l, rr] {
            w.write_all(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
        }
    }
    w.flush()
}

/// `toksim audio-check`: render, report, optionally write the WAV.
pub fn run(out: Option<String>, text: &str) -> i32 {
    let sr = 48_000u32;
    let backend = voice::detect();
    println!("voice backend: {}", backend.describe());
    let pa = match voice::synthesize(&backend, text) {
        Ok(Some((pcm, rate))) => Some(voice::pa_process(&pcm, rate, sr as f32)),
        Ok(None) => None,
        Err(e) => {
            println!("voice synthesis failed: {e}");
            None
        }
    };
    let r = render(sr, pa);
    println!("{:<38} {:>6} {:>8} {:>8} {:>6}", "segment", "s", "peak", "rms dB", "bad");
    let mut fail = false;
    for s in &r.segments {
        let db = 20.0 * s.rms.max(1e-9).log10();
        let flag = if s.bad > 0 || s.peak >= 1.0 { "  <-- FAULT" } else { "" };
        fail |= !flag.is_empty();
        println!("{:<38} {:>6.1} {:>8.3} {:>8.1} {:>6}{flag}", s.name, s.secs, s.peak, db, s.bad);
    }
    if let Some(p) = out {
        match write_wav(std::path::Path::new(&p), &r) {
            Ok(()) => println!("written {p} ({:.1} s, {} Hz stereo)", r.frames.len() as f32 / sr as f32, sr),
            Err(e) => {
                eprintln!("toksim: {p}: {e}");
                return 1;
            }
        }
    }
    i32::from(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_set_is_finite_and_unclipped() {
        let r = render(16_000, None);
        for s in &r.segments {
            assert_eq!(s.bad, 0, "{}: non-finite samples", s.name);
            assert!(s.peak < 1.0, "{}: clipped (peak {})", s.name, s.peak);
            assert!(s.rms > 1e-4, "{}: silent", s.name);
        }
        let get = |n: &str| r.segments.iter().find(|s| s.name.contains(n)).unwrap().rms;
        // annunciator signals must stand out above the flat-top ambience
        assert!(get("HIGH") > 1.5 * get("flat-top"));
        assert!(get("siren") > get("flat-top"));
        assert!(get("slow wail") > get("flat-top"));
        assert!(get("JP: high (") > 1.5 * get("flat-top"));
        assert!(get("utilities: high") > 1.5 * get("flat-top"));
        // an alarm from another plant comes through the walls: quieter
        assert!(get("another plant") < 0.7 * get("JP: high ("));
        // loss of class IV must be audibly quieter than normal operation
        assert!(get("blackout") < get("flat-top"));
        // the SMR bell is a loud alarm, well above the control room ambience
        assert!(get("bell") > 1.5 * get("SMR control room"));
    }
}
