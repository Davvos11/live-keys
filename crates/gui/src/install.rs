//! Installing curated plugins the scan didn't find, from their cards
//! (`AppLogic.install-plugin`): each install runs `live_keys_packages::install`
//! on a thread of its own; once packages are in, a scan that leaves the rack
//! alone looks for the plugin, and its card turns active. A failure shows on the
//! card for a while.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use live_keys_engine::PluginInfo;
use live_keys_packages::{Outcome, Progress};
use slint::{Model, VecModel};

use crate::InstrumentCard;

/// How long a failed install's message stays on its card.
const ERROR_SHOWN: Duration = Duration::from_secs(8);

/// The installs running or just ended, by plugin id.
#[derive(Default)]
pub struct Installs {
    jobs: RefCell<HashMap<String, Job>>,
}

struct Job {
    progress: Arc<Progress>,
    state: State,
}

enum State {
    Working(std::thread::JoinHandle<anyhow::Result<Outcome>>),
    /// Installed; waiting for a scan to start.
    NeedsScan,
    /// Installed; the scan that will find it is running.
    Scanning,
    Failed { message: String, since: Instant },
}

impl Installs {
    /// Starts installing the plugin with `plugin_id` (a website-only one opens
    /// its website instead), unless it's being installed.
    pub fn start(&self, plugin_id: &str) {
        let Some(sources) = live_keys_packages::sources(plugin_id) else { return };
        if sources.website_only() {
            open_website(sources.website.expect("website_only"));
            return;
        }
        let mut jobs = self.jobs.borrow_mut();
        if jobs.get(plugin_id).is_some_and(|job| !matches!(job.state, State::Failed { .. })) {
            return;
        }
        let progress = Arc::new(Progress::default());
        let worker = {
            let progress = progress.clone();
            std::thread::Builder::new()
                .name("install".into())
                .spawn(move || live_keys_packages::install(sources, &progress))
                .expect("failed to spawn the install thread")
        };
        jobs.insert(plugin_id.to_string(), Job { progress, state: State::Working(worker) });
    }

    /// Whether anything is going on (so [`Installs::poll`] needs calling).
    pub fn busy(&self) -> bool {
        !self.jobs.borrow().is_empty()
    }

    /// Follows the installs: collects the finished ones and forgets old
    /// failures. Returns whether a scan should start for installs that are done.
    pub fn poll(&self) -> bool {
        let mut jobs = self.jobs.borrow_mut();
        for (id, job) in jobs.iter_mut() {
            if !matches!(&job.state, State::Working(worker) if worker.is_finished()) {
                continue;
            }
            let State::Working(worker) = std::mem::replace(&mut job.state, State::NeedsScan) else { unreachable!() };
            job.state = match worker.join() {
                Ok(Ok(Outcome::Installed | Outcome::AlreadyInstalled)) => State::NeedsScan,
                Ok(Ok(Outcome::Website(url))) => {
                    open_website(url);
                    State::Failed { message: format!("No package for this system; opened {url}"), since: Instant::now() }
                }
                Ok(Err(err)) => {
                    log::error!("installing {id}: {err:#}");
                    State::Failed { message: format!("{err:#}"), since: Instant::now() }
                }
                Err(_) => State::Failed { message: "The install stopped unexpectedly".into(), since: Instant::now() },
            };
        }
        jobs.retain(|_, job| !matches!(job.state, State::Failed { since, .. } if since.elapsed() > ERROR_SHOWN));
        jobs.values().any(|job| matches!(job.state, State::NeedsScan))
    }

    /// A scan for the installs that need one has started.
    pub fn scan_started(&self) {
        for job in self.jobs.borrow_mut().values_mut() {
            if matches!(job.state, State::NeedsScan) {
                job.state = State::Scanning;
            }
        }
    }

    /// A scan is done, having found `plugins`: the installs it was for are over.
    pub fn scanned(&self, plugins: &[PluginInfo]) {
        self.jobs.borrow_mut().retain(|id, job| {
            if !matches!(job.state, State::Scanning) {
                return true;
            }
            if plugins.iter().any(|plugin| plugin.id == *id) {
                return false;
            }
            log::error!("{id}: installed, but the scan didn't find it");
            job.state = State::Failed {
                message: "Installed, but live-keys didn't find the plugin".into(),
                since: Instant::now(),
            };
            true
        });
    }

    /// Fills `card`'s install fields.
    pub fn show(&self, card: &mut InstrumentCard) {
        card.install_label = match live_keys_packages::sources(&card.id) {
            Some(sources) if sources.website_only() => "Get it".into(),
            Some(_) => "Install".into(),
            None => "".into(),
        };
        let jobs = self.jobs.borrow();
        let job = jobs.get(card.id.as_str());
        let status = job.map(|job| job.progress.get()).unwrap_or_default();
        (card.installing, card.install_status, card.install_progress, card.install_error) = match job.map(|job| &job.state) {
            None => (false, "".into(), -1.0, "".into()),
            Some(State::Working(_)) => (true, status.text.into(), status.fraction.unwrap_or(-1.0), "".into()),
            Some(State::NeedsScan | State::Scanning) => (true, "Adding it…".into(), -1.0, "".into()),
            Some(State::Failed { message, .. }) => (false, "".into(), -1.0, message.as_str().into()),
        };
    }

    /// Updates the cards in `cards` whose install shows something new.
    pub fn refresh(&self, cards: &VecModel<InstrumentCard>) {
        for row in 0..cards.row_count() {
            let Some(card) = cards.row_data(row) else { continue };
            let mut shown = card.clone();
            self.show(&mut shown);
            if shown != card {
                cards.set_row_data(row, shown);
            }
        }
    }
}

/// Opens `url` in the desktop's browser.
fn open_website(url: &str) {
    #[cfg(target_os = "windows")]
    let command = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let command = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let command = std::process::Command::new("xdg-open").arg(url).spawn();
    match command {
        // Reaped off this thread.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(err) => log::error!("opening {url}: {err}"),
    }
}
