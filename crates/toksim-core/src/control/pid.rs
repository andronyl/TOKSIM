//! PI(D) controller with bumpless AUTO/MAN transfer and anti-windup.
use serde::{Deserialize, Serialize};

/// Operating mode of a control loop.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LoopMode {
    /// Automatic: the controller sets the output.
    Auto,
    /// Manual: the operator sets the output.
    Man,
}

impl LoopMode {
    /// Display label.
    pub fn label(self) -> &'static str {
        match self {
            LoopMode::Auto => "AUTO",
            LoopMode::Man => "MAN",
        }
    }
}

/// A PID controller with anti-windup and bumpless transfer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pid {
    /// Tag.
    pub tag: String,
    /// Description.
    pub description: String,
    /// Proportional gain.
    pub kp: f64,
    /// Integral gain.
    pub ki: f64,
    /// Derivative gain.
    pub kd: f64,
    /// Output minimum.
    pub out_min: f64,
    /// Output maximum.
    pub out_max: f64,
    /// Process value unit.
    pub pv_unit: String,
    /// Output unit.
    pub out_unit: String,
    /// Whether normalise.
    pub normalise: bool,
    /// Whether reverse.
    pub reverse: bool,
    /// Operating mode.
    pub mode: LoopMode,
    /// Whether it is active.
    pub active: bool,
    /// Set point.
    pub sp: f64,
    /// Process value.
    pub pv: f64,
    /// Outputs of the last step.
    pub out: f64,
    /// Man output.
    pub man_out: f64,
    /// Integ.
    pub integ: f64,
    prev_err: f64,
}

impl Pid {
    /// Create a new pid.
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
    /// Reset.
    pub fn reset(&mut self) {
        self.integ = 0.0;
        self.prev_err = 0.0;
    }
    /// Set the Operating mode.
    pub fn set_mode(&mut self, m: LoopMode) {
        if m == LoopMode::Man && self.mode != LoopMode::Man {
            self.man_out = self.out;
        }
        self.mode = m;
    }
    /// Update the state.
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
