//! Embedded mode: an application runs its own plugins as separate, isolated
//! processes and exchanges records with them over the shared-memory bus.
//!
//! ```no_run
//! let host = serveslot::Host::builder("plugins/").state_dir("/tmp/app-state").start()?;
//! let mut frames = host.publisher("app/frames")?; // a topic plugins subscribe to
//! let mut out = host.subscriber("fx/out")?;       // a topic a plugin publishes
//! frames.send(&[0u8; 1024])?;
//! while let Ok(ev) = host.events().try_recv() {
//!     println!("{ev:?}");
//! }
//! # let _ = &mut out;
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! The supervisor (serveslot-core) runs on a background thread of the
//! application. A plugin that crashes is restarted alone; the application
//! gets [`Event`]s and keeps running.

pub mod ffi;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use serveslot_core::supervisor::{Config, Exit, RunAs, State, Status};
use serveslot_core::{manifest, supervisor::Supervisor};
use serveslot_proto::os::OwnedFd;
pub use serveslot_sdk::{Publisher, Subscriber, TopicInfo};

/// Something that happened to a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Running with this pid (`restarts` > 0: it came back after an exit).
    Started {
        name: String,
        pid: u32,
        restarts: u32,
    },
    /// The process ended; it will be restarted after a backoff.
    Exited {
        name: String,
        exit: Option<Exit>,
        restarts: u32,
    },
    /// Left stopped: too many consecutive failures, or it could not start.
    Failed { name: String, reason: String },
    /// Exited with code 0; not restarted.
    Done { name: String },
}

/// Supervisor poll interval on the host thread.
const TICK: Duration = Duration::from_millis(5);

pub struct HostBuilder {
    slots: PathBuf,
    cfg: Config,
}

impl HostBuilder {
    /// Per-plugin work folders and logs go to `<dir>/<plugin>/`.
    pub fn state_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cfg.state_dir = dir.into();
        self
    }

    /// Full supervisor settings (backoff, isolation, limits).
    pub fn config(mut self, cfg: Config) -> Self {
        self.cfg = cfg;
        self
    }

    /// Loads every `slot.toml` under the slots folder and starts the plugins.
    pub fn start(self) -> io::Result<Host> {
        Host::start(&self.slots, self.cfg)
    }
}

/// Application-side handles of one bus topic.
struct TopicFds {
    ring: OwnedFd,
    ring_ro: OwnedFd,
    signal: OwnedFd,
    info: TopicInfo,
    /// Windows: the topic's wake-up events.
    #[cfg(windows)]
    events: [OwnedFd; 2],
}

impl TopicFds {
    #[cfg(windows)]
    fn events(&self) -> io::Result<serveslot_sdk::Events> {
        Ok([self.events[0].try_clone()?, self.events[1].try_clone()?])
    }
}

/// A running embedded plugin host. Dropping it stops every plugin.
pub struct Host {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    events: Receiver<Event>,
    status: Arc<Mutex<Vec<Status>>>,
    topics: BTreeMap<String, TopicFds>,
    /// Topics a plugin publishes: the application may only subscribe.
    plugin_published: BTreeSet<String>,
    app_publishers: Mutex<BTreeSet<String>>,
}

impl Host {
    pub fn builder(slots: impl Into<PathBuf>) -> HostBuilder {
        HostBuilder {
            slots: slots.into(),
            // An application runs plugins as its own user.
            cfg: Config {
                run_as: RunAs::Same,
                state_dir: std::env::temp_dir().join("serveslot-state"),
                ..Config::default()
            },
        }
    }

    fn start(slots: &Path, cfg: Config) -> io::Result<Host> {
        let report = manifest::check_dir(slots);
        if !report.is_ok() {
            let errs: Vec<String> = report.errors.iter().map(|e| e.to_string()).collect();
            return Err(io::Error::new(io::ErrorKind::InvalidData, errs.join("; ")));
        }
        let mut names = BTreeSet::new();
        let mut plugin_published = BTreeSet::new();
        for l in &report.loaded {
            for t in &l.manifest.publish {
                plugin_published.insert(t.topic.clone());
                names.insert(t.topic.clone());
            }
            for t in &l.manifest.subscribe {
                names.insert(t.topic.clone());
            }
        }
        let (mut sup, _warnings) = Supervisor::new(cfg, report.loaded)?;
        let mut topics = BTreeMap::new();
        for n in names {
            if let Some(t) = sup.bus().get(&n) {
                topics.insert(
                    n,
                    TopicFds {
                        ring: t.ring_fd().try_clone_to_owned()?,
                        ring_ro: t.ring_ro_fd().try_clone_to_owned()?,
                        signal: t.signal_fd().try_clone_to_owned()?,
                        #[cfg(windows)]
                        events: [
                            t.event_fds()[0].try_clone_to_owned()?,
                            t.event_fds()[1].try_clone_to_owned()?,
                        ],
                        info: TopicInfo {
                            record_size: t.record_size,
                            capacity: t.capacity,
                            ring_len: t.ring_len,
                            signal_len: t.signal_len,
                            lossless: t.lossless,
                            cursor: None,
                        },
                    },
                );
            }
        }
        sup.start_all();
        let first = sup.status();
        let status = Arc::new(Mutex::new(first.clone()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        for s in &first {
            if let Some(e) = event(None, s) {
                let _ = tx.send(e);
            }
        }
        let thread = {
            let (stop, status) = (Arc::clone(&stop), Arc::clone(&status));
            std::thread::Builder::new()
                .name("serveslot".into())
                .spawn(move || {
                    let mut last = first;
                    while !stop.load(Ordering::Relaxed) {
                        sup.tick();
                        let now = sup.status();
                        if now != last {
                            for s in &now {
                                let before = last.iter().find(|o| o.name == s.name);
                                if let Some(e) = event(before, s) {
                                    let _ = tx.send(e);
                                }
                            }
                            *status.lock().unwrap() = now.clone();
                            last = now;
                        }
                        std::thread::sleep(TICK);
                    }
                    sup.shutdown();
                })?
        };
        Ok(Host {
            stop,
            thread: Some(thread),
            events,
            status,
            topics,
            plugin_published,
            app_publishers: Mutex::default(),
        })
    }

    /// Plugin events, in order.
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    /// Current state of every plugin.
    pub fn status(&self) -> Vec<Status> {
        self.status.lock().unwrap().clone()
    }

    /// Waits until `f(status)` holds or `timeout` passes.
    pub fn wait_for(&self, timeout: Duration, f: impl Fn(&[Status]) -> bool) -> bool {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            if f(&self.status()) {
                return true;
            }
            std::thread::sleep(TICK);
        }
        false
    }

    fn topic(&self, name: &str) -> io::Result<&TopicFds> {
        self.topics.get(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no plugin publishes or subscribes {name}"),
            )
        })
    }

    /// Writes records the plugins subscribed to `topic` read, without
    /// copying them through the kernel. One publisher per topic: refused if
    /// a plugin (or an earlier call) already publishes it.
    pub fn publisher(&self, topic: &str) -> io::Result<Publisher> {
        let t = self.topic(topic)?;
        if self.plugin_published.contains(topic)
            || !self
                .app_publishers
                .lock()
                .unwrap()
                .insert(topic.to_string())
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{topic} already has a publisher"),
            ));
        }
        #[cfg(windows)]
        return Publisher::from_handles(
            t.ring.try_clone()?,
            t.signal.try_clone()?,
            t.events()?,
            t.info,
        );
        #[cfg(unix)]
        Publisher::from_fds(t.ring.try_clone()?, t.signal.try_clone()?, t.info)
    }

    /// Reads a topic (read-only mapping); starts at the newest record.
    pub fn subscriber(&self, topic: &str) -> io::Result<Subscriber> {
        let t = self.topic(topic)?;
        #[cfg(windows)]
        return Subscriber::from_handles(
            t.ring_ro.try_clone()?,
            t.signal.try_clone()?,
            t.events()?,
            t.info,
        );
        #[cfg(unix)]
        Subscriber::from_fds(t.ring_ro.try_clone()?, t.signal.try_clone()?, t.info)
    }

    /// Stops every plugin (also done on drop).
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The event a status change means, if any.
fn event(before: Option<&Status>, s: &Status) -> Option<Event> {
    if before.is_some_and(|b| b.state == s.state && b.restarts == s.restarts) {
        return None;
    }
    let name = s.name.clone();
    Some(match &s.state {
        State::Running { pid } => Event::Started {
            name,
            pid: *pid,
            restarts: s.restarts,
        },
        State::Backoff => Event::Exited {
            name,
            exit: s.last_exit,
            restarts: s.restarts,
        },
        State::Failed(reason) => Event::Failed {
            name,
            reason: reason.clone(),
        },
        State::Done => Event::Done { name },
        State::Stopped => return None,
    })
}
