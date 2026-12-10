//! Historian trend store: fixed capacity, halves its resolution when full so a
//! multi-hour session never loses the start of the record.  Envelope queries
//! return per-bucket (min, max) for fast chart drawing.  The channel count is a
//! property of the store, so every facility on the site uses the same historian.
use super::snapshot::{CHANNELS, NCH, Snapshot};

/// The historian: a time series of every channel, decimated as it grows.
#[derive(Clone, Debug)]
pub struct Trend {
    /// Cap.
    pub cap: usize,
    /// Decimation stride.
    pub stride: usize,
    skip: usize,
    /// Nch.
    pub nch: usize,
    /// Time \[s\].
    pub t: Vec<f64>,
    /// row-major samples, `nch` per row
    pub y: Vec<f32>,
}

impl Default for Trend {
    /// The tokamak historian.
    fn default() -> Self {
        Self::with_channels(48_000, NCH)
    }
}

impl Trend {
    /// A tokamak historian of the given capacity.
    pub fn new(cap: usize) -> Self {
        Self::with_channels(cap, NCH)
    }

    /// With channels.
    pub fn with_channels(cap: usize, nch: usize) -> Self {
        Self { cap, stride: 1, skip: 0, nch, t: Vec::with_capacity(cap.min(4096)), y: Vec::with_capacity(cap.min(4096) * nch) }
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.t.len()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    /// Clear the state.
    pub fn clear(&mut self) {
        self.t.clear();
        self.y.clear();
        self.stride = 1;
        self.skip = 0;
    }

    /// One row of channel values (one per channel).
    pub fn row(&self, i: usize) -> &[f32] {
        &self.y[i * self.nch..(i + 1) * self.nch]
    }

    #[inline]
    fn v(&self, i: usize, ch: usize) -> f32 {
        self.y[i * self.nch + ch]
    }

    /// Append a tokamak snapshot.
    pub fn append(&mut self, t: f64, s: &Snapshot) {
        let mut row = [0f64; NCH];
        for (j, c) in CHANNELS.iter().enumerate() {
            row[j] = (c.2)(s);
        }
        self.append_row(t, &row);
    }

    /// Append one row of values (non-finite values are stored as 0).
    pub fn append_row(&mut self, t: f64, vals: &[f64]) {
        debug_assert_eq!(vals.len(), self.nch);
        self.skip += 1;
        if self.skip < self.stride {
            return;
        }
        self.skip = 0;
        if self.t.len() >= self.cap {
            let n = self.t.len();
            let nch = self.nch;
            let (mut k, mut i) = (0, 0);
            while i < n {
                self.t[k] = self.t[i];
                self.y.copy_within(i * nch..(i + 1) * nch, k * nch);
                k += 1;
                i += 2;
            }
            self.t.truncate(k);
            self.y.truncate(k * nch);
            self.stride *= 2;
        }
        self.t.push(t);
        for j in 0..self.nch {
            let v = vals.get(j).copied().unwrap_or(0.0);
            self.y.push(if v.is_finite() { v as f32 } else { 0.0 });
        }
    }

    fn lower(&self, t: f64) -> usize {
        self.t.partition_point(|&x| x < t)
    }

    /// Raw samples of one channel for t >= t_from.
    pub fn get(&self, ch: usize, t_from: Option<f64>) -> (Vec<f64>, Vec<f64>) {
        let i0 = t_from.map_or(0, |t| self.lower(t));
        (self.t[i0..].to_vec(), (i0..self.t.len()).map(|i| f64::from(self.v(i, ch))).collect())
    }

    /// Per-bucket envelope over \[t0, t1\]: (t, min, max) for non-empty buckets.
    pub fn envelope(&self, ch: usize, t0: f64, t1: f64, buckets: usize) -> Vec<(f64, f32, f32)> {
        let mut out = Vec::with_capacity(buckets * 2);
        if self.t.is_empty() || t1 <= t0 || buckets == 0 || ch >= self.nch {
            return out;
        }
        let i0 = self.lower(t0).saturating_sub(1);
        let i1 = self.lower(t1).min(self.t.len());
        let n = i1.saturating_sub(i0);
        if n == 0 {
            return out;
        }
        if n <= buckets * 2 {
            for i in i0..i1 {
                let v = self.v(i, ch);
                out.push((self.t[i], v, v));
            }
            return out;
        }
        let w = (t1 - t0) / buckets as f64;
        let mut i = i0;
        for b in 0..buckets {
            let te = t0 + (b + 1) as f64 * w;
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            let mut tl = 0.0;
            while i < i1 && (self.t[i] < te || b == buckets - 1) {
                let v = self.v(i, ch);
                lo = lo.min(v);
                hi = hi.max(v);
                tl = self.t[i];
                i += 1;
            }
            if lo.is_finite() {
                out.push((tl, lo, hi));
            }
        }
        out
    }

    /// Last.
    pub fn last(&self, ch: usize) -> Option<f64> {
        if self.t.is_empty() || ch >= self.nch { None } else { Some(f64::from(self.v(self.t.len() - 1, ch))) }
    }

    /// Value of a channel at (or just before) time t.
    pub fn at(&self, ch: usize, t: f64) -> Option<(f64, f64)> {
        if self.t.is_empty() || ch >= self.nch {
            return None;
        }
        let i = self.lower(t).min(self.t.len() - 1);
        let j = if i > 0 && (self.t[i] - t).abs() > (self.t[i - 1] - t).abs() { i - 1 } else { i };
        Some((self.t[j], f64::from(self.v(j, ch))))
    }
}

/// Binary historian file: magic, channel count, stride, rows of (t f64, y f32 x nch),
/// little-endian.  Written alongside the plant state so the record survives restarts.
const MAGIC: &[u8; 8] = b"TOKHIST1";

impl Trend {
    /// Encode at most `max_rows` rows (decimated evenly, newest row always kept).
    pub fn to_bytes(&self, max_rows: usize) -> Vec<u8> {
        let n = self.t.len();
        let step = n.div_ceil(max_rows.max(1)).max(1);
        let mut idx: Vec<usize> = (0..n).step_by(step).collect();
        if n > 0 && idx.last() != Some(&(n - 1)) {
            idx.push(n - 1);
        }
        let mut w = Vec::with_capacity(24 + idx.len() * (8 + 4 * self.nch));
        w.extend_from_slice(MAGIC);
        w.extend_from_slice(&(self.nch as u32).to_le_bytes());
        w.extend_from_slice(&(self.stride as u32).to_le_bytes());
        w.extend_from_slice(&(idx.len() as u64).to_le_bytes());
        for i in idx {
            w.extend_from_slice(&self.t[i].to_le_bytes());
            for v in self.row(i) {
                w.extend_from_slice(&v.to_le_bytes());
            }
        }
        w
    }

    /// Decode a historian record; a channel count other than `nch` is rejected.
    pub fn from_bytes(b: &[u8], nch: usize) -> Result<Trend, String> {
        let bad = || "not a historian record".to_string();
        if b.len() < 24 || &b[..8] != MAGIC {
            return Err(bad());
        }
        let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let arr = |o: usize| -> [u8; 8] { std::array::from_fn(|i| b[o + i]) };
        if u32_at(8) as usize != nch {
            return Err(format!("historian has {} channels, expected {nch}", u32_at(8)));
        }
        let stride = u32_at(12).max(1) as usize;
        let rows = u64::from_le_bytes(arr(16)) as usize;
        let rl = 8 + 4 * nch;
        // checked: a forged row count must not wrap around to the file length
        if rows.checked_mul(rl).and_then(|n| n.checked_add(24)) != Some(b.len()) {
            return Err(bad());
        }
        let mut tr = Trend::with_channels(48_000.max(rows), nch);
        tr.stride = stride;
        for r in 0..rows {
            let o = 24 + r * rl;
            tr.t.push(f64::from_le_bytes(arr(o)));
            for j in 0..nch {
                let p = o + 8 + 4 * j;
                tr.y.push(f32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]));
            }
        }
        Ok(tr)
    }

    /// Save at most `max_rows` rows to a file (atomic rename).
    pub fn save_bin(&self, path: &std::path::Path, max_rows: usize) -> std::io::Result<()> {
        let tmp = path.with_extension("tmp");
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&tmp, self.to_bytes(max_rows))?;
        std::fs::rename(&tmp, path)
    }

    /// Load a historian file written by `save_bin`.
    pub fn load_bin(path: &std::path::Path, nch: usize) -> Result<Trend, crate::error::LoadError> {
        let b = std::fs::read(path).map_err(|source| crate::error::LoadError::Io { path: path.to_path_buf(), source })?;
        Self::from_bytes(&b, nch).map_err(|reason| crate::error::LoadError::Format { path: path.to_path_buf(), reason })
    }
}
