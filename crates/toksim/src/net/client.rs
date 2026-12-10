//! The joining side: mirrors the host's site, sends commands, and reconnects by
//! itself when the connection drops.
use std::collections::VecDeque;
use std::io::{BufReader, BufWriter};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use toksim_core::collider::COL_CHANNELS;
use toksim_core::engine::Trend;
use toksim_core::site::{Operator, Site, SiteCommand};
use toksim_core::smr::SMR_CHANNELS;

use super::proto::{self, ClientMsg, Peer, ServerMsg, kind};
use super::{DEFAULT_PORT, decode_state, merge_mirror};
use crate::app::sim::{SimControl, SimCtrl};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type Writer = Arc<Mutex<Option<BufWriter<TcpStream>>>>;

/// A connected station.
pub struct Client {
    /// The local copy of the host's site.
    pub mirror: Arc<Mutex<Site>>,
    tx: Sender<ClientMsg>,
    notices: Arc<Mutex<VecDeque<(String, bool)>>>,
    roster: Arc<Mutex<Vec<Peer>>>,
    sim: Arc<Mutex<SimCtrl>>,
    connected: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    /// Server address.
    pub server: String,
    /// Session id given by the server.
    pub id: u64,
    next: AtomicU64,
    last_state: Arc<Mutex<Instant>>,
    reconnects: Arc<AtomicU64>,
}

struct Session {
    id: u64,
    reader: BufReader<TcpStream>,
    writer: BufWriter<TcpStream>,
    first: Site,
}

fn resolve(server: &str) -> Result<(String, SocketAddr), String> {
    let addr = if server.contains(':') { server.to_string() } else { format!("{server}:{DEFAULT_PORT}") };
    let sa = addr.to_socket_addrs().map_err(|e| format!("{addr}: {e}"))?.next().ok_or_else(|| format!("{addr}: no address"))?;
    Ok((addr, sa))
}

/// Connect, authenticate and download the site (history first, then a state).
fn open(addr: &str, sa: SocketAddr, op: &Operator, password: &str, resume: Option<u64>) -> Result<Session, String> {
    let stream = TcpStream::connect_timeout(&sa, Duration::from_secs(8)).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut writer = BufWriter::new(stream);
    let read = |r: &mut BufReader<TcpStream>| proto::read_frame(r, proto::server_limit).map_err(|e| format!("connection to {addr}: {e}"));
    let nonce = match read(&mut reader)? {
        (kind::JSON, b) => match proto::decode_server(&b).map_err(|e| e.to_string())? {
            ServerMsg::Challenge { nonce, protocol_min, protocol_max, version } => {
                if proto::negotiate(protocol_min, protocol_max).is_none() {
                    return Err(format!(
                        "{addr} runs TOKSIM {version} (protocol {protocol_min}-{protocol_max}); this station speaks {}-{}",
                        proto::PROTOCOL_MIN,
                        proto::PROTOCOL_MAX
                    ));
                }
                nonce
            }
            ServerMsg::Refused(why) => return Err(format!("refused by {addr}: {why}")),
            _ => return Err(format!("{addr}: unexpected greeting (an older TOKSIM?)")),
        },
        _ => return Err(format!("{addr}: unexpected greeting")),
    };
    let hello = ClientMsg::Hello {
        name: op.name.clone(),
        role: op.role,
        desk: op.desk,
        team: op.team.clone(),
        proof: proto::proof(password, &nonce, &op.name),
        protocol_min: proto::PROTOCOL_MIN,
        protocol_max: proto::PROTOCOL_MAX,
        version: toksim_core::VERSION.into(),
        resume,
    };
    proto::send_json(&mut writer, &hello).map_err(|e| e.to_string())?;
    let id = match read(&mut reader)? {
        (kind::JSON, b) => match proto::decode_server(&b).map_err(|e| e.to_string())? {
            ServerMsg::Welcome { id, .. } => id,
            ServerMsg::Refused(why) => return Err(format!("refused by {addr}: {why}")),
            _ => return Err("unexpected reply".into()),
        },
        _ => return Err("unexpected reply".into()),
    };
    let mut trends: [Option<Trend>; 3] = [None, None, None];
    let mut first: Site = loop {
        match read(&mut reader)? {
            (kind::HISTORY, b) if !b.is_empty() => {
                let nch = [toksim_core::engine::snapshot::NCH, COL_CHANNELS.len(), SMR_CHANNELS.len()];
                let f = usize::from(b[0]);
                if f < 3 {
                    trends[f] = Trend::from_bytes(&b[1..], nch[f]).ok();
                }
            }
            (kind::STATE, b) => break decode_state(&b)?,
            _ => {}
        }
    };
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
    let _ = reader.get_ref().set_read_timeout(Some(Duration::from_secs(15)));
    Ok(Session { id, reader, writer, first })
}

impl Client {
    /// Connect and download the site. Blocks until the first state arrives.
    pub fn connect(server: &str, op: &Operator, password: &str) -> Result<Client, String> {
        let (addr, sa) = resolve(server)?;
        let Session { id, reader, writer, first } = open(&addr, sa, op, password, None)?;
        let mirror = Arc::new(Mutex::new(first));
        let notices = Arc::new(Mutex::new(VecDeque::new()));
        let roster = Arc::new(Mutex::new(Vec::new()));
        let sim = Arc::new(Mutex::new(SimCtrl::default()));
        let connected = Arc::new(AtomicBool::new(true));
        let quit = Arc::new(AtomicBool::new(false));
        let last_state = Arc::new(Mutex::new(Instant::now()));
        let reconnects = Arc::new(AtomicU64::new(0));
        let writer: Writer = Arc::new(Mutex::new(Some(writer)));
        let (tx, rx) = channel::<ClientMsg>();

        let (w2, c2, q2) = (writer.clone(), connected.clone(), quit.clone());
        std::thread::Builder::new().name("toksim-net-tx".into()).spawn(move || tx_loop(&w2, &c2, &q2, &rx)).map_err(|e| e.to_string())?;

        let ctx = RxCtx {
            mirror: mirror.clone(),
            notices: notices.clone(),
            roster: roster.clone(),
            sim: sim.clone(),
            connected: connected.clone(),
            quit: quit.clone(),
            last_state: last_state.clone(),
            reconnects: reconnects.clone(),
            writer,
        };
        let (op, password, addr2) = (op.clone(), password.to_string(), addr.clone());
        std::thread::Builder::new().name("toksim-net-rx".into()).spawn(move || ctx.run(reader, id, &addr2, sa, &op, &password)).map_err(|e| e.to_string())?;
        Ok(Client { mirror, tx, notices, roster, sim, connected, quit, server: addr, id, next: AtomicU64::new(1), last_state, reconnects })
    }

    /// Send a site command; the result arrives later through [`Client::notices`].
    pub fn send(&self, cmd: SiteCommand) {
        if !self.connected() {
            lock(&self.notices).push_back(("not connected to the host: command not sent".into(), true));
            return;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(ClientMsg::Cmd { id, cmd });
    }

    /// Send a simulator control (instructor).
    pub fn sim_control(&self, ctl: SimControl) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(ClientMsg::Sim { id, ctl });
    }

    /// Replies and connection notices since the last call: (text, is error).
    pub fn notices(&self) -> Vec<(String, bool)> {
        lock(&self.notices).drain(..).collect()
    }

    /// Who is connected.
    pub fn roster(&self) -> Vec<Peer> {
        lock(&self.roster).clone()
    }

    /// Simulator status on the host.
    pub fn sim(&self) -> SimCtrl {
        lock(&self.sim).clone()
    }

    /// Whether the connection is up (false while reconnecting).
    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// How many times the connection was re-established.
    pub fn reconnects(&self) -> u64 {
        self.reconnects.load(Ordering::Relaxed)
    }

    /// Seconds since the last state frame.
    pub fn staleness(&self) -> f64 {
        lock(&self.last_state).elapsed().as_secs_f64()
    }

    /// Leave the site; stops reconnecting.
    pub fn bye(&self) {
        self.quit.store(true, Ordering::Relaxed);
        let _ = self.tx.send(ClientMsg::Bye);
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
    }
}

/// Sends queued messages, and a ping when idle so the host knows we are alive.
fn tx_loop(writer: &Writer, connected: &AtomicBool, quit: &AtomicBool, rx: &Receiver<ClientMsg>) {
    loop {
        let m = match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => ClientMsg::Ping,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let bye = m == ClientMsg::Bye;
        let mut w = lock(writer);
        if let Some(wr) = w.as_mut()
            && proto::send_json(wr, &m).is_err()
        {
            *w = None;
            connected.store(false, Ordering::Relaxed);
        }
        if bye || (quit.load(Ordering::Relaxed) && w.is_none()) {
            return;
        }
    }
}

struct RxCtx {
    mirror: Arc<Mutex<Site>>,
    notices: Arc<Mutex<VecDeque<(String, bool)>>>,
    roster: Arc<Mutex<Vec<Peer>>>,
    sim: Arc<Mutex<SimCtrl>>,
    connected: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    last_state: Arc<Mutex<Instant>>,
    reconnects: Arc<AtomicU64>,
    writer: Writer,
}

impl RxCtx {
    fn note(&self, text: impl Into<String>, err: bool) {
        lock(&self.notices).push_back((text.into(), err));
    }

    /// Receive until the connection drops, then reconnect with backoff and
    /// resynchronise, until the station leaves or the host refuses it.
    fn run(&self, mut reader: BufReader<TcpStream>, mut id: u64, addr: &str, sa: SocketAddr, op: &Operator, password: &str) {
        loop {
            let refused = self.receive(&mut reader);
            self.connected.store(false, Ordering::Relaxed);
            *lock(&self.writer) = None;
            if refused || self.quit.load(Ordering::Relaxed) {
                return;
            }
            self.note(format!("connection to {addr} lost; reconnecting"), true);
            tracing::warn!(%addr, "connection lost; reconnecting");
            let mut wait = Duration::from_millis(500);
            let session = loop {
                if self.quit.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(wait);
                match open(addr, sa, op, password, Some(id)) {
                    Ok(s) => break s,
                    Err(e) if e.contains("refused by") && !e.contains("full") => {
                        self.note(e, true);
                        return;
                    }
                    Err(_) => wait = (wait * 2).min(Duration::from_secs(10)),
                }
            };
            id = session.id;
            reader = session.reader;
            // resync: the host's state and history replace the mirror
            *lock(&self.mirror) = session.first;
            *lock(&self.last_state) = Instant::now();
            *lock(&self.writer) = Some(session.writer);
            self.connected.store(true, Ordering::Relaxed);
            self.reconnects.fetch_add(1, Ordering::Relaxed);
            self.note(format!("reconnected to {addr}"), false);
            tracing::info!(%addr, "reconnected");
        }
    }

    /// Returns true when the host refused us (do not reconnect).
    fn receive(&self, reader: &mut BufReader<TcpStream>) -> bool {
        while let Ok((k, b)) = proto::read_frame(reader, proto::server_limit) {
            if self.quit.load(Ordering::Relaxed) {
                return false;
            }
            match k {
                kind::STATE => {
                    if let Ok(new) = decode_state(&b) {
                        merge_mirror(&mut lock(&self.mirror), new);
                        *lock(&self.last_state) = Instant::now();
                    }
                }
                kind::JSON => match proto::decode_server(&b) {
                    Ok(ServerMsg::Result { ok, text, .. }) => {
                        if !text.is_empty() || !ok {
                            self.note(text, !ok);
                        }
                    }
                    Ok(ServerMsg::Roster(r)) => *lock(&self.roster) = r,
                    Ok(ServerMsg::Sim(c)) => *lock(&self.sim) = c,
                    Ok(ServerMsg::Refused(why)) => {
                        self.note(why, true);
                        return true;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        false
    }
}
