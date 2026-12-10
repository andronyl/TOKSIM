//! The hosting side: accepts stations, runs their commands on the site and
//! publishes the site state.
use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, BufWriter};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, Operator, Site};

use super::proto::{self, ClientMsg, Peer, RateLimit, ServerMsg, kind};
use super::wire_state;
use crate::app::sim::{self, SimCtrl};

/// Limits a server enforces on its clients.
#[derive(Clone, Debug)]
pub struct ServerLimits {
    /// Most stations connected at once.
    pub max_clients: usize,
    /// Failed logins from one address before it is refused for `lockout`.
    pub max_failures: u32,
    /// How long an address is refused after too many failed logins.
    pub lockout: Duration,
    /// Commands per second per station.
    pub cmd_rate: f64,
    /// Command burst per station.
    pub cmd_burst: f64,
    /// A station silent for longer than this is disconnected.
    pub idle_timeout: Duration,
}

impl Default for ServerLimits {
    fn default() -> Self {
        ServerLimits {
            max_clients: 32,
            max_failures: 5,
            lockout: Duration::from_mins(1),
            cmd_rate: 20.0,
            cmd_burst: 40.0,
            idle_timeout: Duration::from_secs(30),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Shared {
    site: Arc<Mutex<Site>>,
    ctrl: Arc<Mutex<SimCtrl>>,
    password: String,
    limits: ServerLimits,
    roster: Mutex<Vec<Peer>>,
    state: RwLock<(u64, Arc<Vec<u8>>)>,
    next_id: AtomicU64,
    quit: AtomicBool,
    log: Mutex<VecDeque<String>>,
    failures: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    clients: AtomicU64,
}

impl Shared {
    fn note(&self, s: String) {
        let mut l = lock(&self.log);
        l.push_back(s);
        while l.len() > 200 {
            l.pop_front();
        }
    }

    fn locked_out(&self, ip: IpAddr) -> bool {
        let f = lock(&self.failures);
        f.get(&ip).is_some_and(|(n, t)| *n >= self.limits.max_failures && t.elapsed() < self.limits.lockout)
    }

    fn failed(&self, ip: IpAddr) {
        let mut f = lock(&self.failures);
        let e = f.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= self.limits.lockout {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        e.1 = Instant::now();
    }
}

/// A running server.
pub struct Server {
    shared: Arc<Shared>,
    /// The address it listens on.
    pub addr: SocketAddr,
}

impl Server {
    /// Start serving the site on `bind` (e.g. "0.0.0.0:47031") with the default limits.
    pub fn start(site: Arc<Mutex<Site>>, ctrl: Arc<Mutex<SimCtrl>>, bind: &str, password: &str, host: Option<Operator>) -> Result<Server, String> {
        Self::start_with(site, ctrl, bind, password, host, ServerLimits::default())
    }

    /// Start serving with explicit limits.
    pub fn start_with(
        site: Arc<Mutex<Site>>,
        ctrl: Arc<Mutex<SimCtrl>>,
        bind: &str,
        password: &str,
        host: Option<Operator>,
        limits: ServerLimits,
    ) -> Result<Server, String> {
        let listener = TcpListener::bind(bind).map_err(|e| format!("cannot listen on {bind}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            site,
            ctrl,
            password: password.to_string(),
            limits,
            roster: Mutex::new(Vec::new()),
            state: RwLock::new((0, Arc::new(Vec::new()))),
            next_id: AtomicU64::new(1),
            quit: AtomicBool::new(false),
            log: Mutex::new(VecDeque::new()),
            failures: Mutex::new(HashMap::new()),
            clients: AtomicU64::new(0),
        });
        if let Some(h) = host {
            lock(&shared.roster).push(Peer { id: 0, name: h.name, role: h.role, desk: h.desk, addr: "local".into(), host: true, team: h.team });
        }
        // publisher: one serialisation shared by all clients
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("toksim-publish".into())
            .spawn(move || {
                let mut seq = 0u64;
                while !sh.quit.load(Ordering::Relaxed) {
                    if sh.clients.load(Ordering::Relaxed) > 0 {
                        let bytes = wire_state(&mut lock(&sh.site));
                        seq += 1;
                        *sh.state.write().unwrap_or_else(PoisonError::into_inner) = (seq, Arc::new(bytes));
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
                        let _ = std::thread::Builder::new().name("toksim-client".into()).spawn(move || serve_client(&sh2, stream));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        shared.note(format!("serving the site on {addr}"));
        tracing::info!(%addr, "serving the site");
        Ok(Server { shared, addr })
    }

    /// Who is connected.
    pub fn roster(&self) -> Vec<Peer> {
        lock(&self.shared.roster).clone()
    }

    /// Update the hosting station's entry.
    pub fn update_host(&self, op: &Operator) {
        if let Some(h) = lock(&self.shared.roster).iter_mut().find(|p| p.host) {
            h.name.clone_from(&op.name);
            h.role = op.role;
            h.desk = op.desk;
            h.team.clone_from(&op.team);
        }
    }

    /// Server notices since the last call.
    pub fn drain_log(&self) -> Vec<String> {
        lock(&self.shared.log).drain(..).collect()
    }

    /// Number of connected stations (not counting the host).
    pub fn clients(&self) -> u64 {
        self.shared.clients.load(Ordering::Relaxed)
    }

    /// Stop accepting and disconnect every station.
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

struct ClientGuard<'a>(&'a Shared);

impl Drop for ClientGuard<'_> {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Handshake: challenge, hello, proof. Returns the station's identity.
fn handshake(sh: &Shared, reader: &mut BufReader<TcpStream>, writer: &mut BufWriter<TcpStream>, ip: IpAddr, addr: &str) -> Option<(u64, Operator, u32)> {
    let refuse = |w: &mut BufWriter<TcpStream>, why: &str| {
        let _ = proto::send_json(w, &ServerMsg::Refused(why.into()));
    };
    if sh.locked_out(ip) {
        refuse(writer, "too many failed logins from this address; wait a minute");
        return None;
    }
    let nonce = proto::nonce();
    let ch = ServerMsg::Challenge {
        nonce: nonce.clone(),
        protocol_min: proto::PROTOCOL_MIN,
        protocol_max: proto::PROTOCOL_MAX,
        version: toksim_core::VERSION.into(),
    };
    proto::send_json(writer, &ch).ok()?;
    let hello = match proto::read_frame(reader, proto::client_limit) {
        Ok((kind::JSON, b)) => proto::decode_client(&b).ok(),
        _ => None,
    };
    let Some(ClientMsg::Hello { name, role, desk, team, proof, protocol_min, protocol_max, version, resume }) = hello else {
        refuse(writer, "expected a hello");
        return None;
    };
    let Some(protocol) = proto::negotiate(protocol_min, protocol_max) else {
        refuse(
            writer,
            &format!(
                "protocol {protocol_min}-{protocol_max} not supported (server speaks {}-{}, TOKSIM {})",
                proto::PROTOCOL_MIN,
                proto::PROTOCOL_MAX,
                toksim_core::VERSION
            ),
        );
        sh.note(format!("refused {addr}: TOKSIM {version} speaks protocol {protocol_min}-{protocol_max}"));
        return None;
    };
    if !proto::verify(&sh.password, &nonce, &name, &proof) {
        sh.failed(ip);
        refuse(writer, "wrong session password");
        sh.note(format!("refused {addr}: wrong password"));
        tracing::warn!(%addr, "login refused: wrong password");
        return None;
    }
    let in_use = |id: u64| lock(&sh.roster).iter().any(|p| p.id == id);
    let id = match resume {
        Some(r) if r > 0 && r < sh.next_id.load(Ordering::Relaxed) && !in_use(r) => r,
        _ => sh.next_id.fetch_add(1, Ordering::Relaxed),
    };
    let name = proto::clean(&name, 24);
    let team = proto::clean(&team, 16);
    let op = Operator { name: if name.is_empty() { format!("station{id}") } else { name }, role, desk, team };
    Some((id, op, protocol))
}

fn serve_client(sh: &Arc<Shared>, stream: TcpStream) {
    let peer = stream.peer_addr().ok();
    let addr = peer.map(|a| a.to_string()).unwrap_or_default();
    let ip = peer.map_or(IpAddr::from([0, 0, 0, 0]), |a| a.ip());
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut writer = BufWriter::new(stream);
    if sh.clients.fetch_add(1, Ordering::Relaxed) >= sh.limits.max_clients as u64 {
        sh.clients.fetch_sub(1, Ordering::Relaxed);
        let _ = proto::send_json(&mut writer, &ServerMsg::Refused("the site is full".into()));
        return;
    }
    let _guard = ClientGuard(sh);
    let Some((id, op, protocol)) = handshake(sh, &mut reader, &mut writer, ip, &addr) else { return };
    let _ = writer.get_ref().set_read_timeout(Some(sh.limits.idle_timeout));
    let site_name = lock(&sh.site).tok.cfg.machine.name.clone();
    if proto::send_json(&mut writer, &ServerMsg::Welcome { id, site: site_name, version: toksim_core::VERSION.into(), protocol }).is_err() {
        return;
    }
    // full history for the station (also after a reconnect: a resync)
    let parts: [(u8, Vec<u8>); 3] = {
        let s = lock(&sh.site);
        [
            (0, s.tok.trend.to_bytes(20_000)),
            (1, s.col.trend.as_ref().map(|t| t.to_bytes(20_000)).unwrap_or_default()),
            (2, s.smr.trend.as_ref().map(|t| t.to_bytes(20_000)).unwrap_or_default()),
        ]
    };
    for (k, b) in parts {
        let mut p = vec![k];
        p.extend_from_slice(&b);
        if proto::write_frame(&mut writer, kind::HISTORY, &p).is_err() {
            return;
        }
    }
    let (role, desk) = (op.role, op.desk);
    lock(&sh.roster).push(Peer { id, name: op.name.clone(), role, desk, addr: addr.clone(), host: false, team: op.team.clone() });
    sh.note(format!("{} joined as {} ({}) from {addr}", op.name, desk.label(), role.label()));
    tracing::info!(%addr, name = %op.name, desk = desk.label(), role = role.label(), id, "station joined");
    announce(sh, &format!("{} joined at the {}", op.name, desk.label()));

    // writer thread: state frames, roster, simulator status and replies
    let (tx, rx): (Sender<ServerMsg>, Receiver<ServerMsg>) = channel();
    let alive = Arc::new(AtomicBool::new(true));
    let (sh_w, alive_w) = (sh.clone(), alive.clone());
    let wthread = std::thread::spawn(move || writer_loop(&sh_w, &alive_w, &mut writer, &rx));

    // reader loop: commands
    let t0 = Instant::now();
    let mut rate = RateLimit::new(sh.limits.cmd_rate, sh.limits.cmd_burst);
    let (mut malformed, mut limited) = (0u32, 0u32);
    while alive.load(Ordering::Relaxed) && !sh.quit.load(Ordering::Relaxed) {
        let msg = match proto::read_frame(&mut reader, proto::client_limit) {
            Ok((kind::JSON, b)) => proto::decode_client(&b),
            Ok(_) => break,
            Err(e) => {
                tracing::debug!(%addr, error = %e, "connection ended");
                break;
            }
        };
        let Ok(msg) = msg else {
            malformed += 1;
            if malformed > 20 {
                sh.note(format!("{}: too many malformed messages, disconnected", op.name));
                break;
            }
            continue;
        };
        let (cid, result) = match msg {
            ClientMsg::Cmd { id: cid, cmd } => {
                if !rate.allow(t0.elapsed().as_secs_f64()) {
                    limited += 1;
                    if limited > 200 {
                        sh.note(format!("{}: command flood, disconnected", op.name));
                        tracing::warn!(%addr, name = %op.name, "command flood, disconnected");
                        break;
                    }
                    (cid, Err("too many commands: slow down".to_string()))
                } else if !proto::command_ok(&cmd) {
                    (cid, Err("command too large".to_string()))
                } else {
                    limited = 0;
                    (cid, lock(&sh.site).command(cmd, &op).map_err(String::from))
                }
            }
            ClientMsg::Sim { id: cid, ctl } => {
                let r = if op.role == Role::Instructor {
                    sim::apply(&sh.site, &sh.ctrl, ctl)
                } else {
                    Err("simulator controls require the INSTRUCTOR role".into())
                };
                (cid, r)
            }
            ClientMsg::Ping => continue,
            ClientMsg::Bye => break,
            ClientMsg::Hello { .. } => continue,
        };
        let (ok, text) = match result {
            Ok(t) => (true, t),
            Err(e) => (false, e),
        };
        let _ = tx.send(ServerMsg::Result { id: cid, ok, text });
    }
    alive.store(false, Ordering::Relaxed);
    let _ = wthread.join();
    lock(&sh.roster).retain(|p| p.id != id);
    sh.note(format!("{} left", op.name));
    tracing::info!(%addr, name = %op.name, id, "station left");
    announce(sh, &format!("{} left the {}", op.name, desk.label()));
}

fn writer_loop(sh: &Shared, alive: &AtomicBool, writer: &mut BufWriter<TcpStream>, rx: &Receiver<ServerMsg>) {
    let mut last_seq = 0;
    let mut last_meta = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
    while alive.load(Ordering::Relaxed) && !sh.quit.load(Ordering::Relaxed) {
        let (seq, bytes) = sh.state.read().map_or((0, Arc::new(Vec::new())), |g| (g.0, g.1.clone()));
        if seq != last_seq && !bytes.is_empty() {
            last_seq = seq;
            if proto::write_frame(writer, kind::STATE, &bytes).is_err() {
                break;
            }
        }
        while let Ok(m) = rx.try_recv() {
            if proto::send_json(writer, &m).is_err() {
                alive.store(false, Ordering::Relaxed);
            }
        }
        if last_meta.elapsed() > Duration::from_secs(1) {
            last_meta = Instant::now();
            let roster = lock(&sh.roster).clone();
            let ctrl = lock(&sh.ctrl).clone();
            if proto::send_json(writer, &ServerMsg::Roster(roster)).is_err() || proto::send_json(writer, &ServerMsg::Sim(ctrl)).is_err() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    alive.store(false, Ordering::Relaxed);
    let _ = writer.get_ref().shutdown(std::net::Shutdown::Both);
}

fn announce(sh: &Shared, text: &str) {
    let mut s = lock(&sh.site);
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
