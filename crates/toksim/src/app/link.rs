//! Where the site runs: in this process (optionally serving other stations)
//! or on another machine (this station shows a mirror).
use std::sync::{Arc, Mutex};

use toksim_core::site::{Operator, Site, SiteCommand};

use super::sim::{self, Sim, SimControl, SimCtrl};
use crate::net::{Client, Peer, Server};

pub enum Link {
    Local { sim: Sim, server: Option<Server> },
    Remote { client: Client },
}

impl Link {
    pub fn site(&self) -> Arc<Mutex<Site>> {
        match self {
            Link::Local { sim, .. } => sim.site.clone(),
            Link::Remote { client } => client.mirror.clone(),
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Link::Local { .. })
    }

    /// Execute (local) or send (remote) a command.  Local results come back
    /// immediately; remote results arrive later through `notices`.
    pub fn send(&self, cmd: SiteCommand, op: &Operator) -> Option<Result<String, String>> {
        match self {
            Link::Local { sim, .. } => Some(sim.lock().command(cmd, op).map_err(String::from)),
            Link::Remote { client } => {
                client.send(cmd);
                None
            }
        }
    }

    pub fn sim_control(&self, c: SimControl) -> Option<Result<String, String>> {
        match self {
            Link::Local { sim, .. } => Some(sim::apply(&sim.site, &sim.ctrl, c)),
            Link::Remote { client } => {
                client.sim_control(c);
                None
            }
        }
    }

    pub fn notices(&self) -> Vec<(String, bool)> {
        match self {
            Link::Local { server, .. } => server.as_ref().map(|s| s.drain_log().into_iter().map(|m| (m, false)).collect()).unwrap_or_default(),
            Link::Remote { client } => client.notices(),
        }
    }

    pub fn sim_info(&self) -> SimCtrl {
        match self {
            Link::Local { sim, .. } => sim.ctrl().clone(),
            Link::Remote { client } => client.sim(),
        }
    }

    pub fn roster(&self) -> Vec<Peer> {
        match self {
            Link::Local { server: Some(s), .. } => s.roster(),
            Link::Local { server: None, .. } => Vec::new(),
            Link::Remote { client } => client.roster(),
        }
    }

    pub fn status(&self) -> String {
        match self {
            Link::Local { server: None, .. } => "LOCAL".into(),
            Link::Local { server: Some(s), .. } => format!("HOSTING {}  ({} stations)", s.addr, s.roster().iter().filter(|p| !p.host).count()),
            Link::Remote { client } => {
                if client.connected() {
                    let st = client.staleness();
                    if st > 3.0 {
                        format!("CONNECTED {} #{}  (no data for {st:.0} s)", client.server, client.id)
                    } else {
                        format!("CONNECTED {} #{}", client.server, client.id)
                    }
                } else {
                    format!("CONNECTION LOST {}", client.server)
                }
            }
        }
    }

    pub fn connection_lost(&self) -> bool {
        matches!(self, Link::Remote { client } if !client.connected())
    }

    pub fn host(&mut self, bind: &str, password: &str, op: &Operator) -> Result<String, String> {
        match self {
            Link::Local { sim, server } => {
                if server.is_some() {
                    return Err("already hosting".into());
                }
                let s = Server::start(sim.site.clone(), sim.ctrl.clone(), bind, password, Some(op.clone()))?;
                let msg = format!("hosting the site on {} - other stations: toksim join <this machine>:{}", s.addr, s.addr.port());
                *server = Some(s);
                Ok(msg)
            }
            Link::Remote { .. } => Err("this station is connected to another host".into()),
        }
    }

    pub fn stop_host(&mut self) {
        if let Link::Local { server, .. } = self
            && let Some(s) = server.take()
        {
            s.stop();
        }
    }

    pub fn update_identity(&self, op: &Operator) {
        if let Link::Local { server: Some(s), .. } = self {
            s.update_host(op);
        }
    }

    pub fn bye(&self) {
        if let Link::Remote { client } = self {
            client.bye();
        }
    }
}
