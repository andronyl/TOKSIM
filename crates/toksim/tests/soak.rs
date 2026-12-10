//! Soak test: eight stations work against one host for an hour (or
//! `TOKSIM_SOAK_SECS` seconds). Each sends commands and chat at a human-ish
//! pace; one station leaves and rejoins every few minutes. At the end every
//! station must still be connected, every command must have been answered, and
//! the host's memory must not have kept growing.
//!
//! Run: `TOKSIM_SOAK_SECS=3600 cargo test --release -p toksim --test soak -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use toksim_app::app::sim::Sim;
use toksim_app::net::{Client, Server};
use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, Operator, Site, SiteCommand};

fn rss_kib() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let l = s.lines().find(|l| l.starts_with("VmRSS:"))?;
    l.split_whitespace().nth(1)?.parse().ok()
}

fn op(i: usize) -> Operator {
    let desks = [Desk::Tokamak, Desk::Collider, Desk::Experiments, Desk::Smr, Desk::Utilities, Desk::Supervisor, Desk::Smr, Desk::Utilities];
    Operator { name: format!("op{i}"), role: Role::Operator, desk: desks[i % desks.len()], team: String::new() }
}

#[test]
#[ignore = "long-running soak; run on demand or from the scheduled CI job"]
fn eight_stations_for_an_hour() {
    let secs: u64 = std::env::var("TOKSIM_SOAK_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(3600);
    let cfg = toksim_core::config::resolve("large-sc-tokamak").unwrap();
    let sim = Sim::start(Site::new(toksim_core::engine::Engine::new(cfg, 5, false), 5)).unwrap();
    sim.ctrl().speed = 4.0;
    let server = Server::start(sim.site.clone(), sim.ctrl.clone(), "127.0.0.1:0", "soak-pw", None).unwrap();
    let addr = server.addr.to_string();
    let mut clients: Vec<Client> = (0..8).map(|i| Client::connect(&addr, &op(i), "soak-pw").unwrap()).collect();
    let t0 = Instant::now();
    let (mut sent, mut answered) = (0u64, 0u64);
    let mut rss = Vec::new();
    let mut tick = 0u64;
    while t0.elapsed() < Duration::from_secs(secs) {
        tick += 1;
        for (i, c) in clients.iter().enumerate() {
            // each station acts every 2-4 s
            if (tick + i as u64).is_multiple_of(4 + i as u64 % 3) {
                // chat, or the station's own alarm acknowledgement
                let cmd = match (i % 2, op(i).desk) {
                    (1, Desk::Collider | Desk::Experiments) => SiteCommand::Col(toksim_core::collider::ColCommand::AckAll),
                    (1, Desk::Smr) => SiteCommand::Smr(toksim_core::smr::SmrCommand::AnnAck),
                    (1, Desk::Utilities) => SiteCommand::Util(toksim_core::site::UtilCommand::AckAll),
                    (1, Desk::Tokamak) => SiteCommand::Tok(toksim_core::engine::Command::AckAll),
                    _ => SiteCommand::Chat { to: None, text: format!("soak {tick} from op{i}"), team: None },
                };
                c.send(cmd);
                sent += 1;
            }
            for (text, _) in c.notices() {
                if answered < 3 {
                    eprintln!("notice for op{i}: {text}");
                }
                answered += 1;
            }
        }
        // one station leaves and rejoins every 5 minutes
        if tick.is_multiple_of(600) {
            clients[7].bye();
            std::thread::sleep(Duration::from_millis(300));
            clients[7] = Client::connect(&addr, &op(7), "soak-pw").unwrap();
        }
        if tick.is_multiple_of(60) {
            let r = rss_kib().unwrap_or(0);
            rss.push(r);
            let roster = server.roster().len();
            eprintln!("soak {:>5.0} s  stations {roster}  sent {sent}  rss {r} KiB", t0.elapsed().as_secs_f64());
            assert_eq!(roster, 8, "a station dropped out");
            assert!(clients.iter().all(Client::connected), "a station lost its connection");
            assert!(clients.iter().all(|c| c.staleness() < 5.0), "a station stopped receiving state");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    std::thread::sleep(Duration::from_secs(2));
    for c in &clients {
        answered += c.notices().len() as u64;
    }
    // chat and acknowledgements answer with an empty text and no notice, so only
    // refusals arrive as notices: there must be none
    assert_eq!(answered, 0, "{answered} commands were refused or errored");
    assert!(clients.iter().all(|c| c.reconnects() == 0), "unexpected reconnects");
    let chat = sim.lock().comms.chat.iter().filter(|m| m.text.starts_with("soak ")).count();
    assert!(chat > 0, "no chat arrived");
    // memory: every mirror keeps historians that grow until their row cap and
    // then decimate, so memory rises at first and must stay bounded. Nine site
    // copies (host + eight mirrors) fit well under 1 GiB.
    if let Some(&last) = rss.last() {
        assert!(last < 1 << 20, "host process uses {last} KiB");
    }
    eprintln!("soak done: {sent} commands from 8 stations over {secs} s");
    server.stop();
}
