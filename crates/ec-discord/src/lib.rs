//! Discord Rich Presence over the official local RPC pipe (ADR-0055).
//!
//! A background thread owns the connection: it connects only while there is
//! something to show, reconnects with back-off when Discord restarts, respects
//! Discord's rate limit (one update per [`MIN_UPDATE_INTERVAL`]) by keeping
//! only the latest wanted activity, and clears the status on shutdown.
//! No user token is involved: only the app's public Application ID.

pub mod protocol;

use protocol::{handshake, ping, set_activity, RpcError};
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Discord allows 5 SET_ACTIVITY calls per 20 s.
pub const MIN_UPDATE_INTERVAL: Duration = Duration::from_secs(4);
const PING_INTERVAL: Duration = Duration::from_secs(20);
const BACKOFF_START: Duration = Duration::from_secs(2);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(500);

/// Connection state reported to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Nothing to show, so not connected.
    Idle,
    /// Discord is not running (or not reachable); retrying.
    WaitingForDiscord,
    Connected {
        user: Option<String>,
    },
    /// Discord refused (invalid Application ID, bad activity, …).
    Error(String),
}

enum Command {
    AppId(String),
    Activity(Option<Value>),
    Shutdown(Sender<()>),
}

/// Handle to the presence thread.
pub struct PresenceClient {
    tx: Sender<Command>,
}

impl PresenceClient {
    pub fn spawn(on_status: impl Fn(Status) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("ec-discord".into())
            .spawn(move || run(rx, Box::new(on_status)))
            .expect("failed to spawn Discord thread");
        Self { tx }
    }

    pub fn set_app_id(&self, id: &str) {
        let _ = self.tx.send(Command::AppId(id.to_string()));
    }

    /// The activity to show; `None` clears the status.
    pub fn set_activity(&self, activity: Option<Value>) {
        let _ = self.tx.send(Command::Activity(activity));
    }

    /// Clears the status and closes the pipe; waits at most `timeout`.
    pub fn shutdown(&self, timeout: Duration) {
        let (ack_tx, ack_rx) = channel();
        if self.tx.send(Command::Shutdown(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(timeout);
        }
    }
}

#[cfg(windows)]
type Conn = std::fs::File;

#[cfg(windows)]
fn open_pipe() -> Option<Conn> {
    // Stable, PTB and Canary all listen on the first free discord-ipc-N.
    (0..10).find_map(|i| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\discord-ipc-{i}"))
            .ok()
    })
}

#[cfg(not(windows))]
type Conn = std::fs::File;

#[cfg(not(windows))]
fn open_pipe() -> Option<Conn> {
    None
}

struct State {
    app_id: Option<String>,
    wanted: Option<Value>,
    /// What Discord currently shows (as far as we know).
    shown: Option<Option<Value>>,
    conn: Option<Conn>,
    backoff: Duration,
    next_attempt: Instant,
    last_send: Option<Instant>,
    last_ping: Instant,
    nonce: u64,
    status: Status,
}

fn run(rx: Receiver<Command>, on_status: Box<dyn Fn(Status) + Send>) {
    let pid = std::process::id();
    let mut s = State {
        app_id: None,
        wanted: None,
        shown: None,
        conn: None,
        backoff: BACKOFF_START,
        next_attempt: Instant::now(),
        last_send: None,
        last_ping: Instant::now(),
        nonce: 0,
        status: Status::Idle,
    };
    let report = |s: &mut State, status: Status| {
        if s.status != status {
            log::info!("discord: {status:?}");
            s.status = status.clone();
            on_status(status);
        }
    };

    loop {
        match rx.recv_timeout(TICK) {
            Ok(Command::AppId(id)) => {
                let id = Some(id).filter(|i| !i.is_empty());
                if id != s.app_id {
                    s.app_id = id;
                    // Reconnect with the new identity and resend.
                    s.conn = None;
                    s.shown = None;
                    s.next_attempt = Instant::now();
                }
            }
            Ok(Command::Activity(a)) => s.wanted = a,
            Ok(Command::Shutdown(ack)) => {
                if let Some(conn) = s.conn.as_mut() {
                    if matches!(s.shown, Some(Some(_))) {
                        s.nonce += 1;
                        let _ = set_activity(conn, pid, None, s.nonce);
                    }
                }
                let _ = ack.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        let now = Instant::now();
        let has_something = s.wanted.is_some() || matches!(s.shown, Some(Some(_)));
        let Some(app_id) = s.app_id.clone() else {
            report(&mut s, Status::Idle);
            continue;
        };
        if !has_something {
            report(&mut s, Status::Idle);
            continue;
        }

        // Connect when needed, with back-off.
        if s.conn.is_none() {
            if now < s.next_attempt {
                continue;
            }
            match open_pipe() {
                None => {
                    report(&mut s, Status::WaitingForDiscord);
                    s.next_attempt = now + s.backoff;
                    s.backoff = (s.backoff * 2).min(BACKOFF_MAX);
                    continue;
                }
                Some(mut conn) => match handshake(&mut conn, &app_id) {
                    Ok(user) => {
                        s.conn = Some(conn);
                        s.shown = None;
                        s.backoff = BACKOFF_START;
                        s.last_ping = now;
                        report(&mut s, Status::Connected { user });
                    }
                    Err(e) => {
                        report(&mut s, Status::Error(e.to_string()));
                        s.next_attempt = now + BACKOFF_MAX;
                        continue;
                    }
                },
            }
        }

        let Some(conn) = s.conn.as_mut() else {
            continue;
        };
        let rate_ok = s
            .last_send
            .is_none_or(|t| now.duration_since(t) >= MIN_UPDATE_INTERVAL);
        let result = if s.shown.as_ref() != Some(&s.wanted) && rate_ok {
            s.nonce += 1;
            s.last_send = Some(now);
            let r = set_activity(conn, pid, s.wanted.as_ref(), s.nonce);
            // Even a rejected activity counts as handled, so it isn't resent in a loop.
            if matches!(r, Ok(()) | Err(RpcError::Rejected(_))) {
                s.shown = Some(s.wanted.clone());
            }
            r
        } else if now.duration_since(s.last_ping) >= PING_INTERVAL {
            s.last_ping = now;
            s.nonce += 1;
            ping(conn, s.nonce)
        } else {
            Ok(())
        };

        match result {
            Ok(()) => {
                if matches!(s.status, Status::Error(_)) {
                    report(&mut s, Status::Connected { user: None });
                }
            }
            Err(RpcError::Rejected(m)) => report(&mut s, Status::Error(m)),
            Err(e) => {
                log::info!("discord connection lost: {e}");
                s.conn = None;
                s.shown = None;
                s.next_attempt = now + BACKOFF_START;
                report(&mut s, Status::WaitingForDiscord);
            }
        }
    }
}
