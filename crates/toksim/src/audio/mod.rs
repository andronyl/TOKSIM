//! Audio: plant ambience, alarm annunciation and the plant announcer.
pub mod check;
pub mod synth;
pub mod voice;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use toksim_core::Severity;
use toksim_core::control::alarms::Priority;
use toksim_core::engine::Engine;
use toksim_core::plant::cooling::PumpState;
use toksim_core::site::Site;

use synth::{Ambient, OneShot, Signal, Synth};
use voice::Voice;

/// Where the operator is "standing": the facility on display. Its sounds and
/// alarms are heard in full; the rest of the site comes through the walls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// the site control room (overview, ECC, operations): everything audible
    Site,
    Tok,
    Col,
    Smr,
    Util,
    /// the research reactor control room
    Rr,
}

pub struct Audio {
    _stream: cpal::Stream,
    synth: Arc<Mutex<Synth>>,
    voice: Voice,
    device: String,
    sr: f32,
    silenced: bool,
    known: BTreeMap<String, Priority>,
    last_play: BTreeMap<u8, Instant>,
    pa_seen: u64,
    log_seen: u64,
    pellets: u64,
    disr: u32,
    deflag: u32,
    loca: bool,
    dump: bool,
    narrator: bool,
    pending: VecDeque<(Priority, String)>,
    /// PA texts to frame with the rising/falling announcement chime
    jp_texts: std::collections::BTreeSet<String>,
    emergency_pa: Option<(String, Instant)>,
    initialised: bool,
    last_t: f64,
    col_pa: u64,
    smr_pa: u64,
    site_pa: u64,
    col_sound: u64,
    smr_sound: u64,
    smr_ann: u64,
    cont_horn: Option<Instant>,
    seismic_seen: f64,
    rr_sound: u64,
    rr_pa: u64,
    bc_serial: u64,
    bulletin_serial: u64,
    news: Voice,
    /// what is being said now (English text, until when)
    subtitle: Option<(String, Instant)>,
    news_subtitle: Option<(String, Instant)>,
}

fn build<T>(dev: &cpal::Device, cfg: &cpal::StreamConfig, synth: Arc<Mutex<Synth>>) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let ch = cfg.channels as usize;
    dev.build_output_stream::<T, _, _>(
        *cfg,
        move |data: &mut [T], _| {
            let mut s = match synth.lock() {
                Ok(s) => s,
                Err(p) => p.into_inner(),
            };
            for frame in data.chunks_mut(ch) {
                let (l, r) = s.next_sample();
                for (k, smp) in frame.iter_mut().enumerate() {
                    *smp = T::from_sample(if k % 2 == 0 { l } else { r });
                }
            }
        },
        |e| eprintln!("toksim: audio stream error: {e}"),
        None,
    )
    .map_err(|e| e.to_string())
}

impl Audio {
    pub fn start() -> Option<Audio> {
        if std::env::var("TOKSIM_AUDIO").is_ok_and(|v| v == "off") {
            return None;
        }
        let host = cpal::default_host();
        let dev = host.default_output_device()?;
        let sc = dev.default_output_config().ok()?;
        let fmt = sc.sample_format();
        let cfg: cpal::StreamConfig = sc.config();
        let sr = cfg.sample_rate as f32;
        let synth = Arc::new(Mutex::new(Synth::new(sr)));
        let stream = match fmt {
            cpal::SampleFormat::F32 => build::<f32>(&dev, &cfg, synth.clone()),
            cpal::SampleFormat::I16 => build::<i16>(&dev, &cfg, synth.clone()),
            cpal::SampleFormat::U16 => build::<u16>(&dev, &cfg, synth.clone()),
            cpal::SampleFormat::I32 => build::<i32>(&dev, &cfg, synth.clone()),
            _ => Err("unsupported sample format".into()),
        };
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                eprintln!("toksim: audio unavailable: {e}");
                return None;
            }
        };
        stream.play().ok()?;
        let device = dev.description().map_or_else(|_| "default".into(), |d| d.name().to_string());
        let voice = Voice::start(sr);
        let news = Voice::start_news(sr);
        Some(Audio {
            _stream: stream,
            synth,
            voice,
            device,
            sr,
            silenced: false,
            known: BTreeMap::new(),
            last_play: BTreeMap::new(),
            pa_seen: 0,
            log_seen: 0,
            pellets: 0,
            disr: 0,
            deflag: 0,
            loca: false,
            dump: false,
            narrator: false,
            pending: VecDeque::new(),
            jp_texts: std::collections::BTreeSet::new(),
            emergency_pa: None,
            initialised: false,
            last_t: 0.0,
            col_pa: 0,
            smr_pa: 0,
            site_pa: 0,
            col_sound: 0,
            smr_sound: 0,
            smr_ann: 0,
            cont_horn: None,
            seismic_seen: f64::NEG_INFINITY,
            rr_sound: 0,
            rr_pa: 0,
            bc_serial: 0,
            bulletin_serial: 0,
            news,
            subtitle: None,
            news_subtitle: None,
        })
    }

    /// The PA call and the bulletin being spoken now (English source texts).
    pub fn subtitles(&self) -> (Option<String>, Option<String>) {
        let now = Instant::now();
        let live = |x: &Option<(String, Instant)>| x.as_ref().filter(|(_, until)| *until > now).map(|(t, _)| t.clone());
        (live(&self.subtitle), live(&self.news_subtitle))
    }

    pub fn voice_status(&self) -> String {
        self.voice.backend.describe()
    }

    pub fn status_line(&self) -> String {
        format!(
            "audio {} {:.0} kHz | voice {}{}",
            self.device,
            self.sr / 1000.0,
            self.voice.backend.describe(),
            if self.silenced { " | HORN SILENCED" } else { "" }
        )
    }

    fn synth(&self) -> std::sync::MutexGuard<'_, Synth> {
        self.synth.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn silence(&mut self) {
        self.silenced = true;
        self.synth().stop_alarms();
    }

    pub fn set_volumes(&mut self, v: [f32; 3], mute: bool) {
        let mut s = self.synth();
        s.vol = v;
        s.mute = mute;
    }

    pub fn set_narrator(&mut self, on: bool) {
        self.narrator = on;
    }

    /// The tokamak annunciates in Japanese public-alert style: bell chimes by
    /// priority, a chime run on disruptions (and a slow wail, chimed PA calls).
    fn tok_sig(s: Signal) -> Signal {
        match s {
            Signal::High => Signal::JHigh,
            Signal::Medium => Signal::JMedium,
            Signal::Low => Signal::JLow,
            Signal::Trip => Signal::JTrip,
            Signal::Klaxon => Signal::JAlert,
            other => other,
        }
    }

    fn narrate(&self, e: &Engine, text: &str) -> String {
        if !self.narrator {
            return text.to_string();
        }
        if let Some(d) = e.alarms.defs.iter().find(|d| d.pa == Some(text)) {
            let resp = d.response.trim_end_matches('.');
            return format!("{text} {} The control room response is: {}.", d.consequence, resp.to_lowercase());
        }
        text.to_string()
    }

    /// Follow the site.  Called from the display thread.  A station hears its
    /// own facility at full level and the others through the walls.
    pub fn update(&mut self, site: &Site, place: Place) {
        let e = &site.tok;
        let near = |f: Place| -> f32 {
            if place == Place::Site {
                0.75
            } else if place == f {
                1.0
            } else {
                0.3
            }
        };
        let (w_tok, w_col, w_smr, w_util, w_rr) = (near(Place::Tok), near(Place::Col), near(Place::Smr), near(Place::Util), near(Place::Rr));
        let v = &e.v;
        if e.t + 1.0 < self.last_t {
            // plant replaced (initial condition, scenario load): drop stale annunciation
            self.initialised = false;
            self.pending.clear();
            self.emergency_pa = None;
            self.known.clear();
            let mut s = self.synth();
            s.stop_alarms();
            s.clear_voice();
        }
        self.last_t = e.t;
        if !self.initialised {
            // do not replay history from a restored plant state
            self.initialised = true;
            self.pa_seen = e.info.pa_serial;
            self.log_seen = e.log.serial;
            self.pellets = e.x.pellet_count;
            self.disr = e.x.disruption_sound;
            self.deflag = e.vessel.deflagrations;
            self.col_pa = site.col.info.pa_serial;
            self.smr_pa = site.smr.info.pa_serial;
            self.site_pa = site.comms.pa_serial;
            self.col_sound = site.col.sound_serial;
            self.smr_sound = site.smr.sound_serial;
            self.smr_ann = site.smr.ann.serial;
            self.seismic_seen = site.u.events.seismic.map_or(f64::NEG_INFINITY, |x| x.0);
            self.rr_sound = site.rr.sound_serial;
            self.rr_pa = site.rr.info.pa_serial;
            self.bc_serial = site.bc.serial;
            self.bulletin_serial = site.bc.bulletin_serial;
            for t in ["Attention. Toroidal field fast discharge.", "Plasma disruption.", "Plasma disruption. Mitigated."] {
                self.voice.prerender(t);
            }
            for d in &e.alarms.defs {
                if let Some(pa) = d.pa {
                    self.voice.prerender(pa);
                }
            }
        }
        let c4 = v.class4;
        let pumps = e.fw.pumps.iter().chain(e.divc.pumps.iter()).map(|p| p.speed as f32).sum::<f32>() / 4.0;
        let hv_inst = (e.nbi.sys.p_max + e.ecrh.sys.p_max + e.icrh.sys.p_max).max(1.0);
        let amb = Ambient {
            hum: if c4 { 0.25 + 0.55 * e.mag.tf_frac as f32 + 0.2 * (v.p_aux / hv_inst).min(1.0) as f32 } else { 0.03 },
            cryo: if c4 { 0.25 + 0.6 * (v.cryo_load / v.cryo_cap.max(1.0)).min(1.2) as f32 } else { 0.0 },
            pumps: pumps * if c4 || v.class3a || v.class3b { 1.0 } else { 0.0 },
            turbine: if v.turbine == "ONLINE" { 0.4 + 0.6 * (v.p_gross / e.cfg.blanket.p_th_design.max(1.0) * 3.0).min(1.0) as f32 } else { 0.0 },
            hv: (v.p_aux / hv_inst).min(1.0) as f32,
            gas: (v.gas / e.cfg.fuelling.gas_max.max(1.0) * 8.0).min(1.0) as f32,
            hvac: if c4 {
                0.5 + 0.4 * f32::from(u8::from(v.ds_running > 0))
            } else if v.class3a || v.class3b {
                0.35
            } else {
                0.0
            },
            ups: if v.sbo { 1.0 } else { 0.15 },
            smr: w_smr * {
                let r = &site.smr;
                let rip: f32 = r.recirc.iter().map(|p| p.speed as f32).sum::<f32>() / 2.0;
                (0.6 * rip + 0.4 * (r.p_e / 56.0).clamp(0.0, 1.0) as f32) * if r.elec.bus_n { 1.0 } else { 0.2 }
            },
            smr_steam: w_smr * {
                let r = &site.smr;
                let relief = (r.w_steam.srv / 20.0).min(1.0) as f32
                    + (r.w_steam.brk / 20.0).min(1.0) as f32
                    + (r.bp_pos as f32) * 0.3
                    + (r.cont.fcvs_flow / 10.0).min(1.0) as f32;
                relief.min(1.5)
            },
            col: w_col * if site.col.grid { 0.4 + 0.6 * f32::from(u8::from(site.col.rf_on)) } else { 0.0 },
            util: w_util * (site.u.cryo.running() as f32 / 4.0),
            towers: w_util * 0.6 * (site.u.svc.towers.iter().filter(|c| c.fans && !c.failed).count() as f32 / 4.0) * if site.u.svc.powered { 1.0 } else { 0.0 },
            rr: w_rr
                * if site.rr.powered {
                    0.5 * f32::from(u8::from(site.rr.pump))
                        + 0.3 * f32::from(u8::from(site.rr.diffuser))
                        + 0.2 * (site.rr.power_mw() / 2.0).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                },
        };
        let amb = Ambient {
            hum: amb.hum * w_tok,
            cryo: amb.cryo * (0.5 * w_tok + 0.5 * w_col),
            pumps: amb.pumps * w_tok,
            turbine: amb.turbine * w_tok,
            hv: amb.hv * w_tok,
            gas: amb.gas * w_tok,
            ..amb
        };
        let mut shots = Vec::new();
        let np = e.x.pellet_count.saturating_sub(self.pellets).min(3);
        self.pellets = e.x.pellet_count;
        for _ in 0..np {
            shots.push(OneShot::Pellet);
        }
        let mut signals = Vec::new();
        if e.x.disruption_sound > self.disr {
            self.disr = e.x.disruption_sound;
            let unm = e.x.last_disr.as_ref().is_some_and(|d| !d.mitigated);
            let vde = e.x.last_disr.as_ref().is_some_and(|d| d.vde);
            shots.push(OneShot::Thump(if vde {
                1.8
            } else if unm {
                1.3
            } else {
                0.8
            }));
            signals.push((Self::tok_sig(Signal::Klaxon), Place::Tok));
        }
        if e.vessel.deflagrations > self.deflag {
            self.deflag = e.vessel.deflagrations;
            shots.push(OneShot::Thump(2.5));
            shots.push(OneShot::Rumble(1.0));
        }
        let loca = v.loca_in || v.loca_ex;
        if loca && !self.loca {
            shots.push(OneShot::Rumble(0.6));
        }
        self.loca = loca;
        let dump = v.tf_fast_discharge;
        if dump && !self.dump {
            shots.push(OneShot::Rumble(0.9));
        }
        self.dump = dump;
        // interlock / heating trips from the event log
        for l in e.log.since(self.log_seen) {
            if l.source == "INTERLOCK" || (l.severity == Severity::Alarm && l.text.contains("TRIP:")) {
                signals.push((Self::tok_sig(Signal::Trip), Place::Tok));
            }
        }
        self.log_seen = e.log.serial;
        // alarm annunciation
        let mut unacked: BTreeMap<String, Priority> = BTreeMap::new();
        for (d, a) in e.alarms.sorted() {
            if a.active && !a.acked && !a.shelved {
                unacked.insert(d.tag.to_string(), d.priority);
            }
        }
        let new: Vec<Priority> = unacked.iter().filter(|(k, _)| !self.known.contains_key(*k)).map(|(_, p)| *p).collect();
        self.known = unacked.clone();
        if !new.is_empty() {
            self.silenced = false;
        }
        let now = Instant::now();
        let top = unacked.values().min().copied();
        let mut siren = false;
        if !self.silenced
            && let Some(top) = top
        {
            let (sig, rep) = match top {
                Priority::Emergency => {
                    siren = true;
                    (Signal::High, 5.0)
                }
                Priority::High => (Signal::High, 4.0),
                Priority::Medium => (Signal::Medium, 12.0),
                Priority::Low => (Signal::Low, f32::INFINITY),
            };
            let key = top as u8;
            let due = !new.is_empty() || self.last_play.get(&key).is_none_or(|t| now.duration_since(*t).as_secs_f32() >= rep);
            if due {
                signals.push((Self::tok_sig(sig), Place::Tok));
                self.last_play.insert(key, now);
            }
        }
        // PA calls
        for call in e.info.pa_queue.iter().filter(|c| c.id > self.pa_seen) {
            let text = self.narrate(e, &call.text);
            if call.priority == Priority::Emergency {
                self.pending.retain(|(p, _)| *p == Priority::Emergency);
                self.emergency_pa = Some((text.clone(), now));
            }
            self.jp_texts.insert(text.clone());
            self.pending.push_back((call.priority, text));
        }
        self.pa_seen = e.info.pa_serial;
        // evacuation calls repeat while the emergency is unacknowledged
        if top == Some(Priority::Emergency) {
            if let Some((t, at)) = self.emergency_pa.clone()
                && now.duration_since(at).as_secs_f32() > 45.0
            {
                self.pending.push_back((Priority::Emergency, t.clone()));
                self.emergency_pa = Some((t, now));
            }
        } else {
            self.emergency_pa = None;
        }
        // collider and SMR events
        if site.col.sound_serial > self.col_sound {
            self.col_sound = site.col.sound_serial;
            match site.col.sound_last.as_str() {
                "dump" => shots.push(OneShot::Thump(0.35 * w_col)),
                "quench" => shots.push(OneShot::Rumble(0.5 * w_col)),
                "splice" => {
                    shots.push(OneShot::Thump(1.6 * w_col));
                    shots.push(OneShot::Rumble(1.0 * w_col));
                }
                _ => {}
            }
        }
        if site.smr.sound_serial > self.smr_sound {
            self.smr_sound = site.smr.sound_serial;
            match site.smr.sound_last.as_str() {
                "trip" => {
                    shots.push(OneShot::Thump(0.4 * w_smr));
                    shots.push(OneShot::Steam(6.0));
                }
                "relief" => shots.push(OneShot::Steam(4.0)),
                "break" => {
                    shots.push(OneShot::Thump(1.2 * w_smr));
                    shots.push(OneShot::Steam(20.0));
                }
                "burn" => {
                    shots.push(OneShot::Thump(2.2 * w_smr));
                    shots.push(OneShot::Rumble(1.0 * w_smr));
                }
                "melt" | "vessel" => shots.push(OneShot::Rumble(1.2 * w_smr)),
                _ => {}
            }
        }
        // collider: its own marimba motifs and a spoken call for the serious ones
        for (d, a) in site.col.alarms.sorted() {
            let key = format!("HCR:{}", d.tag);
            if a.active && !a.acked && !a.shelved && !self.known.contains_key(&key) {
                self.known.insert(key, d.priority);
                self.silenced = false;
                let sg = match d.priority {
                    Priority::Emergency | Priority::High => Signal::CHigh,
                    Priority::Medium => Signal::CMedium,
                    Priority::Low => Signal::CLow,
                };
                signals.push((sg, Place::Col));
                if matches!(d.priority, Priority::Emergency | Priority::High) && (place == Place::Col || place == Place::Site) {
                    let text = format!("Collider alarm. {}.", d.text);
                    self.jp_texts.insert(text.clone());
                    self.pending.push_back((d.priority, text));
                }
            } else if a.acked {
                self.known.remove(&key);
            }
        }
        // research reactor: soft vibraphone bells and spoken calls
        for (d, a) in site.rr.alarms.sorted() {
            let key = format!("SRR:{}", d.tag);
            if a.active && !a.acked && !a.shelved && !self.known.contains_key(&key) {
                self.known.insert(key, d.priority);
                self.silenced = false;
                let sg = match d.priority {
                    Priority::Emergency | Priority::High => Signal::RHigh,
                    Priority::Medium => Signal::RMedium,
                    Priority::Low => Signal::RLow,
                };
                signals.push((sg, Place::Rr));
                if matches!(d.priority, Priority::Emergency | Priority::High) && (place == Place::Rr || place == Place::Site) {
                    let text = format!("Research reactor alarm. {}.", d.text);
                    self.jp_texts.insert(text.clone());
                    self.pending.push_back((d.priority, text));
                }
            } else if a.acked {
                self.known.remove(&key);
            }
        }
        if site.rr.sound_serial > self.rr_sound {
            self.rr_sound = site.rr.sound_serial;
            match site.rr.sound_last.as_str() {
                "pulse" => shots.push(OneShot::Pulse),
                "trip" => shots.push(OneShot::Thump(0.3 * w_rr)),
                _ => {}
            }
        }
        // the broadcaster: the chime when the bar comes on air, bulletins at intervals
        if site.bc.serial > self.bc_serial {
            self.bc_serial = site.bc.serial;
            signals.push((Signal::Broadcast, place));
        }
        if site.bc.bulletin_serial > self.bulletin_serial {
            self.bulletin_serial = site.bc.bulletin_serial;
            if site.bc.active && !site.bc.bulletin_en.is_empty() {
                self.news.say(&site.bc.bulletin_en);
            }
        }
        // site utility alarms
        let mut site_emerg = false;
        for (d, a) in site.u.alarms.sorted() {
            let key = format!("SITE:{}", d.tag);
            if a.active && !a.acked && !a.shelved {
                if d.priority == Priority::Emergency {
                    site_emerg = true;
                }
                if let std::collections::btree_map::Entry::Vacant(e) = self.known.entry(key) {
                    e.insert(d.priority);
                    self.silenced = false;
                    let sg = match d.priority {
                        Priority::Emergency | Priority::High => Signal::UHigh,
                        Priority::Medium => Signal::UMedium,
                        Priority::Low => Signal::ULow,
                    };
                    signals.push((sg, Place::Util));
                    if let Some(pa) = d.pa {
                        self.pending.push_back((d.priority, pa.to_string()));
                    }
                }
            } else if a.acked {
                self.known.remove(&key);
            }
        }
        // earthquake: the building shakes
        if let Some((t0, g)) = site.u.events.seismic
            && t0 > self.seismic_seen
        {
            self.seismic_seen = t0;
            shots.push(OneShot::Rumble((g as f32 * 8.0).min(2.5)));
            shots.push(OneShot::Thump((g as f32 * 6.0).min(2.0)));
        }
        // the slow wail only when the tokamak alone calls for the siren
        let siren_jp = siren && !site_emerg;
        let siren = siren || site_emerg;
        // the SMR: containment evacuation horn on high containment radiation
        if site.smr.v.cont_rad > 1.0 && !self.silenced {
            if self.cont_horn.is_none_or(|t| now.duration_since(t).as_secs_f32() > 6.0) {
                signals.push((Signal::Klaxon, Place::Smr));
                self.cont_horn = Some(now);
            }
        } else {
            self.cont_horn = None;
        }
        for (calls, seen) in [
            (&site.col.info.pa_queue, &mut self.col_pa),
            (&site.smr.info.pa_queue, &mut self.smr_pa),
            (&site.rr.info.pa_queue, &mut self.rr_pa),
            (&site.comms.pa, &mut self.site_pa),
        ] {
            let since = *seen;
            for call in calls.iter().filter(|c| c.id > since) {
                if call.priority == Priority::Emergency {
                    self.pending.retain(|(p, _)| *p == Priority::Emergency);
                    self.emergency_pa = Some((call.text.clone(), now));
                }
                self.pending.push_back((call.priority, call.text.clone()));
                *seen = call.id;
            }
        }
        while self.pending.len() > 4 {
            let drop = self.pending.iter().enumerate().max_by_key(|(_, (p, _))| *p).map_or(0, |(i, _)| i);
            self.pending.remove(drop);
        }
        // finished speech, and whether each call gets the announcement chimes
        let mut got = Vec::new();
        while let Ok((text, pcm)) = self.voice.rx.try_recv() {
            let framed = self.jp_texts.remove(&text);
            got.push((framed, pcm, text));
        }
        let mut bulletins = Vec::new();
        while let Ok((text, pcm)) = self.news.rx.try_recv() {
            bulletins.push((text, pcm));
        }
        let sr_now = self.sr;
        let synth_arc = self.synth.clone();
        let mut s = synth_arc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // the television is loud in the site control room, a murmur elsewhere
        s.news_gain = if place == Place::Site { 0.9 } else { 0.45 };
        for (text, pcm) in &bulletins {
            let until = now + std::time::Duration::from_secs_f32(s.news_backlog() + pcm.len() as f32 / sr_now);
            s.push_news(pcm);
            self.news_subtitle = Some((text.clone(), until));
        }
        s.target = amb;
        s.siren = siren && !self.silenced;
        s.siren_jp = siren_jp;
        // SMR annunciator relays drive the bell and the ringback buzzer directly
        s.bell = if site.smr.ann.bell { w_smr } else { 0.0 };
        s.buzzer = if site.smr.ann.buzzer { w_smr * 0.8 } else { 0.0 };
        for sh in shots {
            s.shot(sh);
        }
        for (sg, from) in signals {
            if place != Place::Site && place != from {
                s.signal_far(sg);
            } else {
                s.signal(sg);
            }
        }
        // one call at a time: speak when the previous call has finished
        let idle = !s.voice_active && s.voice_backlog() < 0.1;
        for (framed, pcm, text) in &got {
            let until = now + std::time::Duration::from_secs_f32(s.voice_backlog() + pcm.len() as f32 / sr_now + if *framed { 3.8 } else { 1.4 });
            self.subtitle = Some((text.clone(), until));
            if *framed {
                // rising four-note chime, the call, falling chime
                let sr = s.sr;
                s.push_voice(&synth::pa_chime(sr, true));
                s.push_voice(pcm);
                s.push_voice(&synth::pa_chime(sr, false));
            } else {
                s.shot(OneShot::Chime);
                s.push_voice(pcm);
            }
        }
        drop(s);
        if idle
            && got.is_empty()
            && let Some((_, text)) = self.pending.pop_front()
        {
            if self.voice.available() {
                self.voice.say(&text);
            } else {
                self.synth().shot(OneShot::Chime);
            }
        }
        let _ = PumpState::Running;
    }
}
