//! PI(D) controller with bumpless AUTO/MAN transfer and anti-windup.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LoopMode {
    Auto,
    Man,
}

impl LoopMode {
    pub fn label(self) -> &'static str {
        match self {
            LoopMode::Auto => "AUTO",
            LoopMode::Man => "MAN",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pid {
    pub tag: String,
    pub description: String,
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub out_min: f64,
    pub out_max: f64,
    pub pv_unit: String,
    pub out_unit: String,
    pub normalise: bool,
    pub reverse: bool,
    pub mode: LoopMode,
    pub active: bool,
    pub sp: f64,
    pub pv: f64,
    pub out: f64,
    pub man_out: f64,
    pub integ: f64,
    prev_err: f64,
}

impl Pid {
    #[allow(clippy::too_many_arguments)]
    pub fn new(tag: &str, desc: &str, kp: f64, ki: f64, out_min: f64, out_max: f64, pv_unit: &str, out_unit: &str) -> Self {
        Self {
            tag: tag.into(),
            description: desc.into(),
            kp,
            ki,
            kd: 0.0,
            out_min,
            out_max,
            pv_unit: pv_unit.into(),
            out_unit: out_unit.into(),
            normalise: false,
            reverse: false,
            mode: LoopMode::Auto,
            active: false,
            sp: 0.0,
            pv: 0.0,
            out: 0.0,
            man_out: 0.0,
            integ: 0.0,
            prev_err: 0.0,
        }
    }
    pub fn reset(&mut self) {
        self.integ = 0.0;
        self.prev_err = 0.0;
    }
    pub fn set_mode(&mut self, m: LoopMode) {
        if m == LoopMode::Man && self.mode != LoopMode::Man {
            self.man_out = self.out;
        }
        self.mode = m;
    }
    pub fn update(&mut self, dt: f64, sp: f64, pv: f64, ff: f64) -> f64 {
        self.sp = sp;
        self.pv = pv;
        if self.mode == LoopMode::Man {
            self.out = self.man_out.clamp(self.out_min, self.out_max);
            self.integ = self.out - ff;
            return self.out;
        }
        if !self.active {
            self.out = ff.clamp(self.out_min, self.out_max);
            self.integ = 0.0;
            return self.out;
        }
        let mut err = sp - pv;
        if self.reverse {
            err = -err;
        }
        if self.normalise {
            err /= sp.abs().max(1e-6);
        }
        let deriv = if dt > 0.0 { (err - self.prev_err) / dt } else { 0.0 };
        self.prev_err = err;
        let trial = ff + self.kp * err + self.integ + self.ki * err * dt + self.kd * deriv;
        if (self.out_min < trial && trial < self.out_max) || (trial >= self.out_max && err < 0.0) || (trial <= self.out_min && err > 0.0) {
            self.integ += self.ki * err * dt;
        }
        self.out = (ff + self.kp * err + self.integ + self.kd * deriv).clamp(self.out_min, self.out_max);
        self.out
    }
}
