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
//! gets [`Event`]s and keeps running. Signed packages are installed and
//! removed while the host runs ([`Host::install`], [`Host::remove`]). Plugins
//! die with the application, even when it is killed (Linux: the parent-death
//! signal).

pub mod ffi;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serveslot_core::bus::APP_CURSOR;
pub use serveslot_core::install::Installed;
pub use serveslot_core::sign::Trust;
pub use serveslot_core::supervisor::{Config, Exit, RunAs, State, Status};
use serveslot_core::{install, manifest, supervisor::Supervisor};
use serveslot_proto::os::OwnedFd;
pub use serveslot_sdk::{Borrowed, Loan, Publisher, Subscriber, TopicInfo};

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
/// Longest sleep of the host thread when nothing is pending: plugin exits
/// and requests wake it at once (pidfd, kqueue or process handles).
const IDLE_MAX: Duration = Duration::from_secs(1);
/// How often the host looks at the slots folder by itself (packages put
/// there by other means) while a new version is on probation, and while not
/// (D-081: a scan costs about 1 ms on Windows; `install`/`remove` sync at once).
const SYNC_TRIAL: Duration = Duration::from_secs(1);
const SYNC_IDLE: Duration = Duration::from_secs(5);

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
        let lossless = std::mem::take(&mut self.cfg.app.lossless);
        self.cfg = cfg;
        self.cfg.app.lossless.extend(lossless);
        self
    }

    /// Makes `topic`, which the application publishes, lossless: a send
    /// waits (up to the publisher's send timeout) until every subscribing
    /// plugin has read the slot it would overwrite. A plugin that publishes
    /// the topic decides its flow instead.
    pub fn lossless(mut self, topic: &str) -> Self {
        self.cfg.app.lossless.push(topic.to_string());
        self
    }

    /// Loads every `slot.toml` under the slots folder and starts the plugins.
    /// Every lossless topic keeps one reader slot for the application
    /// ([`Host::subscriber`]).
    pub fn start(mut self) -> io::Result<Host> {
        self.cfg.app.cursor = true;
        Host::start(&self.slots, self.cfg)
    }
}

/// Application-side handles of one bus topic.
struct TopicFds {
    ring: OwnedFd,
    ring_ro: OwnedFd,
    signal: OwnedFd,
    info: TopicInfo,
    /// Lossless: read-only views of every cursor page (for a publisher).
    pages_ro: Vec<OwnedFd>,
    /// Lossless: the application's own cursor page (writable).
    app_page: Option<OwnedFd>,
    /// Windows: the topic's wake-up events.
    #[cfg(windows)]
    events: [OwnedFd; 2],
}

impl TopicFds {
    /// SDK handles over `ring` with the given cursor pages.
    fn sdk(&self, ring: &OwnedFd, cursors: Vec<OwnedFd>) -> io::Result<serveslot_sdk::TopicFds> {
        let mut fds = serveslot_sdk::TopicFds::new(ring.try_clone()?, self.signal.try_clone()?);
        fds.cursors = cursors;
        #[cfg(windows)]
        {
            fds.events = Some([self.events[0].try_clone()?, self.events[1].try_clone()?]);
        }
        Ok(fds)
    }
}

/// A running embedded plugin host. Dropping it stops every plugin.
pub struct Host {
    slots: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    events: Receiver<Event>,
    status: Arc<Mutex<Vec<Status>>>,
    topics: Arc<Mutex<Topics>>,
    app_publishers: Mutex<BTreeSet<String>>,
    /// Asks the host thread to apply the slots folder now; the answer is
    /// what changed.
    sync: Mutex<mpsc::Sender<mpsc::Sender<Vec<String>>>>,
    /// Ends the host thread's sleep (a request, stop).
    waker: Arc<serveslot_core::platform::child::Waker>,
}

/// The bus topics the application can open.
#[derive(Default)]
struct Topics {
    fds: BTreeMap<String, TopicFds>,
    /// Topics a plugin publishes: the application may only subscribe.
    plugin_published: BTreeSet<String>,
}

impl Topics {
    /// Adds the topics of the supervised plugins not known yet.
    fn refresh(&mut self, sup: &Supervisor) -> io::Result<()> {
        for l in sup.loaded() {
            for t in &l.manifest.publish {
                self.plugin_published.insert(t.topic.clone());
            }
            let names = l.manifest.publish.iter().chain(&l.manifest.subscribe);
            for name in names.map(|t| &t.topic) {
                if self.fds.contains_key(name) {
                    continue;
                }
                if let Some(t) = sup.bus().get(name) {
                    self.fds.insert(
                        name.clone(),
                        TopicFds {
                            ring: t.ring_fd().try_clone_to_owned()?,
                            ring_ro: t.ring_ro_fd().try_clone_to_owned()?,
                            signal: t.signal_fd().try_clone_to_owned()?,
                            #[cfg(windows)]
                            events: [
                                t.event_fds()[0].try_clone_to_owned()?,
                                t.event_fds()[1].try_clone_to_owned()?,
                            ],
                            pages_ro: t
                                .cursor_pages_ro()
                                .into_iter()
                                .map(|p| p.try_clone_to_owned())
                                .collect::<io::Result<_>>()?,
                            app_page: t
                                .cursors
                                .get(APP_CURSOR)
                                .and_then(|&c| t.cursor_page(c))
                                .map(|p| p.try_clone_to_owned())
                                .transpose()?,
                            info: TopicInfo {
                                record_size: t.record_size,
                                capacity: t.capacity,
                                ring_len: t.ring_len,
                                signal_len: t.signal_len,
                                lossless: t.lossless,
                                cursor: t.cursors.get(APP_CURSOR).copied(),
                            },
                        },
                    );
                }
            }
        }
        Ok(())
    }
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
        // An install cut short (the application was killed) is finished or
        // rolled back first, as serveslotd does.
        install::recover(slots).map_err(io::Error::other)?;
        let report = manifest::check_dir(slots);
        if !report.is_ok() {
            let errs: Vec<String> = report.errors.iter().map(|e| e.to_string()).collect();
            return Err(io::Error::new(io::ErrorKind::InvalidData, errs.join("; ")));
        }
        let (mut sup, _warnings) = Supervisor::new(cfg, report.loaded)?;
        let mut topics = Topics::default();
        topics.refresh(&sup)?;
        let topics = Arc::new(Mutex::new(topics));
        sup.start_all();
        let first = sup.status();
        let status = Arc::new(Mutex::new(first.clone()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        let (sync_tx, sync_rx) = mpsc::channel::<mpsc::Sender<Vec<String>>>();
        let waker = Arc::new(serveslot_core::platform::child::Waker::new()?);
        for s in &first {
            if let Some(e) = event(None, s) {
                let _ = tx.send(e);
            }
        }
        let thread = {
            let (stop, status, topics, waker) = (
                Arc::clone(&stop),
                Arc::clone(&status),
                Arc::clone(&topics),
                Arc::clone(&waker),
            );
            let dir = slots.to_path_buf();
            std::thread::Builder::new()
                .name("serveslot".into())
                .spawn(move || {
                    // Plugins are started from this thread only: their
                    // parent-death signal follows it (and so the process).
                    let mut last = first;
                    let every = |sup: &Supervisor| {
                        if sup.on_trial() {
                            SYNC_TRIAL
                        } else {
                            SYNC_IDLE
                        }
                    };
                    let mut next_sync = Instant::now() + every(&sup);
                    while !stop.load(Ordering::Relaxed) {
                        sup.tick();
                        let asked = sync_rx.try_recv().ok();
                        let mut answer = None;
                        if asked.is_some() || Instant::now() >= next_sync {
                            let msgs = sup.sync_installed(&dir);
                            next_sync = Instant::now() + every(&sup);
                            if let Err(e) = topics.lock().unwrap().refresh(&sup) {
                                let _ = tx.send(Event::Failed {
                                    name: String::new(),
                                    reason: format!("bus topics: {e}"),
                                });
                            }
                            answer = asked.map(|reply| (reply, msgs));
                        }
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
                        // Answer only after the status snapshot shows the
                        // sync: install/remove read it right after.
                        if let Some((reply, msgs)) = answer {
                            let _ = reply.send(msgs);
                        }
                        let mut until = next_sync;
                        if let Some(t) = sup.next_wakeup(TICK) {
                            until = until.min(t);
                        }
                        let pids: Vec<u32> = last
                            .iter()
                            .filter_map(|s| match s.state {
                                State::Running { pid } => Some(pid),
                                _ => None,
                            })
                            .collect();
                        let wait = until
                            .saturating_duration_since(Instant::now())
                            .min(IDLE_MAX);
                        waker.wait(&pids, wait, TICK);
                    }
                    sup.shutdown();
                })?
        };
        Ok(Host {
            slots: slots.to_path_buf(),
            stop,
            thread: Some(thread),
            events,
            status,
            topics,
            app_publishers: Mutex::default(),
            sync: Mutex::new(sync_tx),
            waker,
        })
    }

    /// Applies the slots folder now on the host thread; returns what changed.
    fn sync_now(&self) -> io::Result<Vec<String>> {
        let (tx, rx) = mpsc::channel();
        self.sync
            .lock()
            .unwrap()
            .send(tx)
            .map_err(|_| io::Error::other("host stopped"))?;
        self.waker.wake();
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| io::Error::other("host thread did not answer"))
    }

    /// Verifies a signed package (`.slot`) against `trust`, unpacks it into
    /// the slots folder and starts it, or moves the running plugin of that
    /// name to the new version (on probation: rolled back if it keeps
    /// failing, as in serveslotd). Returns once the host has applied it.
    pub fn install(&self, package: &Path, trust: &Trust) -> io::Result<Installed> {
        let i = install::install(package, &self.slots, trust)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let msgs = self.sync_now()?;
        let running = self
            .status()
            .iter()
            .any(|s| s.name == i.name && !matches!(s.state, State::Failed(_) | State::Stopped));
        if !running {
            return Err(io::Error::other(format!(
                "{} {} installed but not started: {}",
                i.name,
                i.version,
                msgs.join("; ")
            )));
        }
        Ok(i)
    }

    /// Stops plugin `name` and deletes its installed slot (and every
    /// version of it). Its state folder (log, work folder) stays.
    pub fn remove(&self, name: &str) -> io::Result<()> {
        install::mark_removed(&self.slots, name)
            .map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?;
        let msgs = self.sync_now()?;
        if self.status().iter().any(|s| s.name == name) {
            return Err(io::Error::other(format!(
                "{name} still running: {}",
                msgs.join("; ")
            )));
        }
        Ok(())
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

    /// Runs `f` on a topic's handles.
    fn topic<T>(
        &self,
        name: &str,
        f: impl FnOnce(&TopicFds, bool) -> io::Result<T>,
    ) -> io::Result<T> {
        let topics = self.topics.lock().unwrap();
        let t = topics.fds.get(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no plugin publishes or subscribes {name}"),
            )
        })?;
        f(t, topics.plugin_published.contains(name))
    }

    /// Writes records the plugins subscribed to `topic` read, without
    /// copying them through the kernel. One publisher per topic: refused if
    /// a plugin (or an earlier call) already publishes it.
    pub fn publisher(&self, topic: &str) -> io::Result<Publisher> {
        self.topic(topic, |t, plugin_published| {
            if plugin_published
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
            let pages = t
                .pages_ro
                .iter()
                .map(OwnedFd::try_clone)
                .collect::<io::Result<_>>()?;
            Publisher::open(t.sdk(&t.ring, pages)?, t.info)
        })
    }

    /// Reads a topic (read-only mapping); starts at the newest record.
    /// On a lossless topic the first reader holds the application's slot:
    /// the publisher waits for it ([`Subscriber::is_lossless`]); a second
    /// one is refused until the first is dropped.
    pub fn subscriber(&self, topic: &str) -> io::Result<Subscriber> {
        self.topic(topic, |t, _| {
            let mut page = None;
            if let (true, Some(p)) = (t.info.lossless, &t.app_page) {
                page = Some(p.try_clone()?);
                if serveslot_sdk::cursor_in_use(p)? {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("{topic} is lossless and already has an application reader"),
                    ));
                }
            }
            let mut info = t.info;
            if page.is_none() {
                info.cursor = None;
            }
            Subscriber::open(t.sdk(&t.ring_ro, page.into_iter().collect())?, info)
        })
    }

    /// Stops every plugin (also done on drop).
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.waker.wake();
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
