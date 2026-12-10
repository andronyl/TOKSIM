//! Key parameter rows for the tokamak.
//!
//! Split out of the parent module, whose imports it shares.

#[allow(clippy::wildcard_imports)]
use super::*;

pub(super) fn tok_key_params(e: &Engine) -> Vec<(String, String, &'static str, Lvl)> {
    let v = &e.v;
    let alive = v.plasma;
    let m = &e.cfg.machine;
    let ql = e.cfg.blanket.divertor_q_limit;
    let g = |x: f64, w: f64, t: f64, low: bool| if alive { grade(x, w, t, low) } else { Lvl::Normal };
    let pv = |x: f64| if alive { fmt(x) } else { "---".into() };
    vec![
        ("PLASMA".into(), String::new(), "", Lvl::Normal),
        ("Plasma current".into(), fmt(v.ip), "MA", Lvl::Normal),
        ("Line-avg density".into(), pv(v.nbar), "1e20/m3", Lvl::Normal),
        ("Greenwald fraction".into(), pv(v.fg), "-", g(v.fg, 0.95, 1.05, false)),
        ("Te(0) / Ti(0)".into(), if alive { format!("{:.1} / {:.1}", v.te0, v.ti0) } else { "---".into() }, "keV", Lvl::Normal),
        ("Stored energy".into(), pv(v.w_th), "MJ", Lvl::Normal),
        ("H98(y,2)".into(), pv(v.h98), "-", Lvl::Normal),
        ("Fusion power".into(), pv(v.p_fus), "MW", Lvl::Normal),
        ("Q".into(), pv(v.q_plasma), "-", Lvl::Normal),
        ("Aux heating".into(), fmt(v.p_aux), "MW", Lvl::Normal),
        ("Radiated power".into(), pv(v.p_rad), "MW", Lvl::Normal),
        ("Psep / P_LH".into(), if alive { format!("{:.1} / {:.1}", v.p_sep, v.p_lh) } else { "---".into() }, "MW", Lvl::Normal),
        ("beta_N".into(), pv(v.beta_n), "-", g(v.beta_n, 0.9 * m.beta_n_limit, m.beta_n_limit, false)),
        ("q95".into(), pv(v.q95), "-", g(v.q95, 2.5, 2.0, true)),
        ("Disruption predictor".into(), pv(v.risk), "-", g(v.risk, 0.5, e.pcs.dms_threshold, false)),
        ("EXHAUST".into(), String::new(), "", Lvl::Normal),
        ("Divertor peak q".into(), fmt(v.q_div), "MW/m2", grade(v.q_div, 0.8 * ql, ql, false)),
        ("Target surface".into(), format!("{:.0}", v.t_surf), "C", grade(v.t_surf, 1300.0, 3420.0, false)),
        ("PLANT".into(), String::new(), "", Lvl::Normal),
        ("Toroidal field".into(), fmt(v.b0), "T", Lvl::Normal),
        ("TF margin".into(), fmt(v.tf_margin), "K", if v.tf_on { grade(v.tf_margin, 1.0, 0.3, true) } else { Lvl::Normal }),
        ("CS flux".into(), format!("{:.1}", v.cs_frac * 100.0), "%", Lvl::Normal),
        ("Vessel pressure".into(), format!("{:.2e}", v.vv_pressure), "Pa", grade(v.vv_pressure, 1e-3, 1.0, false)),
        ("FW flow / temp".into(), format!("{:.0} / {:.0}", v.fw_flow * 100.0, v.fw_temp), "% / C", grade(v.fw_flow, 0.9, 0.6, true)),
        ("Thermal power".into(), format!("{:.0}", v.p_th), "MWth", Lvl::Normal),
        ("Net electric".into(), format!("{:.1}", v.p_net), "MWe", Lvl::Normal),
        (
            "Class IV / III".into(),
            format!("{} / {}{}", if v.class4 { "ON" } else { "OFF" }, if v.class3a { "A" } else { "-" }, if v.class3b { "B" } else { "-" }),
            "",
            if v.sbo {
                Lvl::Emerg
            } else if !v.class4 {
                Lvl::High
            } else {
                Lvl::Normal
            },
        ),
        ("Vault tritium".into(), format!("{:.2}", v.vault_dac), "DAC", grade(v.vault_dac, 1.0, 10.0, false)),
        ("Stack release".into(), format!("{:.4}", v.stack_release), "g", grade(v.stack_release, 0.01, 0.1, false)),
        ("Open work orders".into(), format!("{}", v.open_work_orders), "", Lvl::Normal),
        (
            "LCOs entered".into(),
            format!("{}", v.lco_entered),
            "",
            if v.lco_overdue > 0 {
                Lvl::High
            } else if v.lco_entered > 0 {
                Lvl::Med
            } else {
                Lvl::Normal
            },
        ),
    ]
}
