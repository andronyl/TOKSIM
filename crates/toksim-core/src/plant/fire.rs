//! Fire zones with detection and automatic suppression.
use serde::{Deserialize, Serialize};

use crate::Severity;
use crate::rng::Rng;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FireZone {
    MainTransformer,
    CableGalleryA,
    CableGalleryB,
    HcdPowerSupplies,
    CryoCompressors,
    TritiumBuilding,
}

impl FireZone {
    pub const ALL: [FireZone; 6] = [
        FireZone::MainTransformer,
        FireZone::CableGalleryA,
        FireZone::CableGalleryB,
        FireZone::HcdPowerSupplies,
        FireZone::CryoCompressors,
        FireZone::TritiumBuilding,
    ];
    pub fn label(self) -> &'static str {
        match self {
            FireZone::MainTransformer => "MAIN TRANSFORMER YARD",
            FireZone::CableGalleryA => "CABLE GALLERY TRAIN A",
            FireZone::CableGalleryB => "CABLE GALLERY TRAIN B",
            FireZone::HcdPowerSupplies => "H&CD POWER SUPPLY HALL",
            FireZone::CryoCompressors => "CRYOPLANT COMPRESSOR BUILDING",
            FireZone::TritiumBuilding => "TRITIUM BUILDING",
        }
    }
    pub fn pa_name(self) -> &'static str {
        match self {
            FireZone::MainTransformer => "the main transformer yard",
            FireZone::CableGalleryA => "cable gallery train A",
            FireZone::CableGalleryB => "cable gallery train B",
            FireZone::HcdPowerSupplies => "the heating power supply hall",
            FireZone::CryoCompressors => "the cryoplant compressor building",
            FireZone::TritiumBuilding => "the tritium building",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FireState {
    None,
    Incipient,
    Developing,
    Suppressed,
    BurnedOut,
}

impl FireState {
    pub fn label(self) -> &'static str {
        match self {
            FireState::None => "NORMAL",
            FireState::Incipient => "INCIPIENT",
            FireState::Developing => "FIRE",
            FireState::Suppressed => "SUPPRESSED",
            FireState::BurnedOut => "BURNED OUT",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fire {
    pub zone: FireZone,
    pub state: FireState,
    pub timer: f64,
    pub detected: bool,
    pub suppression_ok: bool,
    pub damage_done: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FireProtection {
    pub zones: Vec<Fire>,
}

impl Default for FireProtection {
    fn default() -> Self {
        Self {
            zones: FireZone::ALL
                .iter()
                .map(|&z| Fire { zone: z, state: FireState::None, timer: 0.0, detected: false, suppression_ok: true, damage_done: false })
                .collect(),
        }
    }
}

impl FireProtection {
    pub fn ignite(&mut self, zone: FireZone) -> bool {
        let f = self.zones.iter_mut().find(|f| f.zone == zone).expect("fire zone");
        if matches!(f.state, FireState::None | FireState::Suppressed) {
            f.state = FireState::Incipient;
            f.timer = 0.0;
            f.detected = false;
            return true;
        }
        false
    }

    pub fn any_active(&self) -> bool {
        self.zones.iter().any(|f| matches!(f.state, FireState::Incipient | FireState::Developing))
    }

    /// Returns events and the list of zones whose fire has just caused damage.
    pub fn step(&mut self, dt: f64, rng: &mut Rng) -> (Vec<(Severity, String)>, Vec<FireZone>) {
        let mut ev = Vec::new();
        let mut damaged = Vec::new();
        for f in self.zones.iter_mut() {
            match f.state {
                FireState::Incipient => {
                    f.timer += dt;
                    if !f.detected && f.timer > 20.0 {
                        f.detected = true;
                        ev.push((Severity::Alarm, format!("FIRE DETECTED: {}", f.zone.label())));
                    }
                    if f.timer > 45.0 {
                        if f.suppression_ok && rng.random() < 0.85 {
                            f.state = FireState::Suppressed;
                            ev.push((Severity::Warn, format!("fire suppression discharged: {} - fire extinguished", f.zone.label())));
                        } else {
                            f.state = FireState::Developing;
                            f.timer = 0.0;
                            ev.push((Severity::Alarm, format!("FIRE NOT CONTROLLED by fixed suppression: {}", f.zone.label())));
                        }
                    }
                }
                FireState::Developing => {
                    f.timer += dt;
                    if !f.damage_done && f.timer > 60.0 {
                        f.damage_done = true;
                        damaged.push(f.zone);
                        ev.push((Severity::Alarm, format!("fire damage to equipment in {}", f.zone.label())));
                    }
                    if f.timer > 1800.0 {
                        f.state = FireState::BurnedOut;
                        ev.push((Severity::Warn, format!("fire brigade reports fire out: {}", f.zone.label())));
                    }
                }
                _ => {}
            }
        }
        (ev, damaged)
    }
}
