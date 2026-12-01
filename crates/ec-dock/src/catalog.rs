//! All installed apps and their icons, gathered on a worker thread so the
//! dock and the launcher never wait on the shell.

use ec_win::apps::IconPixels;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

/// Icon size in pixels the worker extracts (scaled down when drawn).
pub const ICON_PX: u32 = 96;

pub struct App {
    pub name: String,
    pub path: String,
    pub lower: String,
}

enum Msg {
    Apps(Vec<(String, String)>),
    Icon(String, Option<IconPixels>),
    Done,
}

#[derive(Default)]
pub struct Catalog {
    pub apps: Vec<App>,
    pub icons: HashMap<String, Option<Arc<IconPixels>>>,
    rx: Option<Receiver<Msg>>,
}

impl Catalog {
    /// Starts a background refresh unless one is running.
    pub fn refresh(&mut self) {
        if self.rx.is_some() {
            return;
        }
        let known: HashSet<String> = self.icons.keys().cloned().collect();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let spawned = std::thread::Builder::new()
            .name("ec-catalog".into())
            .spawn(move || {
                // SAFETY: COM for this worker thread (shell enumeration and icons).
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let apps = ec_win::apps::all_apps();
                let paths: Vec<String> = apps.iter().map(|(_, p)| p.clone()).collect();
                if tx.send(Msg::Apps(apps)).is_err() {
                    return;
                }
                for path in paths.into_iter().filter(|p| !known.contains(p)) {
                    let pixels = ec_win::apps::icon(&path, ICON_PX);
                    if tx.send(Msg::Icon(path, pixels)).is_err() {
                        return;
                    }
                }
                let _ = tx.send(Msg::Done);
            });
        if spawned.is_err() {
            self.rx = None;
        }
    }

    /// Takes what the worker found so far; true if anything changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Apps(list)) => {
                    self.apps = list
                        .into_iter()
                        .map(|(name, path)| App {
                            lower: name.to_lowercase(),
                            name,
                            path,
                        })
                        .collect();
                    changed = true;
                }
                Ok(Msg::Icon(path, pixels)) => {
                    self.icons.insert(path, pixels.map(Arc::new));
                    changed = true;
                }
                Ok(Msg::Done) | Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        changed
    }

    pub fn loading(&self) -> bool {
        self.rx.is_some()
    }

    /// Indexes of apps matching `query` (all when empty), best first.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let names: Vec<&str> = self.apps.iter().map(|a| a.lower.as_str()).collect();
        ec_core::dock::rank_apps(&names, query)
    }
}
