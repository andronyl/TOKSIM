//! Test and example code: a panic is how a failed check reports itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! SBR-1 (boiling water reactor): steady state, transients, accidents and a
//! startup from cold, each driven the way an operator would.
use toksim_core::engine::info::Role;
use toksim_core::smr::*;

fn run(s: &mut Smr, secs: f64, grid: bool) {
    let n = (secs / DT).round() as usize;
    for _ in 0..n {
        s.step(grid);
    }
}

fn op(s: &mut Smr, c: SmrCommand) -> toksim_core::error::CmdResult {
    s.command(c, "op", Role::Engineer)
}

fn status(s: &Smr) -> String {
    format!(
        "t={:7.0} aprm={:6.2} q={:6.1} p={:5.3} lvl={:+5.2} flow={:4.2} fw={:5.1} st={:5.1} pe={:5.1} tw={:5.1} pool={:5.1} pdw={:5.3} unc={:4.2} cd={:4.2} trip={} fo={} mode={:?}",
        s.t,
        s.aprm(),
        s.q_core() / 1e6,
        s.p,
        s.level,
        s.flow,
        s.w_fw,
        s.w_steam.total(),
        s.p_e,
        s.t_w,
        s.cont.pool_t,
        s.cont.p_dw,
        s.sa.uncovered,
        s.sa.core_damage,
        s.tripped,
        s.first_out,
        s.mode
    )
}

fn finite(s: &Smr) {
    for (k, v) in [
        ("n", s.kin.n),
        ("p", s.p),
        ("level", s.level),
        ("t_w", s.t_w),
        ("t_fuel", s.t_fuel),
        ("t_clad", s.t_clad),
        ("pool", s.cont.pool_t),
        ("p_dw", s.cont.p_dw),
        ("m_w", s.m_w),
        ("m_s", s.m_s),
    ] {
        assert!(v.is_finite(), "{k} not finite: {}", status(s));
    }
}

#[test]
fn steady_state_at_rated_power() {
    let mut s = Smr::new(1);
    for _ in 0..6 {
        run(&mut s, 100.0, true);
        println!("{}", status(&s));
    }
    assert!(!s.tripped, "{}", status(&s));
    assert!((s.aprm() - 100.0).abs() < 3.0, "{}", status(&s));
    assert!((s.p - 7.0).abs() < 0.1);
    assert!((s.level - L_NWL).abs() < 0.2);
    assert!((s.p_e - 56.0).abs() < 3.0);
    let (mcpr, lhgr, _) = s.limits();
    assert!(mcpr > 1.3 && lhgr < 44.0, "mcpr {mcpr} lhgr {lhgr}");
    assert!(!s.oprm.armed);
}

#[test]
fn turbine_trip_scrams_and_feedwater_recovers_level() {
    let mut s = Smr::new(2);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::TurbineTrip);
    run(&mut s, 5.0, true);
    assert!(s.tripped && s.rps.tsv, "{}", status(&s));
    run(&mut s, 300.0, true);
    println!("{}", status(&s));
    assert!(s.rods.all_in());
    assert!(s.aprm() < 1.0);
    assert!(s.level > L2 && s.level < L8, "{}", status(&s));
    assert!(!s.eccs.init);
    assert!(s.p < 7.7);
}

#[test]
fn msiv_closure_scrams_and_isolates() {
    let mut s = Smr::new(3);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::MsivClosure);
    run(&mut s, 600.0, true);
    println!("{}", status(&s));
    assert!(s.tripped && s.rps.msiv);
    assert!(s.msiv[0] < 0.01 && s.msiv[1] < 0.01);
    assert!(s.sa.uncovered < 0.01);
    assert!(s.p < 8.2);
}

#[test]
fn two_pump_trip_lands_in_the_exclusion_region_and_the_oprm_trips() {
    let mut s = Smr::new(4);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::RecircTrip);
    run(&mut s, 30.0, true);
    println!("{}", status(&s));
    assert!(s.v.stability >= 1.0, "stability {}", s.v.stability);
    assert!(s.oprm.armed);
    run(&mut s, 300.0, true);
    println!("{}", status(&s));
    assert!(s.tripped && s.rps.oprm, "OPRM should scram: {}", status(&s));
    assert_eq!(s.sa.clad_failed, 0.0);
}

#[test]
fn inserting_rods_after_a_pump_trip_avoids_the_oprm_scram() {
    let mut s = Smr::new(5);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::RecircTrip);
    run(&mut s, 15.0, true);
    for g in [11, 10, 9] {
        op(&mut s, SmrCommand::RodDriveIn(g)).unwrap();
    }
    run(&mut s, 240.0, true);
    println!("{}", status(&s));
    assert!(!s.tripped, "{}", status(&s));
    assert!(s.v.stability < 1.0, "stability {}", s.v.stability);
    assert!(s.v.osc_pp < 10.0);
}

#[test]
fn atws_with_slc_and_level_reduction_shuts_the_reactor_down() {
    let mut s = Smr::new(6);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::AtwsHydraulic);
    s.inject(SmrMalfunction::MsivClosure);
    run(&mut s, 60.0, true);
    assert!(s.tripped && !s.rods.all_in(), "ATWS: {}", status(&s));
    assert!(s.rods.ari && s.recirc.iter().all(|r| r.tripped));
    op(&mut s, SmrCommand::AdsInhibit(true)).unwrap();
    op(&mut s, SmrCommand::Slc(0, true)).unwrap();
    op(&mut s, SmrCommand::Slc(1, true)).unwrap();
    op(&mut s, SmrCommand::FwPump(0, false)).unwrap();
    op(&mut s, SmrCommand::FwPump(1, false)).unwrap();
    op(&mut s, SmrCommand::RhrPump(0, true)).unwrap();
    op(&mut s, SmrCommand::RhrLineup(0, RhrMode::Spc)).unwrap();
    for _ in 0..12 {
        run(&mut s, 100.0, true);
        println!("{}", status(&s));
    }
    assert!(s.boron > 600.0, "boron {}", s.boron);
    assert!(s.aprm() < 5.0, "{}", status(&s));
    assert!(!s.ads.actuated);
    assert_eq!(s.sa.core_damage, 0.0);
    finite(&s);
}

#[test]
fn draining_the_scram_discharge_volume_allows_a_second_scram() {
    let mut s = Smr::new(7);
    run(&mut s, 5.0, true);
    s.inject(SmrMalfunction::AtwsHydraulic);
    run(&mut s, 15.0, true);
    assert!(s.tripped && !s.rods.all_in());
    // ARI is also defeated by the hydraulic lock
    assert!(s.rods.pos.iter().any(|p| *p > 40.0));
    op(&mut s, SmrCommand::Bypass("sdv_hi".into(), true)).unwrap();
    op(&mut s, SmrCommand::ScramReset).unwrap();
    run(&mut s, 150.0, true);
    assert!(!s.has(SmrMalfunction::AtwsHydraulic), "SDV drained: {}", s.rods.sdv);
    op(&mut s, SmrCommand::ManualScram).unwrap();
    run(&mut s, 10.0, true);
    assert!(s.rods.all_in());
}

#[test]
fn station_blackout_rcic_keeps_the_core_covered() {
    let mut s = Smr::new(8);
    s.inject(SmrMalfunction::Sbo);
    run(&mut s, 600.0, false);
    op(&mut s, SmrCommand::LoadShed(true)).unwrap();
    for _ in 0..12 {
        run(&mut s, 1200.0, false);
        println!("{}", status(&s));
    }
    assert!(!s.elec.bus_1e[0] && !s.elec.bus_1e[1]);
    assert!(s.elec.dc && s.elec.battery > 0.3, "battery {}", s.elec.battery);
    assert!(s.sa.uncovered < 0.01, "{}", status(&s));
    assert_eq!(s.sa.core_damage, 0.0);
}

#[test]
fn station_blackout_without_injection_melts_and_enters_samg() {
    let mut s = Smr::new(9);
    s.inject(SmrMalfunction::Sbo);
    s.inject(SmrMalfunction::RcicTrip);
    s.inject(SmrMalfunction::HpcfFail);
    run(&mut s, 7.0 * 3600.0, false);
    println!("{}", status(&s));
    assert!(s.sa.samg, "SAMG entry");
    assert!(s.sa.core_damage > 0.05, "{}", status(&s));
    assert!(s.sa.ox > 0.0 && s.cont.ww_h2 + s.cont.dw_h2 + s.sa.h2_rpv > 1.0);
    assert!(s.info.reports.iter().any(|r| r.title.contains("blackout")));
    assert!(s.samg_status().iter().any(|g| g.needed));
    finite(&s);
}

#[test]
fn depressurising_and_fire_engine_injection_stop_a_melt_in_the_vessel() {
    let mut s = Smr::new(10);
    s.inject(SmrMalfunction::Sbo);
    s.inject(SmrMalfunction::RcicTrip);
    s.inject(SmrMalfunction::HpcfFail);
    op(&mut s, SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::RpvInjection)).unwrap();
    op(&mut s, SmrCommand::Deploy(PortableKind::FireEngine, PortTarget::RpvInjection)).unwrap();
    op(&mut s, SmrCommand::Deploy(PortableKind::PowerTruckSmall, PortTarget::Bus1e)).unwrap();
    while s.cet() < 650.0 && s.t < 8.0 * 3600.0 {
        run(&mut s, 30.0, false);
    }
    assert!(s.sa.samg, "{}", status(&s));
    for i in 0..3 {
        op(&mut s, SmrCommand::Srv(i, ValveMode::Open)).unwrap();
    }
    for _ in 0..8 {
        run(&mut s, 900.0, false);
        println!("{}", status(&s));
    }
    assert!(s.p < 1.0);
    assert!(s.eccs.w_alt > 5.0, "fire engines injecting {}", s.eccs.w_alt);
    assert!(!s.sa.vessel_failed, "{}", status(&s));
    assert!(s.sa.core_damage < 0.4, "{}", status(&s));
    assert!(s.sa.uncovered < 0.2, "{}", status(&s));
}

#[test]
fn loss_of_feedwater_without_rcic_leads_to_ads_and_low_pressure_injection() {
    let mut s = Smr::new(11);
    s.inject(SmrMalfunction::RcicTrip);
    s.inject(SmrMalfunction::HpcfFail);
    run(&mut s, 5.0, true);
    s.inject(SmrMalfunction::FeedwaterLoss);
    op(&mut s, SmrCommand::CrdPump(false)).unwrap();
    for _ in 0..16 {
        run(&mut s, 900.0, true);
        println!("{}", status(&s));
    }
    assert!(s.tripped && s.eccs.init);
    assert!(s.ads.actuated, "ADS should depressurise: {}", status(&s));
    assert!(s.p < 1.5);
    assert!(s.level > 0.0, "core reflooded: {}", status(&s));
    assert!(s.sa.core_damage < 0.01, "{}", status(&s));
}

#[test]
fn large_loca_is_handled_by_low_pressure_eccs() {
    let mut s = Smr::new(12);
    run(&mut s, 10.0, true);
    s.inject(SmrMalfunction::LargeLoca);
    for _ in 0..6 {
        run(&mut s, 300.0, true);
        println!("{}", status(&s));
    }
    assert!(s.tripped && s.eccs.init && s.rps.dw_p);
    assert!(s.cont.p_dw > DW_HI_P && !s.cont.failed);
    assert!(s.sa.core_damage < 0.01, "{}", status(&s));
    finite(&s);
}

/// The startup from cold, as the procedure SBR-NOP-1 has it, driven by a
/// scripted operator: criticality, heat-up below 55 C/h, pressurisation,
/// feedwater, RUN, turbine roll and synchronisation.
#[test]
fn startup_from_cold_shutdown_to_the_grid() {
    let mut s = Smr::cold_shutdown(13);
    op(&mut s, SmrCommand::RhrPump(0, false)).unwrap();
    op(&mut s, SmrCommand::RhrLineup(0, RhrMode::Standby)).unwrap();
    op(&mut s, SmrCommand::HeadVent(false)).unwrap();
    op(&mut s, SmrCommand::Mode(ModeSwitch::Startup)).unwrap();
    op(&mut s, SmrCommand::PressureSetpoint(7.0)).unwrap();
    let mut max_rate: f64 = 0.0;
    let mut critical_at = None;
    let (mut last_t, mut last_tw) = (s.t, s.t_w);
    let mut synced = false;
    let mut last_move = 0.0;
    for _ in 0..(11 * 360) {
        run(&mut s, 10.0, true);
        assert!(!s.tripped, "scram during startup: {}", status(&s));
        // heat-up rate over 10 minutes
        if s.t - last_t >= 600.0 {
            max_rate = max_rate.max((s.t_w - last_tw) / (s.t - last_t) * 3600.0);
            last_t = s.t;
            last_tw = s.t_w;
        }
        // IRM ranging and SRM retraction
        for ch in 0..2 {
            let r = s.irm(ch);
            if r > 60.0 && s.nms.irm_range[ch] < 10 {
                let up = s.nms.irm_range[ch] + 1;
                op(&mut s, SmrCommand::IrmRange(ch, up)).unwrap();
            }
            if r < 15.0 && s.nms.irm_range[ch] > 1 {
                let down = s.nms.irm_range[ch] - 1;
                op(&mut s, SmrCommand::IrmRange(ch, down)).unwrap();
            }
        }
        if s.nms.irm_range.iter().all(|r| *r >= 3) && s.nms.srm_inserted {
            op(&mut s, SmrCommand::SrmInsert(false)).unwrap();
        }
        // level: CRD adds water, heat-up swells it: reject to radwaste
        let rej = (2.0 + 6.0 * (s.level - L_NWL)).clamp(0.0, 8.0);
        if s.fw.iter().all(|f| !f.running) {
            op(&mut s, SmrCommand::RwcuReject(rej)).unwrap();
        }
        // power: target heat-up of about 45 C/h, later the bypass load
        let target = if s.p < 6.8 { 0.03 } else { 0.08 };
        if critical_at.is_none() && s.v.sur > 0.3 && s.kin.n > 1e-8 {
            critical_at = Some(s.t);
        }
        let n = s.kin.n;
        let settle = s.t - last_move > if critical_at.is_none() { 30.0 } else { 60.0 };
        if settle && ((critical_at.is_none() && s.v.sur < 0.2) || (critical_at.is_some() && n < target * 0.8 && s.v.sur < 0.4)) {
            last_move = s.t;
            let next = (0..N_GROUPS).find(|&g| s.rods.pos[g] < NOTCH_MAX && s.rwm_check(g, s.rods.pos[g] + 2.0).is_ok());
            if let Some(g) = next {
                op(&mut s, SmrCommand::RodSelect(g)).unwrap();
                let _ = op(&mut s, SmrCommand::RodWithdraw);
            }
        } else if n > target * 1.4 || s.v.sur > 0.8 {
            last_move = s.t;
            let g = (0..N_GROUPS).rev().find(|&g| s.rods.pos[g] > 0.0).unwrap_or(0);
            op(&mut s, SmrCommand::RodSelect(g)).unwrap();
            op(&mut s, SmrCommand::RodInsert).unwrap();
        }
        // steam lines open once there is pressure
        if s.p > 1.0 && s.msiv_cmd.iter().any(|m| !m) {
            op(&mut s, SmrCommand::Msiv(0, true)).unwrap();
            op(&mut s, SmrCommand::Msiv(1, true)).unwrap();
        }
        if s.p > 6.8 && !s.fw[0].running {
            op(&mut s, SmrCommand::RwcuReject(0.0)).unwrap();
            op(&mut s, SmrCommand::FwPump(0, true)).unwrap();
            op(&mut s, SmrCommand::FwAuto(true)).unwrap();
            op(&mut s, SmrCommand::FwThreeElement(false)).unwrap();
        }
        if s.mode == ModeSwitch::Startup && s.aprm() > 6.0 && s.p > 6.5 {
            op(&mut s, SmrCommand::Mode(ModeSwitch::Run)).unwrap();
        }
        if s.mode == ModeSwitch::Run && s.turbine == TurbineState::Tripped {
            op(&mut s, SmrCommand::TurbineLatch).unwrap();
        }
        if s.turbine == TurbineState::Latched && (s.turb_speed - 1500.0).abs() < 5.0 {
            op(&mut s, SmrCommand::GeneratorSync).unwrap();
            op(&mut s, SmrCommand::TurbineLoad(3.0)).unwrap();
        }
        if s.turbine == TurbineState::Online && s.t_fw > 0.0 {
            synced = true;
            if s.p_e > 2.0 {
                break;
            }
        }
        if (s.t as i64) % 1800 < 10 {
            println!("{} irm={:?} rods={:?}", status(&s), s.nms.irm_range, s.rods.pos);
        }
    }
    println!("{}", status(&s));
    assert!(critical_at.is_some(), "never critical");
    assert!(synced && s.turbine == TurbineState::Online, "{}", status(&s));
    assert_eq!(s.mode, ModeSwitch::Run);
    assert!(max_rate < 60.0, "heat-up rate {max_rate:.1} C/h");
    assert!(s.p > 6.5);
}

#[test]
fn every_malfunction_stays_finite() {
    for m in SmrMalfunction::ALL {
        let mut s = Smr::new(20);
        run(&mut s, 2.0, true);
        s.inject(m);
        run(&mut s, 300.0, !matches!(m, SmrMalfunction::Loop | SmrMalfunction::Sbo));
        finite(&s);
        assert!(m.description().len() > 5 && SmrMalfunction::from_key(m.key()) == Some(m));
    }
}

#[test]
fn saved_plant_round_trips() {
    let mut s = Smr::new(21);
    run(&mut s, 30.0, true);
    let json = serde_json::to_string(&s).unwrap();
    let mut back: Smr = serde_json::from_str(&json).unwrap();
    back.post_load();
    assert_eq!(back.mode, s.mode);
    assert!((back.p - s.p).abs() < 1e-9 && (back.level - s.level).abs() < 1e-9);
    run(&mut back, 30.0, true);
    assert!(!back.tripped);
}

#[test]
fn refuelling_outage_ends_in_cold_shutdown() {
    let mut s = Smr::new(22);
    run(&mut s, 5.0, true);
    s.command(SmrCommand::OutageStart, "ss", Role::Supervisor).unwrap_err();
    op(&mut s, SmrCommand::ManualScram).unwrap();
    run(&mut s, 20.0, true);
    s.command(SmrCommand::OutageStart, "ss", Role::Supervisor).unwrap();
    for _ in 0..6 {
        s.command(SmrCommand::OutageSkip, "i", Role::Instructor).unwrap();
        run(&mut s, 5.0, true);
        let _ = s.command(SmrCommand::OutageAdvance, "ss", Role::Supervisor);
        run(&mut s, 5.0, true);
    }
    run(&mut s, 60.0, true);
    assert!(s.fuel.outage.is_none(), "outage still at {:?}", s.fuel.outage.as_ref().map(|o| o.step));
    assert_eq!(s.mode, ModeSwitch::Shutdown);
    assert!(s.t_w < 100.0 && s.rods.all_in());
    assert_eq!(s.fuel.burnup, 0.0);
}
