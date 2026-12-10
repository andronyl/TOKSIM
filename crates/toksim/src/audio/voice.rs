//! Plant announcer text-to-speech.  Piper (offline neural TTS) is preferred;
//! espeak-ng is a fallback.  Output is processed to sound like a building PA.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use super::synth::{Biquad, Reverb};

#[derive(Clone, Debug)]
pub enum Backend {
    Piper { bin: PathBuf, model: PathBuf, rate: u32 },
    Espeak { bin: PathBuf },
    None,
}

impl Backend {
    pub fn describe(&self) -> String {
        match self {
            Backend::Piper { model, .. } => format!("piper ({})", model.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
            Backend::Espeak { .. } => "espeak-ng (install a Piper voice for a natural voice)".into(),
            Backend::None => "none (PA text only; install piper and a voice model)".into(),
        }
    }
}

/// Find an executable on PATH (adds `.exe` on Windows).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let file = if cfg!(windows) && !std::path::Path::new(name).extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&path).map(|d| d.join(&file)).find(|p| p.is_file())
}

/// The directory of the running executable (the release bundle root).
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(std::path::Path::to_path_buf)
}

/// Piper shipped with the release bundle: `<exe dir>/piper/piper[.exe]`.
fn bundled_piper() -> Option<PathBuf> {
    let p = exe_dir()?.join("piper").join(if cfg!(windows) { "piper.exe" } else { "piper" });
    p.is_file().then_some(p)
}

/// The plant PA voice (preferred model name).
pub const PA_VOICE: &str = "northern_english_male";
/// The broadcaster's newsreader (preferred model name).
pub const NEWS_VOICE: &str = "cori";

/// The `.onnx` model whose name contains `prefer`, else the first one.
fn pick_onnx(d: PathBuf, prefer: &str) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(d).ok()?.filter_map(std::result::Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "onnx")).collect();
    v.sort();
    let hit = v.iter().position(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(prefer)));
    match hit {
        Some(i) => Some(v.swap_remove(i)),
        None => v.into_iter().next(),
    }
}

fn model_rate(model: &Path) -> u32 {
    let json = PathBuf::from(format!("{}.json", model.display()));
    std::fs::read_to_string(json)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["audio"]["sample_rate"].as_u64())
        .unwrap_or(22050) as u32
}

pub fn detect() -> Backend {
    detect_voice(PA_VOICE)
}

/// Detect the speech backend, preferring the named voice model.
pub fn detect_voice(prefer: &str) -> Backend {
    let bin = std::env::var_os("TOKSIM_PIPER")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(bundled_piper)
        .or_else(|| which("piper"))
        .or_else(|| which("piper-tts"));
    let model = std::env::var_os("TOKSIM_VOICE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| exe_dir().and_then(|d| pick_onnx(d.join("voices"), prefer)))
        .or_else(|| pick_onnx(toksim_core::engine::archive::data_dir().join("voices"), prefer));
    if let (Some(bin), Some(model)) = (bin, model) {
        let rate = model_rate(&model);
        return Backend::Piper { bin, model, rate };
    }
    if let Some(bin) = which("espeak-ng") {
        return Backend::Espeak { bin };
    }
    Backend::None
}

fn synth_raw(b: &Backend, text: &str) -> Option<(Vec<f32>, u32)> {
    match b {
        Backend::Piper { bin, model, rate } => {
            let mut cmd = Command::new(bin);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            if let Some(d) = bin.parent() {
                // bundled Piper finds its espeak-ng-data next to itself
                let data = d.join("espeak-ng-data");
                if data.is_dir() {
                    cmd.arg("--espeak_data").arg(data);
                }
            }
            let mut child = cmd
                .arg("--model")
                .arg(model)
                .arg("--output_raw")
                .arg("--length_scale")
                .arg("1.08")
                .arg("--sentence_silence")
                .arg("0.35")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            child.stdin.take()?.write_all(text.as_bytes()).ok()?;
            let mut raw = Vec::new();
            child.stdout.take()?.read_to_end(&mut raw).ok()?;
            let _ = child.wait();
            let pcm: Vec<f32> = raw.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect();
            if pcm.is_empty() { None } else { Some((pcm, *rate)) }
        }
        Backend::Espeak { bin } => {
            let out = Command::new(bin).args(["-v", "en-gb", "-s", "150", "-p", "35", "--stdout"]).arg(text).stderr(Stdio::null()).output().ok()?;
            parse_wav(&out.stdout)
        }
        Backend::None => None,
    }
}

/// Synthesize one utterance with the given backend (raw, before PA processing).
pub fn synthesize(b: &Backend, text: &str) -> Result<Option<(Vec<f32>, u32)>, String> {
    match b {
        Backend::None => Ok(None),
        _ => synth_raw(b, text).map(Some).ok_or_else(|| format!("{} produced no audio", b.describe())),
    }
}

fn parse_wav(b: &[u8]) -> Option<(Vec<f32>, u32)> {
    if b.len() < 44 || &b[0..4] != b"RIFF" {
        return None;
    }
    let rate = u32::from_le_bytes(b[24..28].try_into().ok()?);
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let sz = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"data" {
            let end = (i + 8 + sz).min(b.len());
            let pcm = b[i + 8..end].chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect();
            return Some((pcm, rate));
        }
        i += 8 + sz;
    }
    None
}

/// Resample and apply the PA chain: band-limit, compress, room.
pub fn pa_process(pcm: &[f32], rate: u32, out_sr: f32) -> Vec<f32> {
    let ratio = rate as f32 / out_sr;
    let n = (pcm.len() as f32 / ratio) as usize;
    let mut hp = Biquad::highpass(out_sr, 320.0, 0.7);
    let mut lp = Biquad::lowpass(out_sr, 3400.0, 0.7);
    let mut pres = Biquad::bandpass(out_sr, 2200.0, 1.5);
    let mut room = Reverb::new(out_sr, 1.4, 0.62);
    let mut env = 0.0f32;
    // 1.4 s lead-in for the chime, 0.6 s tail
    let lead = (1.4 * out_sr) as usize;
    let mut out = vec![0.0; lead];
    out.reserve(n + (0.6 * out_sr) as usize);
    for i in 0..n + (0.6 * out_sr) as usize {
        let x = if i < n {
            let s = i as f32 * ratio;
            let j = s as usize;
            let f = s - j as f32;
            let a = pcm.get(j).copied().unwrap_or(0.0);
            let b = pcm.get(j + 1).copied().unwrap_or(0.0);
            a + (b - a) * f
        } else {
            0.0
        };
        let mut y = lp.run(hp.run(x * 1.6));
        y += 0.35 * pres.run(y);
        // compressor
        env = env.max(y.abs()) * 0.9995 + y.abs() * 0.0005;
        let g = if env > 0.25 { 0.25 / env } else { 1.0 };
        y = (y * g * 2.2).tanh() * 0.7;
        let w = room.run(y);
        out.push(y * 0.8 + w * 0.35);
    }
    out
}

/// Resample and give the voice a television loudspeaker: band-limited,
/// gently compressed, no hall.
pub fn news_process(pcm: &[f32], rate: u32, out_sr: f32) -> Vec<f32> {
    let ratio = rate as f32 / out_sr;
    let n = (pcm.len() as f32 / ratio) as usize;
    let mut hp = Biquad::highpass(out_sr, 160.0, 0.7);
    let mut lp = Biquad::lowpass(out_sr, 6500.0, 0.7);
    let mut env = 0.0f32;
    let mut out = Vec::with_capacity(n + (0.4 * out_sr) as usize);
    for i in 0..n {
        let s = i as f32 * ratio;
        let j = s as usize;
        let f = s - j as f32;
        let a = pcm.get(j).copied().unwrap_or(0.0);
        let b = pcm.get(j + 1).copied().unwrap_or(0.0);
        let mut y = lp.run(hp.run((a + (b - a) * f) * 1.3));
        env = env.max(y.abs()) * 0.9995 + y.abs() * 0.0005;
        let g = if env > 0.3 { 0.3 / env } else { 1.0 };
        y = (y * g * 1.8).tanh() * 0.55;
        out.push(y);
    }
    out.extend(std::iter::repeat_n(0.0, (0.4 * out_sr) as usize));
    out
}

pub struct Job {
    pub text: String,
    pub prerender: bool,
}

pub struct Voice {
    pub backend: Backend,
    tx: Sender<Job>,
    pub rx: Receiver<(String, Arc<Vec<f32>>)>,
}

impl Voice {
    pub fn start(out_sr: f32) -> Self {
        Self::start_with(out_sr, false)
    }

    /// The broadcaster's newsreader: its own voice model and a TV loudspeaker.
    pub fn start_news(out_sr: f32) -> Self {
        Self::start_with(out_sr, true)
    }

    fn start_with(out_sr: f32, news: bool) -> Self {
        let backend = if news { detect_voice(NEWS_VOICE) } else { detect() };
        let (tx, jrx) = channel::<Job>();
        let (dtx, rx) = channel();
        let cache: Arc<Mutex<HashMap<String, Arc<Vec<f32>>>>> = Arc::new(Mutex::new(HashMap::new()));
        let (b2, c2) = (backend.clone(), cache);
        std::thread::Builder::new()
            .name("toksim-voice".into())
            .spawn(move || {
                while let Ok(job) = jrx.recv() {
                    let cached = c2.lock().ok().and_then(|c| c.get(&job.text).cloned());
                    let pcm = if let Some(p) = cached {
                        p
                    } else {
                        let Some((raw, rate)) = synth_raw(&b2, &job.text) else { continue };
                        let p = Arc::new(if news { news_process(&raw, rate, out_sr) } else { pa_process(&raw, rate, out_sr) });
                        if let Ok(mut c) = c2.lock() {
                            c.insert(job.text.clone(), p.clone());
                        }
                        p
                    };
                    if !job.prerender && dtx.send((job.text, pcm)).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self { backend, tx, rx }
    }

    pub fn available(&self) -> bool {
        !matches!(self.backend, Backend::None)
    }

    pub fn say(&self, text: &str) {
        let _ = self.tx.send(Job { text: text.into(), prerender: false });
    }

    pub fn prerender(&self, text: &str) {
        let _ = self.tx.send(Job { text: text.into(), prerender: true });
    }
}
