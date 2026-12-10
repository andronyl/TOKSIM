//! Multi-workstation operation over TCP.
//!
//! One machine runs the site (a workstation with `--host`, or `toksim server`);
//! other workstations join it. Every station sees the whole site; commands are
//! executed on the host with the identity (name, role, desk) of the station that
//! issued them, so the desks can restrict what each operator may do.
//!
//! The wire format, handshake and limits are in [`proto`]. A client that loses
//! its connection reconnects by itself and is brought back in step with a full
//! state and history.
mod client;
pub mod proto;
mod server;

use std::collections::VecDeque;

use toksim_core::collider::COL_CHANNELS;
use toksim_core::engine::Trend;
use toksim_core::site::Site;
use toksim_core::smr::SMR_CHANNELS;

pub use client::Client;
pub use proto::Peer;
pub use server::{Server, ServerLimits};

/// Default TCP port.
pub const DEFAULT_PORT: u16 = 47_031;

/// Site state for the wire: event logs and audit trails trimmed to their tails.
pub fn wire_state(s: &mut Site) -> Vec<u8> {
    fn trim<T>(v: &mut VecDeque<T>, keep: usize) -> VecDeque<T> {
        let n = v.len().saturating_sub(keep);
        let head: VecDeque<T> = v.drain(..n).collect();
        head
    }
    let h1 = trim(&mut s.tok.log.entries, 400);
    let h2 = trim(&mut s.col.log.entries, 400);
    let h3 = trim(&mut s.smr.log.entries, 400);
    let h4 = trim(&mut s.u.log.entries, 400);
    let a1: Vec<_> = s.tok.info.audit.drain(..s.tok.info.audit.len().saturating_sub(200)).collect();
    let bytes = serde_json::to_vec(&*s).unwrap_or_default();
    // restore
    for (head, log) in [(h1, &mut s.tok.log.entries), (h2, &mut s.col.log.entries), (h3, &mut s.smr.log.entries), (h4, &mut s.u.log.entries)] {
        let tail = std::mem::take(log);
        *log = head;
        log.extend(tail);
    }
    let tail = std::mem::take(&mut s.tok.info.audit);
    s.tok.info.audit = a1;
    s.tok.info.audit.extend(tail);
    bytes
}

pub(crate) fn decode_state(b: &[u8]) -> Result<Site, String> {
    let mut s: Site = serde_json::from_slice(b).map_err(|e| format!("bad site state: {e}"))?;
    s.tok.post_load();
    s.col.post_load();
    s.smr.post_load();
    s.u.alarms.defs = toksim_core::site::uview::util_alarms();
    Ok(s)
}

/// Replace the mirror with a new state, keeping (and extending) the local trends.
pub(crate) fn merge_mirror(m: &mut Site, mut new: Site) {
    let mut tok_tr = std::mem::take(&mut m.tok.trend);
    let mut col_tr = m.col.trend.take();
    let mut smr_tr = m.smr.trend.take();
    let mut u_tr = m.u.trend.take();
    if new.tok.t < m.tok.t - 1.0 {
        // site replaced on the host (IC load, reset): start new trends
        tok_tr = Trend::default();
        col_tr = None;
        smr_tr = None;
        u_tr = None;
    }
    let mut u_tr = u_tr.unwrap_or_else(|| Trend::with_channels(48_000, toksim_core::site::uview::UTIL_CHANNELS.len()));
    if u_tr.t.last().is_none_or(|&t| new.tok.t > t) {
        u_tr.append_row(new.tok.t, &toksim_core::site::uview::snapshot_row(&new.u.v));
    }
    if tok_tr.t.last().is_none_or(|&t| new.tok.t > t) {
        tok_tr.append(new.tok.t, &new.tok.v);
    }
    let col_tr = col_tr.unwrap_or_else(|| Trend::with_channels(48_000, COL_CHANNELS.len()));
    let smr_tr = smr_tr.unwrap_or_else(|| Trend::with_channels(48_000, SMR_CHANNELS.len()));
    let mut col_tr = col_tr;
    let mut smr_tr = smr_tr;
    if col_tr.t.last().is_none_or(|&t| new.col.t > t) {
        let row: Vec<f64> = COL_CHANNELS.iter().map(|c| (c.2)(&new.col.v)).collect();
        col_tr.append_row(new.col.t, &row);
    }
    if smr_tr.t.last().is_none_or(|&t| new.smr.t > t) {
        let row: Vec<f64> = SMR_CHANNELS.iter().map(|c| (c.2)(&new.smr.v)).collect();
        smr_tr.append_row(new.smr.t, &row);
    }
    new.tok.trend = tok_tr;
    new.col.trend = Some(col_tr);
    new.smr.trend = Some(smr_tr);
    new.u.trend = Some(u_tr);
    *m = new;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sim::{Sim, SimControl};
    use std::io::{BufReader, BufWriter};
    use std::net::TcpStream;
    use std::time::{Duration, Instant};
    use toksim_core::engine::info::Role;
    use toksim_core::site::{Desk, Operator, SiteCommand};
    use toksim_core::smr::SmrCommand;

    pub(super) fn wait(cond: impl Fn() -> bool, secs: f64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    pub(super) fn site() -> Site {
        let mut cfg = toksim_core::config::resolve("compact-hts").unwrap();
        cfg.pulse.flattop = 5.0;
        Site::new(toksim_core::engine::Engine::new(cfg, 1, false), 1)
    }

    pub(super) fn op(name: &str, desk: Desk) -> Operator {
        Operator { name: name.into(), role: Role::Operator, desk, team: String::new() }
    }

    #[test]
    fn two_stations_share_the_site() {
        let sim = Sim::start(site()).unwrap();
        let server = Server::start(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "pw", None).unwrap();
        let addr = server.addr.to_string();
        // wrong password
        assert!(Client::connect(&addr, &op("x", Desk::Smr), "nope").is_err());
        let a = Client::connect(&addr, &op("alice", Desk::Smr), "pw").unwrap();
        let b = Client::connect(&addr, &op("bob", Desk::Experiments), "pw").unwrap();
        assert!(wait(|| a.roster().len() == 2, 5.0), "roster {:?}", a.roster());
        // the SBR-1 desk may trip the reactor, the experiment desk may not
        b.send(SiteCommand::Smr(SmrCommand::ManualScram));
        assert!(wait(|| b.notices().iter().any(|(m, err)| *err && m.contains("not available")), 5.0));
        a.send(SiteCommand::Smr(SmrCommand::ManualScram));
        assert!(wait(|| sim.lock().smr.tripped, 5.0));
        // the mirror on the other station follows
        assert!(wait(|| b.mirror.lock().unwrap().smr.tripped, 5.0));
        b.send(SiteCommand::Chat { to: None, text: "detectors in standby".into(), team: None });
        assert!(wait(|| a.mirror.lock().unwrap().comms.chat.iter().any(|m| m.text == "detectors in standby" && m.from == "bob"), 5.0));
        // simulator controls need the instructor role
        a.sim_control(SimControl::Freeze(true));
        assert!(wait(|| a.notices().iter().any(|(m, err)| *err && m.contains("INSTRUCTOR")), 5.0));
        // trends build up on the mirror
        assert!(wait(|| a.mirror.lock().unwrap().smr.trend.as_ref().is_some_and(|t| t.len() > 3), 5.0));
        a.bye();
        assert!(wait(|| server.roster().len() == 1, 5.0));
        server.stop();
    }

    #[test]
    fn repeated_wrong_passwords_lock_the_address_out() {
        let sim = Sim::start(site()).unwrap();
        let limits = ServerLimits { max_failures: 3, ..ServerLimits::default() };
        let server = Server::start_with(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "pw", None, limits).unwrap();
        let addr = server.addr.to_string();
        for _ in 0..3 {
            let e = Client::connect(&addr, &op("x", Desk::Smr), "guess").err().unwrap();
            assert!(e.contains("wrong session password"), "{e}");
        }
        // now even the right password is refused for a while
        let e = Client::connect(&addr, &op("x", Desk::Smr), "pw").err().unwrap();
        assert!(e.contains("too many failed logins"), "{e}");
    }

    #[test]
    fn the_site_refuses_stations_beyond_its_limit() {
        let sim = Sim::start(site()).unwrap();
        let limits = ServerLimits { max_clients: 2, ..ServerLimits::default() };
        let server = Server::start_with(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "", None, limits).unwrap();
        let addr = server.addr.to_string();
        let _a = Client::connect(&addr, &op("a", Desk::Smr), "").unwrap();
        let _b = Client::connect(&addr, &op("b", Desk::Smr), "").unwrap();
        let e = Client::connect(&addr, &op("c", Desk::Smr), "").err().unwrap();
        assert!(e.contains("full"), "{e}");
    }

    #[test]
    fn command_floods_are_throttled() {
        let sim = Sim::start(site()).unwrap();
        let limits = ServerLimits { cmd_rate: 5.0, cmd_burst: 5.0, ..ServerLimits::default() };
        let server = Server::start_with(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "", None, limits).unwrap();
        let a = Client::connect(&server.addr.to_string(), &op("a", Desk::Supervisor), "").unwrap();
        for _ in 0..40 {
            a.send(SiteCommand::Chat { to: None, text: "spam".into(), team: None });
        }
        assert!(wait(|| a.notices().iter().any(|(m, err)| *err && m.contains("slow down")), 5.0));
        let n = sim.lock().comms.chat.iter().filter(|m| m.text == "spam").count();
        assert!(n < 15, "{n} chat messages got through");
    }

    #[test]
    fn oversized_and_garbage_frames_close_the_connection() {
        let sim = Sim::start(site()).unwrap();
        let server = Server::start(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "", None).unwrap();
        let s = TcpStream::connect(server.addr).unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut w = BufWriter::new(s);
        let (k, _) = proto::read_frame(&mut r, proto::server_limit).unwrap();
        assert_eq!(k, proto::kind::JSON);
        // announce a 100 MB frame: the server must hang up without reading it
        proto::write_frame(&mut w, proto::kind::JSON, &[]).unwrap();
        use std::io::Write;
        w.write_all(&[0, 0x06, 0, 0, 0]).unwrap();
        w.flush().unwrap();
        let mut rest = Vec::new();
        let _ = std::io::Read::read_to_end(&mut r, &mut rest);
        assert!(wait(|| server.clients() == 0, 5.0));
    }

    #[test]
    fn a_station_reconnects_and_resyncs_after_the_host_restarts() {
        let sim = Sim::start(site()).unwrap();
        let server = Server::start(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "pw", None).unwrap();
        let addr = server.addr;
        let a = Client::connect(&addr.to_string(), &op("alice", Desk::Smr), "pw").unwrap();
        assert!(wait(|| a.connected(), 2.0));
        drop(server);
        assert!(wait(|| !a.connected(), 10.0), "the station did not notice the host going away");
        a.send(SiteCommand::Smr(SmrCommand::ManualScram));
        assert!(a.notices().iter().any(|(m, err)| *err && m.contains("not connected")));
        // the host comes back on the same port, with the plant moved on
        sim.lock().command(SiteCommand::Smr(SmrCommand::ManualScram), &op("host", Desk::Smr)).unwrap();
        let server = Server::start(sim.site.clone(), sim.ctrl.clone(), &addr.to_string(), "pw", None).unwrap();
        assert!(wait(|| a.connected() && a.reconnects() == 1, 20.0), "no reconnect");
        assert!(wait(|| a.mirror.lock().unwrap().smr.tripped, 5.0), "mirror not resynchronised");
        assert!(wait(|| server.roster().iter().any(|p| p.name == "alice"), 5.0));
    }
}
