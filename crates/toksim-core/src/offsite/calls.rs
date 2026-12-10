//! Telephone calls between the emergency control centre and the (generic)
//! authorities and services.
use serde::{Deserialize, Serialize};

use super::{Inputs, Iodine, OffsiteResponse, Zone};
use crate::Severity;

/// Minutes an incoming call rings before it counts as missed.
pub const RING_MIN: f64 = 5.0;

/// An organisation the site talks to. All are generic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Agency {
    /// the island city office (and its branch offices)
    CityOffice,
    /// the prefectural government
    Prefecture,
    /// the national nuclear regulator
    Regulator,
    /// the national government's nuclear emergency response headquarters
    Government,
    /// the prefectural police
    Police,
    /// the island fire headquarters
    FireHq,
    /// the regional coast guard
    CoastGuard,
    /// the ferry operator
    Ferry,
    /// the press
    Press,
}

impl Agency {
    /// Every agency, in directory order.
    pub const ALL: [Agency; 9] = [
        Agency::Regulator,
        Agency::Government,
        Agency::Prefecture,
        Agency::CityOffice,
        Agency::Police,
        Agency::FireHq,
        Agency::CoastGuard,
        Agency::Ferry,
        Agency::Press,
    ];
    /// Name.
    pub fn label(self) -> &'static str {
        match self {
            Agency::CityOffice => "city office",
            Agency::Prefecture => "prefectural government",
            Agency::Regulator => "national nuclear regulator",
            Agency::Government => "national emergency response HQ",
            Agency::Police => "prefectural police",
            Agency::FireHq => "island fire HQ",
            Agency::CoastGuard => "regional coast guard",
            Agency::Ferry => "ferry operator",
            Agency::Press => "press",
        }
    }
    /// Japanese name.
    pub fn label_ja(self) -> &'static str {
        match self {
            Agency::CityOffice => "市役所",
            Agency::Prefecture => "県庁",
            Agency::Regulator => "原子力規制当局",
            Agency::Government => "原子力災害対策本部",
            Agency::Police => "県警察",
            Agency::FireHq => "島消防本部",
            Agency::CoastGuard => "海上保安部",
            Agency::Ferry => "フェリー会社",
            Agency::Press => "報道機関",
        }
    }
}

/// What a call is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallKind {
    /// notification of an emergency class
    Notify(u8),
    /// plant status and prognosis
    StatusReport,
    /// a question from the caller
    Query,
    /// ask the prefecture for buses from the mainland
    RequestBuses,
    /// ask for an extra (chartered) ferry
    RequestFerry,
    /// ask the police for traffic control on the evacuation routes
    RequestTrafficControl,
    /// ask the prefecture to distribute stable iodine in the UPZ
    RequestIodine,
    /// ask the fire HQ for an ambulance to the site
    RequestAmbulance,
    /// provisional INES rating
    Ines,
    /// internal marker (not shown)
    Marker,
}

impl CallKind {
    /// Label.
    pub fn label(self) -> String {
        match self {
            CallKind::Notify(k) => format!("notification: {}", crate::site::ecc::CLASSES[(k as usize).min(3)]),
            CallKind::StatusReport => "status report".into(),
            CallKind::Query => "query".into(),
            CallKind::RequestBuses => "request buses".into(),
            CallKind::RequestFerry => "request an extra ferry".into(),
            CallKind::RequestTrafficControl => "request traffic control".into(),
            CallKind::RequestIodine => "request UPZ iodine distribution".into(),
            CallKind::RequestAmbulance => "request an ambulance".into(),
            CallKind::Ines => "INES rating".into(),
            CallKind::Marker => String::new(),
        }
    }
    /// The calls the ECC can place, with the agency each goes to.
    pub const OUTGOING: [(Agency, CallKind); 7] = [
        (Agency::Regulator, CallKind::StatusReport),
        (Agency::Prefecture, CallKind::StatusReport),
        (Agency::Prefecture, CallKind::RequestBuses),
        (Agency::Prefecture, CallKind::RequestIodine),
        (Agency::Ferry, CallKind::RequestFerry),
        (Agency::Police, CallKind::RequestTrafficControl),
        (Agency::FireHq, CallKind::RequestAmbulance),
    ];
}

/// One telephone call.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Call {
    /// serial
    pub id: u64,
    /// time \[s\]
    pub t: f64,
    /// the other party
    pub agency: Agency,
    /// subject
    pub kind: CallKind,
    /// they called us
    pub incoming: bool,
    /// what was said
    pub text: String,
    /// the reply
    pub reply: String,
    /// answered at
    pub answered: Option<f64>,
    /// rang out
    pub missed: bool,
}

/// Log a call.
pub fn add(o: &mut OffsiteResponse, agency: Agency, kind: CallKind, incoming: bool, t: f64, text: String) -> u64 {
    o.call_serial += 1;
    let id = o.call_serial;
    o.log.add(
        t,
        if incoming { Severity::Warn } else { Severity::Info },
        "CALL",
        format!("{} {}: {text}", if incoming { "from" } else { "to" }, agency.label()),
    );
    o.calls.push(Call { id, t, agency, kind, incoming, text, reply: String::new(), answered: if incoming { None } else { Some(t) }, missed: false });
    id
}

/// Place a call from the emergency control centre.
pub fn place(o: &mut OffsiteResponse, a: Agency, k: CallKind, who: &str, t: f64) -> Result<String, crate::error::Refused> {
    let recent = |o: &OffsiteResponse, k: CallKind| o.calls.iter().any(|c| c.kind == k && !c.incoming && t - c.t < 1800.0);
    let reply: String = match (a, k) {
        (_, CallKind::Notify(cls)) => {
            let cls = cls.min(3) as usize;
            if o.known[cls].is_none() {
                o.known[cls] = Some(t);
            }
            format!("{} acknowledges the {}", a.label(), crate::site::ecc::CLASSES[cls])
        }
        (_, CallKind::StatusReport) => format!("{} takes the status report", a.label()),
        (Agency::Prefecture, CallKind::RequestBuses) => {
            if recent(o, k) {
                return Err("buses already requested in the last 30 min".into());
            }
            o.buses_due.push((t + 3.0 * 3600.0, 30));
            "prefecture: 30 buses from the mainland, by ferry, in about 3 h".into()
        }
        (Agency::Prefecture, CallKind::RequestIodine) => {
            if o.iodine_upz_at.is_some() {
                return Err("UPZ iodine distribution already under way".into());
            }
            o.iodine_upz_at = Some(t + 3.0 * 3600.0);
            "prefecture: stable iodine to the UPZ distribution points within about 3 h".into()
        }
        (Agency::Ferry | Agency::Prefecture, CallKind::RequestFerry) => {
            if o.ferries.len() >= 3 {
                return Err("the chartered ferry is already on its way".into());
            }
            super::traffic::charter(o, t);
            "ferry operator: a chartered ship will reach Ryotsu in about 4 h".into()
        }
        (Agency::Police, CallKind::RequestTrafficControl) => {
            if o.traffic_control_at.is_some() {
                return Err("traffic control already requested".into());
            }
            o.traffic_control_at = Some(t + 1800.0);
            "police: officers at the main junctions within 30 min, contraflow on the trunk roads".into()
        }
        (Agency::FireHq, CallKind::RequestAmbulance) => {
            super::traffic::spawn_ambulance(o, t);
            "fire HQ: ambulance dispatched from Kanai".into()
        }
        _ => return Err(format!("{} does not handle {}", a.label(), k.label()).into()),
    };
    let id = add(o, a, k, false, t, format!("{} ({who})", k.label()));
    if let Some(c) = o.calls.iter_mut().find(|c| c.id == id) {
        c.reply.clone_from(&reply);
    }
    Ok(reply)
}

/// Answer a ringing call.
pub fn answer(o: &mut OffsiteResponse, id: u64, t: f64) -> Result<String, crate::error::Refused> {
    let c = o.calls.iter_mut().find(|c| c.id == id).ok_or("no such call")?;
    if !c.incoming || c.answered.is_some() {
        return Err("not ringing".into());
    }
    if c.missed {
        return Err("the caller has hung up".into());
    }
    c.answered = Some(t);
    c.reply = "status given".into();
    Ok(format!("{}: {}", c.agency.label(), c.text))
}

fn asked(o: &OffsiteResponse, tag: &str) -> bool {
    o.calls.iter().any(|c| c.incoming && c.text.starts_with(tag))
}

/// Calls from outside, as the situation develops.
pub fn incoming(o: &mut OffsiteResponse, inp: &Inputs) {
    let t = inp.t;
    for c in &mut o.calls {
        if c.incoming && c.answered.is_none() && !c.missed && t - c.t > RING_MIN * 60.0 {
            c.missed = true;
        }
    }
    let k = o.known_class();
    let since = |o: &OffsiteResponse, cls: usize| o.known[cls].map_or(f64::INFINITY, |tk| t - tk);
    if k >= 1 && since(o, 1) > 300.0 && !asked(o, "Residents") {
        add(o, Agency::CityOffice, CallKind::Query, true, t, "Residents near the site are calling about the sirens. What should we tell them?".into());
    }
    if k >= 1 && since(o, 1) > 3600.0 && !asked(o, "Follow-up") {
        add(o, Agency::Regulator, CallKind::Query, true, t, "Follow-up report due: plant status, release, prognosis.".into());
    }
    if k >= 2 && since(o, 2) > 1200.0 && !asked(o, "Prognosis") {
        add(o, Agency::Prefecture, CallKind::Query, true, t, "Prognosis please: will the UPZ need to evacuate?".into());
    }
    if k >= 2 {
        let n = o.calls.iter().filter(|c| c.incoming && c.agency == Agency::Press).count() as f64;
        if since(o, 2) > 1800.0 + n * 7200.0 {
            add(o, Agency::Press, CallKind::Query, true, t, "Press: is there a release? Is it safe to stay on the island?".into());
        }
    }
    let ferries_stopped = inp.wave_m > 4.0 || inp.typhoon || inp.tsunami.is_some();
    if ferries_stopped && !asked(o, "All sailings") && k >= 1 {
        add(o, Agency::Ferry, CallKind::Query, true, t, "All sailings are suspended: sea state or tsunami warning.".into());
    }
    if let Some(ta) = o.iodine_upz_at
        && t >= ta
        && !o.iodine_upz_done
    {
        o.iodine_upz_done = true;
        let mut n = 0;
        for c in o.communities.iter_mut().filter(|c| c.zone == Zone::Upz) {
            if c.iodine == Iodine::None {
                c.iodine = if c.action.leaving() { Iodine::Taken } else { Iodine::Distributed };
                n += 1;
            }
        }
        o.log.add(t, Severity::Info, "OFFSITE", format!("stable iodine distributed in the UPZ ({n} communities)"));
    }
}
