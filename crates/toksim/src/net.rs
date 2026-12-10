//! Multi-workstation operation over TCP.
//!
//! One machine runs the site (a workstation with `--host`, or `toksim server`);
//! other workstations join it.  Every station sees the whole site; commands are
//! executed on the host with the identity (name, role, desk) of the station that
//! issued them, so the desks can restrict what each operator may do.
//!
//! Framing: one byte kind, four bytes big-endian length, payload.
//!   kind 0  JSON message (`ClientMsg` / `ServerMsg`)
//!   kind 1  site state (JSON, logs trimmed), about five per second
//!   kind 2  historian record (1 byte facility + binary trend), on join
//!
//! Intended for a local network.  Traffic is not encrypted; use the session
//! password to keep strangers out and a VPN or SSH tunnel across the internet.
use std::collections::VecDeque;
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use toksim_core::collider::COL_CHANNELS;
use toksim_core::engine::Trend;
use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, Operator, Site, SiteCommand};
use toksim_core::smr::SMR_CHANNELS;

use crate::app::sim::{self, SimControl, SimCtrl};

pub const DEFAULT_PORT: u16 = 47_031;
const PROTOCOL: u32 = 1;
const MAX_FRAME: usize = 64 << 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    pub id: u64,
    pub name: String,
    pub role: Role,
    pub desk: Desk,
    pub addr: String,
    pub host: bool,
    #[serde(default)]
    pub team: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        name: String,
        role: Role,
        desk: Desk,
        password: String,
        protocol: u32,
        version: String,
        #[serde(default)]
        team: String,
    },
    Cmd {
        id: u64,
        cmd: SiteCommand,
    },
    Sim {
        id: u64,
        ctl: SimControl,
    },
    Bye,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ServerMsg {
    Welcome { id: u64, site: String, version: String },
    Refused(String),
    Result { id: u64, ok: bool, text: String },
    Roster(Vec<Peer>),
    Sim(SimCtrl),
}

fn write_frame(w: &mut impl Write, kind: u8, payload: &[u8]) -> std::io::Result<()> {
    w.write_all(&[kind])?;
    w.write_all(&(payload.len() as u32).to_be_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

fn read_frame(r: &mut impl Read) -> std::io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 5];
    r.read_exact(&mut h)?;
    let n = u32::from_be_bytes([h[1], h[2], h[3], h[4]]) as usize;
    if n > MAX_FRAME {
        return Err(std::io::Error::other("frame too large"));
    }
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)?;
    Ok((h[0], b))
}

fn send_json<T: Serialize>(w: &mut impl Write, m: &T) -> std::io::Result<()> {
    write_frame(w, 0, &serde_json::to_vec(m).map_err(std::io::Error::other)?)
}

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

// =================================================================== server
struct Shared {
    site: Arc<Mutex<Site>>,
    ctrl: Arc<Mutex<SimCtrl>>,
    password: String,
    roster: Mutex<Vec<Peer>>,
    state: RwLock<(u64, Arc<Vec<u8>>)>,
    next_id: AtomicU64,
    quit: AtomicBool,
    log: Mutex<VecDeque<String>>,
}

impl Shared {
    fn note(&self, s: String) {
        let mut l = self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        l.push_back(s);
        while l.len() > 200 {
            l.pop_front();
        }
    }
}

pub struct Server {
    shared: Arc<Shared>,
    pub addr: SocketAddr,
}

impl Server {
    /// Start serving the site on `bind` (e.g. "0.0.0.0:47031").
    pub fn start(site: Arc<Mutex<Site>>, ctrl: Arc<Mutex<SimCtrl>>, bind: &str, password: &str, host: Option<Operator>) -> Result<Server, String> {
        let listener = TcpListener::bind(bind).map_err(|e| format!("cannot listen on {bind}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            site,
            ctrl,
            password: password.to_string(),
            roster: Mutex::new(Vec::new()),
            state: RwLock::new((0, Arc::new(Vec::new()))),
            next_id: AtomicU64::new(1),
            quit: AtomicBool::new(false),
            log: Mutex::new(VecDeque::new()),
        });
        if let Some(h) = host {
            shared.roster.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Peer {
                id: 0,
                name: h.name,
                role: h.role,
                desk: h.desk,
                addr: "local".into(),
                host: true,
                team: h.team,
            });
        }
        // publisher: one serialisation shared by all clients
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("toksim-publish".into())
            .spawn(move || {
                let mut seq = 0u64;
                while !sh.quit.load(Ordering::Relaxed) {
                    let has_clients = sh.roster.lock().is_ok_and(|r| r.iter().any(|p| !p.host));
                    if has_clients {
                        let bytes = {
                            let mut s = sh.site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                            wire_state(&mut s)
                        };
                        seq += 1;
                        *sh.state.write().unwrap_or_else(std::sync::PoisonError::into_inner) = (seq, Arc::new(bytes));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            })
            .map_err(|e| e.to_string())?;
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("toksim-accept".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if sh.quit.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(stream) = conn {
                        let sh2 = sh.clone();
                        let _ = std::thread::Builder::new().name("toksim-client".into()).spawn(move || serve_client(sh2, stream));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        shared.note(format!("serving the site on {addr}"));
        Ok(Server { shared, addr })
    }

    pub fn roster(&self) -> Vec<Peer> {
        self.shared.roster.lock().map(|r| r.clone()).unwrap_or_default()
    }

    pub fn update_host(&self, op: &Operator) {
        if let Ok(mut r) = self.shared.roster.lock()
            && let Some(h) = r.iter_mut().find(|p| p.host)
        {
            h.name.clone_from(&op.name);
            h.role = op.role;
            h.desk = op.desk;
            h.team.clone_from(&op.team);
        }
    }

    pub fn drain_log(&self) -> Vec<String> {
        self.shared.log.lock().map(|mut l| l.drain(..).collect()).unwrap_or_default()
    }

    pub fn stop(&self) {
        self.shared.quit.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.addr);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve_client(sh: Arc<Shared>, stream: TcpStream) {
    let addr = stream.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let _ = stream.set_nodelay(true);
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut writer = BufWriter::new(stream);
    // handshake
    let _ = writer.get_ref().set_read_timeout(Some(Duration::from_secs(10)));
    let hello = match read_frame(&mut reader) {
        Ok((0, b)) => serde_json::from_slice::<ClientMsg>(&b).ok(),
        _ => None,
    };
    let Some(ClientMsg::Hello { name, role, desk, password, protocol, version, team }) = hello else {
        let _ = send_json(&mut writer, &ServerMsg::Refused("expected a hello".into()));
        return;
    };
    if protocol != PROTOCOL {
        let _ = send_json(&mut writer, &ServerMsg::Refused(format!("protocol {protocol} not supported (server {PROTOCOL}, version {})", toksim_core::VERSION)));
        return;
    }
    if !sh.password.is_empty() && password != sh.password {
        let _ = send_json(&mut writer, &ServerMsg::Refused("wrong session password".into()));
        sh.note(format!("refused {addr}: wrong password"));
        return;
    }
    let _ = writer.get_ref().set_read_timeout(None);
    let id = sh.next_id.fetch_add(1, Ordering::Relaxed);
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    let team: String = team.chars().filter(|c| !c.is_control()).take(16).collect();
    let op = Operator { name: if name.is_empty() { format!("station{id}") } else { name }, role, desk, team };
    let site_name = { sh.site.lock().map(|s| s.tok.cfg.machine.name.clone()).unwrap_or_default() };
    if send_json(&mut writer, &ServerMsg::Welcome { id, site: site_name, version: toksim_core::VERSION.into() }).is_err() {
        return;
    }
    // history for the new station
    {
        let s = sh.site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let parts: [(u8, Vec<u8>); 3] = [
            (0, s.tok.trend.to_bytes(20_000)),
            (1, s.col.trend.as_ref().map(|t| t.to_bytes(20_000)).unwrap_or_default()),
            (2, s.smr.trend.as_ref().map(|t| t.to_bytes(20_000)).unwrap_or_default()),
        ];
        drop(s);
        for (k, b) in parts {
            let mut p = vec![k];
            p.extend_from_slice(&b);
            if write_frame(&mut writer, 2, &p).is_err() {
                return;
            }
        }
    }
    sh.roster.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Peer {
        id,
        name: op.name.clone(),
        role,
        desk,
        addr: addr.clone(),
        host: false,
        team: op.team.clone(),
    });
    sh.note(format!("{} joined as {} ({}) from {addr}", op.name, desk.label(), role.label()));
    announce(&sh, &format!("{} joined at the {}", op.name, desk.label()));
    let _ = version;

    // writer thread: state frames, roster, simulator status and replies
    let (tx, rx): (Sender<ServerMsg>, Receiver<ServerMsg>) = channel();
    let alive = Arc::new(AtomicBool::new(true));
    let (sh_w, alive_w) = (sh.clone(), alive.clone());
    let wthread = std::thread::spawn(move || {
        let mut last_seq = 0;
        let mut last_meta = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
        while alive_w.load(Ordering::Relaxed) && !sh_w.quit.load(Ordering::Relaxed) {
            let (seq, bytes) = sh_w.state.read().map_or((0, Arc::new(Vec::new())), |g| (g.0, g.1.clone()));
            if seq != last_seq && !bytes.is_empty() {
                last_seq = seq;
                if write_frame(&mut writer, 1, &bytes).is_err() {
                    break;
                }
            }
            while let Ok(m) = rx.try_recv() {
                if send_json(&mut writer, &m).is_err() {
                    alive_w.store(false, Ordering::Relaxed);
                }
            }
            if last_meta.elapsed() > Duration::from_secs(1) {
                last_meta = Instant::now();
                let roster = sh_w.roster.lock().map(|r| r.clone()).unwrap_or_default();
                let ctrl = sh_w.ctrl.lock().map(|c| c.clone()).unwrap_or_default();
                if send_json(&mut writer, &ServerMsg::Roster(roster)).is_err() || send_json(&mut writer, &ServerMsg::Sim(ctrl)).is_err() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        alive_w.store(false, Ordering::Relaxed);
    });

    // reader loop: commands
    while alive.load(Ordering::Relaxed) {
        let msg = match read_frame(&mut reader) {
            Ok((0, b)) => serde_json::from_slice::<ClientMsg>(&b).ok(),
            Ok(_) => None,
            Err(_) => break,
        };
        match msg {
            Some(ClientMsg::Cmd { id: cid, cmd }) => {
                let r = {
                    let mut s = sh.site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    s.command(cmd, &op)
                };
                let (ok, text) = match r {
                    Ok(t) => (true, t),
                    Err(e) => (false, e.0),
                };
                let _ = tx.send(ServerMsg::Result { id: cid, ok, text });
            }
            Some(ClientMsg::Sim { id: cid, ctl }) => {
                let r = if op.role == Role::Instructor {
                    sim::apply(&sh.site, &sh.ctrl, ctl)
                } else {
                    Err("simulator controls require the INSTRUCTOR role".into())
                };
                let (ok, text) = match r {
                    Ok(t) => (true, t),
                    Err(e) => (false, e),
                };
                let _ = tx.send(ServerMsg::Result { id: cid, ok, text });
            }
            Some(ClientMsg::Bye) => break,
            Some(ClientMsg::Hello { .. }) | None => {}
        }
    }
    alive.store(false, Ordering::Relaxed);
    let _ = wthread.join();
    sh.roster.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|p| p.id != id);
    sh.note(format!("{} left", op.name));
    announce(&sh, &format!("{} left the {}", op.name, desk.label()));
}

fn announce(sh: &Shared, text: &str) {
    let mut s = sh.site.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let t = s.t();
    s.comms.chat_serial += 1;
    let id = s.comms.chat_serial;
    s.comms.chat.push_back(toksim_core::site::ChatMsg {
        id,
        t,
        from: "SYSTEM".into(),
        desk: Desk::Supervisor,
        to: None,
        team: None,
        from_team: String::new(),
        text: text.into(),
    });
}

// =================================================================== client
pub struct Client {
    pub mirror: Arc<Mutex<Site>>,
    tx: Sender<ClientMsg>,
    notices: Arc<Mutex<VecDeque<(String, bool)>>>,
    roster: Arc<Mutex<Vec<Peer>>>,
    sim: Arc<Mutex<SimCtrl>>,
    connected: Arc<AtomicBool>,
    pub server: String,
    pub id: u64,
    next: AtomicU64,
    last_state: Arc<Mutex<Instant>>,
}

impl Client {
    /// Connect and download the site.  Blocks until the first state arrives.
    pub fn connect(server: &str, op: &Operator, password: &str) -> Result<Client, String> {
        let addr = if server.contains(':') { server.to_string() } else { format!("{server}:{DEFAULT_PORT}") };
        let sa = addr.to_socket_addrs().map_err(|e| format!("{addr}: {e}"))?.next().ok_or_else(|| format!("{addr}: no address"))?;
        let stream = TcpStream::connect_timeout(&sa, Duration::from_secs(8)).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        let _ = stream.set_nodelay(true);
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut writer = BufWriter::new(stream);
        send_json(
            &mut writer,
            &ClientMsg::Hello {
                name: op.name.clone(),
                role: op.role,
                desk: op.desk,
                password: password.into(),
                protocol: PROTOCOL,
                version: toksim_core::VERSION.into(),
                team: op.team.clone(),
            },
        )
        .map_err(|e| e.to_string())?;
        let id = match read_frame(&mut reader).map_err(|e| format!("connection closed: {e}"))? {
            (0, b) => match serde_json::from_slice::<ServerMsg>(&b).map_err(|e| e.to_string())? {
                ServerMsg::Welcome { id, .. } => id,
                ServerMsg::Refused(why) => return Err(format!("refused by {addr}: {why}")),
                _ => return Err("unexpected reply".into()),
            },
            _ => return Err("unexpected reply".into()),
        };
        // history, then the first state
        let mut trends: [Option<Trend>; 3] = [None, None, None];
        let first: Site = loop {
            let (k, b) = read_frame(&mut reader).map_err(|e| format!("connection lost: {e}"))?;
            match k {
                2 if !b.is_empty() => {
                    let nch = [toksim_core::engine::snapshot::NCH, COL_CHANNELS.len(), SMR_CHANNELS.len()];
                    let f = b[0] as usize;
                    if f < 3 {
                        trends[f] = Trend::from_bytes(&b[1..], nch[f]).ok();
                    }
                }
                1 => break decode_state(&b)?,
                _ => {}
            }
        };
        let mut first = first;
        let [t0, t1, t2] = trends;
        if let Some(t) = t0 {
            first.tok.trend = t;
        }
        if t1.is_some() {
            first.col.trend = t1;
        }
        if t2.is_some() {
            first.smr.trend = t2;
        }
        let mirror = Arc::new(Mutex::new(first));
        let notices = Arc::new(Mutex::new(VecDeque::new()));
        let roster = Arc::new(Mutex::new(Vec::new()));
        let sim = Arc::new(Mutex::new(SimCtrl::default()));
        let connected = Arc::new(AtomicBool::new(true));
        let last_state = Arc::new(Mutex::new(Instant::now()));
        let (m2, n2, r2, s2, c2, l2) = (mirror.clone(), notices.clone(), roster.clone(), sim.clone(), connected.clone(), last_state.clone());
        std::thread::Builder::new()
            .name("toksim-net-rx".into())
            .spawn(move || {
                while let Ok((k, b)) = read_frame(&mut reader) {
                    match k {
                        1 => {
                            if let Ok(new) = decode_state(&b) {
                                let mut m = m2.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                                merge_mirror(&mut m, new);
                                *l2.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
                            }
                        }
                        0 => match serde_json::from_slice::<ServerMsg>(&b) {
                            Ok(ServerMsg::Result { ok, text, .. }) => {
                                if !text.is_empty() || !ok {
                                    n2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back((text, !ok));
                                }
                            }
                            Ok(ServerMsg::Roster(r)) => *r2.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = r,
                            Ok(ServerMsg::Sim(c)) => *s2.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = c,
                            Ok(ServerMsg::Refused(why)) => {
                                n2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back((why, true));
                                break;
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
                c2.store(false, Ordering::Relaxed);
            })
            .map_err(|e| e.to_string())?;
        let (tx, rx) = channel::<ClientMsg>();
        let c3 = connected.clone();
        std::thread::Builder::new()
            .name("toksim-net-tx".into())
            .spawn(move || {
                while let Ok(m) = rx.recv() {
                    if send_json(&mut writer, &m).is_err() {
                        break;
                    }
                }
                c3.store(false, Ordering::Relaxed);
            })
            .map_err(|e| e.to_string())?;
        Ok(Client { mirror, tx, notices, roster, sim, connected, server: addr, id, next: AtomicU64::new(1), last_state })
    }

    pub fn send(&self, cmd: SiteCommand) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(ClientMsg::Cmd { id, cmd });
    }

    pub fn sim_control(&self, ctl: SimControl) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(ClientMsg::Sim { id, ctl });
    }

    pub fn notices(&self) -> Vec<(String, bool)> {
        self.notices.lock().map(|mut n| n.drain(..).collect()).unwrap_or_default()
    }

    pub fn roster(&self) -> Vec<Peer> {
        self.roster.lock().map(|r| r.clone()).unwrap_or_default()
    }

    pub fn sim(&self) -> SimCtrl {
        self.sim.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Seconds since the last state frame.
    pub fn staleness(&self) -> f64 {
        self.last_state.lock().map_or(0.0, |t| t.elapsed().as_secs_f64())
    }

    pub fn bye(&self) {
        let _ = self.tx.send(ClientMsg::Bye);
    }
}

fn decode_state(b: &[u8]) -> Result<Site, String> {
    let mut s: Site = serde_json::from_slice(b).map_err(|e| format!("bad site state: {e}"))?;
    s.tok.post_load();
    s.col.post_load();
    s.smr.post_load();
    s.u.alarms.defs = toksim_core::site::uview::util_alarms();
    Ok(s)
}

/// Replace the mirror with a new state, keeping (and extending) the local trends.
fn merge_mirror(m: &mut Site, mut new: Site) {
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
    use toksim_core::smr::SmrCommand;

    fn wait(cond: impl Fn() -> bool, secs: f64) -> bool {
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < secs {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn two_stations_share_the_site() {
        let mut cfg = toksim_core::config::resolve("compact-hts").unwrap();
        cfg.pulse.flattop = 5.0;
        let site = Site::new(toksim_core::engine::Engine::new(cfg, 1, false), 1);
        let sim = crate::app::sim::Sim::start(site).unwrap();
        let server = Server::start(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "pw", None).unwrap();
        let addr = server.addr.to_string();
        // wrong password
        let bad = Operator { name: "x".into(), role: Role::Operator, desk: Desk::Smr, team: String::new() };
        assert!(Client::connect(&addr, &bad, "nope").is_err());
        let smr_op = Operator { name: "alice".into(), role: Role::Operator, desk: Desk::Smr, team: String::new() };
        let exp_op = Operator { name: "bob".into(), role: Role::Operator, desk: Desk::Experiments, team: String::new() };
        let a = Client::connect(&addr, &smr_op, "pw").unwrap();
        let b = Client::connect(&addr, &exp_op, "pw").unwrap();
        assert!(wait(|| a.roster().len() == 2, 5.0), "roster {:?}", a.roster());
        // the SMR desk may trip the reactor, the experiment desk may not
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
}
