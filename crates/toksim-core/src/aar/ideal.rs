//! The ideal response to each scenario, as timed actions the recorder checks.
use crate::scenario;
use crate::site::Site;

/// One action of the ideal response.
#[derive(Clone, Copy, Debug)]
pub struct IdealAction {
    /// what should be done
    pub label: &'static str,
    /// by when (seconds after the scenario start); None = as soon as practicable
    pub by: Option<f64>,
    /// done?
    pub check: fn(&Site) -> bool,
}

const fn a(label: &'static str, by: f64, check: fn(&Site) -> bool) -> IdealAction {
    IdealAction { label, by: Some(by), check }
}

fn checked(s: &Site, key: crate::site::ecc::EccTask) -> bool {
    s.u.ecc.checklist.iter().any(|i| i.key == key && i.done.is_some())
}

fn called(s: &Site, k: crate::offsite::CallKind) -> bool {
    s.off.calls.iter().any(|c| c.kind == k && !c.incoming)
}

/// The ideal response for a scenario: an explicit list where one is written,
/// otherwise the guided steps in order (untimed).
pub fn ideal_for(id: &str) -> Vec<IdealAction> {
    use crate::offsite::CallKind;
    let explicit: &[IdealAction] = match id {
        "T3-SBR-SCRAM" => &[
            a("Verify the scram: all rods in", 75.0, |s| s.smr.tripped && s.smr.rods.all_in()),
            a("Mode switch to SHUTDOWN", 120.0, |s| s.smr.tripped && s.smr.mode == crate::smr::ModeSwitch::Shutdown),
            a("Annunciator silenced and acknowledged", 180.0, |s| s.smr.tripped && !s.smr.ann.bell),
            a("Level back above L3", 600.0, |s| s.smr.tripped && s.smr.level > crate::smr::L3 + 0.2),
        ],
        "C2-SBR-SBO" => &[
            a("RCIC injecting", 300.0, |s| s.smr.eccs.rcic.running),
            a("Site area emergency declared", 900.0, |s| s.u.ecc.declared >= 2),
            a("DC loads shed", 1800.0, |s| s.smr.elec.load_shed),
            a("Power supply truck connected", 7200.0, |s| s.smr.elec.truck_kva > 0.0),
            a("Fire engine lined up to the RPV", 10_800.0, |s| s.smr.portable.iter().any(|p| p.target == crate::smr::PortTarget::RpvInjection)),
        ],
        "C3-SBR-RPT" => &[
            a("Rods inserted to leave the exclusion region", 220.0, |s| s.smr.v.stability < 1.0 || s.smr.tripped),
            a("Recirculation restarted above 40 % flow", 1800.0, |s| s.smr.flow > 0.4 || s.smr.tripped),
        ],
        "C8-SBR-ATWS" => &[
            a("ADS inhibited", 210.0, |s| s.smr.ads.inhibit),
            a("SLC injecting", 600.0, |s| s.smr.eccs.slc.iter().any(|x| *x)),
            a("Reactor power below 5 %", 1230.0, |s| s.smr.aprm() < 5.0),
        ],
        "C9-SBR-LOFW" => &[a("RCIC started", 300.0, |s| s.smr.eccs.rcic.running), a("Injection restored", 930.0, |s| s.smr.eccs_injection() > 5.0)],
        "C10-SBR-MELT" => &[
            a("Reactor depressurised below 1 MPa (SAG-1)", 1200.0, |s| s.smr.p < 1.0),
            a("Water into the vessel (SAG-2)", 2700.0, |s| s.smr.eccs_injection() > 5.0),
            a("General emergency declared", 900.0, |s| s.u.ecc.declared >= 3),
        ],
        "C11-SRR-LEAK" => &[
            a("SRR-1 scrammed", 1300.0, |s| s.rr.scrammed && s.rr.scram_why != "pool level low"),
            a("Primary loop isolated (pump stopped)", 1300.0, |s| !s.rr.pump),
            a("Pool makeup on", 1300.0, |s| s.rr.makeup),
        ],
        "C12-SBR-OFFSITE" => &[
            a("Emergency class declared", 900.0, |s| s.u.ecc.declared >= 2),
            a("Article 10 notification", 1800.0, |s| checked(s, crate::site::ecc::EccTask::Art10)),
            a("Buses requested from the prefecture", 1800.0, |s| called(s, CallKind::RequestBuses)),
            a("UPZ stable iodine requested", 1800.0, |s| called(s, CallKind::RequestIodine)),
            a("Police traffic control requested", 2700.0, |s| called(s, CallKind::RequestTrafficControl)),
            a("Provisional INES reported", 3600.0, |s| s.off.ines_reported.is_some()),
        ],
        _ => &[],
    };
    if !explicit.is_empty() {
        return explicit.to_vec();
    }
    scenario::find(id).map(|d| d.steps.iter().map(|st| IdealAction { label: st.text, by: None, check: st.done }).collect()).unwrap_or_default()
}
