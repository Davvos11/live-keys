//! One download queue for everything live-keys fetches: our instruments' sample
//! sets (`live_keys_builtin::Samples`) and curated plugins' installs
//! (`live_keys_packages::install`). Items run one at a time, in the order they
//! were asked for, each on a thread of its own; the picker's cards, the "Sounds
//! and plugins" view and the missing-samples dialog all show this queue, so
//! each shows what the others started. A plugin, once its packages are in,
//! waits for a scan that leaves the rack alone (it no longer holds up the
//! queue); its card turns active once the scan finds it. A plugin's item stands
//! for its whole package: every card and row of a plugin from that package
//! (LSP's effects) shows it, and asking for another of them adds nothing. A failure stays until
//! the item is asked for again or cancelled (cards show it for a while).
//!
//! It also keeps whether each sample set is installed, checked on disk at start
//! and after a download or a removal, so the cards and the view don't stat
//! thousands of files on every refresh, and which plugins were installed from
//! their archives (`live_keys_packages::archive`); and removes sample sets and
//! those plugins, each on a thread of its own (not queued: deleting is quick,
//! but not instant). A removed plugin, too, waits for a scan.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use live_keys_builtin::{DownloadProgress, Samples};
use live_keys_engine::{PluginFormat, PluginInfo};
use live_keys_packages::{Os, Outcome, Plan, Progress};
use slint::{Model, VecModel};

use crate::{EffectCard, InstrumentCard};

/// How long a failure's message stays on a card (the view keeps it).
pub const ERROR_SHOWN: Duration = Duration::from_secs(8);

/// What `live_keys_packages::plan_all` said, by package name.
type Plans = Vec<(&'static str, Option<Plan<'static>>)>;

/// The download queue, and the sample sets' installed state.
pub struct Downloads {
    items: RefCell<Vec<Item>>,
    sets: RefCell<Vec<Samples>>,
    /// The packages installed from their archives (which Remove can
    /// delete), by name.
    archived: RefCell<Vec<String>>,
    /// Sample sets and plugins being removed, by plugin id.
    removals: RefCell<Vec<(String, std::thread::JoinHandle<anyhow::Result<()>>)>>,
    /// Plugins removed since the last scan started: one is needed.
    removed: RefCell<Vec<String>>,
    /// Why the last removal failed or was refused ("" if it didn't).
    message: RefCell<String>,
    /// How each curated plugin's package would be installed here, by package
    /// name, once known (`live_keys_packages::plan_all`, on a thread from the
    /// start).
    plans: RefCell<HashMap<&'static str, Plan<'static>>>,
    planning: RefCell<Option<std::thread::JoinHandle<Plans>>>,
}

struct Item {
    /// The plugin id it's for (a built-in's for its samples).
    id: String,
    work: Work,
    state: State,
}

enum Work {
    Samples(Samples),
    /// A curated plugin's install (`live_keys_packages::install`).
    Plugin,
}

enum State {
    Waiting,
    Downloading { progress: Arc<DownloadProgress>, worker: std::thread::JoinHandle<anyhow::Result<()>> },
    Installing { progress: Arc<Progress>, worker: std::thread::JoinHandle<anyhow::Result<Outcome>> },
    /// A plugin's packages are in; waiting for a scan to start.
    NeedsScan,
    /// The scan that will find it is running.
    Scanning,
    Failed { message: String, since: Instant },
}

/// What an item shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Waiting,
    /// How far it is (0 to 1; below 0 when not known) and what's happening.
    Running { fraction: f32, status: String },
    Failed { message: String, since: Instant },
    /// A sample set being removed.
    Removing,
}

/// What [`Downloads::poll`] found.
#[derive(Default)]
pub struct Polled {
    /// A sample set got installed or removed: cards showing it need rebuilding.
    pub sets_changed: bool,
    /// Plugins are installed and need a scan to be found.
    pub needs_scan: bool,
}

impl Downloads {
    /// Checks every sample set on disk, and starts finding out how each
    /// curated plugin's package would be installed.
    pub fn new() -> Self {
        // One plugin per package: the plan is the package's.
        let mut packages: Vec<(&'static str, &'static str)> = Vec::new();
        let curated = crate::curated::CURATED.iter().map(|curated| curated.id);
        for id in curated.chain(crate::curated::CURATED_EFFECTS.iter().map(|effect| effect.id)) {
            if let Some(package) = live_keys_packages::package(id)
                && !packages.iter().any(|(name, _)| *name == package.name)
            {
                packages.push((package.name, id));
            }
        }
        let planning = std::thread::Builder::new()
            .name("install-plans".into())
            .spawn(move || {
                let ids: Vec<&str> = packages.iter().map(|(_, id)| *id).collect();
                let plans = live_keys_packages::plan_all(&ids);
                packages.iter().map(|(name, _)| *name).zip(plans).collect()
            })
            .inspect_err(|err| log::error!("starting the install plans: {err}"))
            .ok();
        Self {
            items: RefCell::default(),
            sets: RefCell::new(live_keys_builtin::sample_sets()),
            archived: RefCell::new(live_keys_packages::archive::installed_packages()),
            removals: RefCell::default(),
            removed: RefCell::default(),
            message: RefCell::default(),
            plans: RefCell::default(),
            planning: RefCell::new(planning),
        }
    }

    /// Where the recommended plugin `plugin_id` comes from here, as its row
    /// says it, and its size in MB: what the download takes, or once
    /// installed (from its archive) what it takes on disk. `None` while that
    /// isn't known, and for one installed some other way.
    pub fn source_line(&self, plugin_id: &str, installed: bool) -> Option<(String, Option<u32>)> {
        let about = live_keys_packages::about(plugin_id)?;
        let name = about.name;
        if installed {
            let archive = live_keys_packages::sources(plugin_id)?.archive(Os::current(), std::env::consts::ARCH)?;
            return self.archive_installed(plugin_id).then(|| {
                (format!("{name}'s own download, in your plugin folder"), about.archive_size(archive).map(|(_, mb)| mb))
            });
        }
        let package = live_keys_packages::package(plugin_id)?;
        Some(match self.plans.borrow().get(package.name)? {
            Plan::Packages(_) => ("From your distribution's packages".into(), None),
            // Its packages are in, yet the scan doesn't find it.
            Plan::AlreadyInstalled => ("From your system's packages".into(), None),
            Plan::Vendor(_) => (format!("{name}'s own package; asks for your password"), None),
            Plan::Archive(archive) => {
                (format!("{name}'s own download, into your plugin folder"), about.archive_size(archive).map(|(mb, _)| mb))
            }
            Plan::Website(_) => (format!("From {name}'s website"), None),
        })
    }

    /// Collects the install plans once found.
    fn poll_plans(&self) {
        let mut planning = self.planning.borrow_mut();
        if !planning.as_ref().is_some_and(|worker| worker.is_finished()) {
            return;
        }
        let plans = planning.take().expect("checked").join().unwrap_or_default();
        log::info!("install plans: {plans:?}");
        self.plans.borrow_mut().extend(plans.into_iter().filter_map(|(id, plan)| Some((id, plan?))));
    }

    /// The built-in instruments' sample sets, as last checked.
    pub fn sets(&self) -> std::cell::Ref<'_, Vec<Samples>> {
        self.sets.borrow()
    }

    /// Whether `plugin_id`'s samples are installed; `None` if it has none to download.
    pub fn samples_installed(&self, plugin_id: &str) -> Option<bool> {
        self.sets.borrow().iter().find(|set| set.plugin_id == plugin_id).map(|set| set.installed)
    }

    /// Whether `plugin_id`'s package was installed from its archive (and can
    /// be removed).
    pub fn archive_installed(&self, plugin_id: &str) -> bool {
        live_keys_packages::package(plugin_id)
            .is_some_and(|package| self.archived.borrow().iter().any(|name| name == package.name))
    }

    /// Checks `plugin_id`'s samples on disk again (after a download or removal).
    pub fn recheck(&self, plugin_id: &str) {
        let Some(fresh) = live_keys_builtin::samples(plugin_id) else { return };
        if let Some(set) = self.sets.borrow_mut().iter_mut().find(|set| set.plugin_id == plugin_id) {
            *set = fresh;
        }
    }

    /// Queues getting `plugin_id`: a built-in's samples, or a curated plugin's
    /// install (a website-only one opens its website instead). Asking again for
    /// what's queued (or another plugin of its package) does nothing; for what
    /// failed, retries it. Returns whether
    /// something was queued (the caller polls then).
    pub fn enqueue(&self, plugin_id: &str) -> bool {
        if self.removing(plugin_id) {
            return false;
        }
        let work = if let Some(set) = self.sets.borrow().iter().find(|set| set.plugin_id == plugin_id) {
            if set.installed {
                return false;
            }
            Work::Samples(set.clone())
        } else {
            let Some(sources) = live_keys_packages::sources(plugin_id) else { return false };
            if sources.website_only() {
                open_website(sources.website.expect("website_only"));
                return false;
            }
            Work::Plugin
        };
        let mut items = self.items.borrow_mut();
        if let Some(index) = items.iter().position(|item| same_package(&item.id, plugin_id)) {
            if !matches!(items[index].state, State::Failed { .. }) {
                return false;
            }
            items.remove(index);
        }
        items.push(Item { id: plugin_id.to_string(), work, state: State::Waiting });
        drop(items);
        self.advance();
        true
    }

    /// Whether `plugin_id`'s samples are being removed: it can't be inserted
    /// or downloaded meanwhile.
    pub fn removing(&self, plugin_id: &str) -> bool {
        self.removals.borrow().iter().any(|(id, _)| same_package(id, plugin_id))
    }

    /// Starts removing `plugin_id`'s samples, or the plugin if it was
    /// installed from its archive, on a thread (the caller checked the rack
    /// doesn't use them); refused while they're queued, downloading or being
    /// removed. From now on samples count as not installed; `poll` checks them
    /// on disk once it's done (and asks for a scan after a plugin).
    pub fn remove(&self, plugin_id: &str) {
        if !self.sets.borrow().iter().any(|set| set.plugin_id == plugin_id) {
            self.remove_plugin(plugin_id);
            return;
        }
        let refusal = if self.removing(plugin_id) {
            Some("being removed")
        } else if self.items.borrow().iter().any(|item| item.id == plugin_id && !matches!(item.state, State::Failed { .. })) {
            Some("being downloaded")
        } else {
            None
        };
        let mut sets = self.sets.borrow_mut();
        let Some(set) = sets.iter_mut().find(|set| set.plugin_id == plugin_id) else { return };
        if let Some(refusal) = refusal {
            *self.message.borrow_mut() = format!("{}'s samples are {refusal}", set.instrument);
            return;
        }
        self.message.borrow_mut().clear();
        self.items.borrow_mut().retain(|item| item.id != plugin_id);
        set.installed = false;
        let samples = set.clone();
        let worker = std::thread::Builder::new()
            .name("sample-removal".into())
            .spawn(move || samples.remove())
            .expect("failed to spawn the removal thread");
        self.removals.borrow_mut().push((plugin_id.to_string(), worker));
    }

    fn remove_plugin(&self, plugin_id: &str) {
        if !self.archive_installed(plugin_id) {
            return;
        }
        if self.removing(plugin_id)
            || self
                .items
                .borrow()
                .iter()
                .any(|item| same_package(&item.id, plugin_id) && !matches!(item.state, State::Failed { .. }))
        {
            *self.message.borrow_mut() = "It's being installed or removed".into();
            return;
        }
        self.message.borrow_mut().clear();
        self.items.borrow_mut().retain(|item| !same_package(&item.id, plugin_id));
        let id = plugin_id.to_string();
        let worker = std::thread::Builder::new()
            .name("plugin-removal".into())
            .spawn(move || live_keys_packages::archive::remove(&id))
            .expect("failed to spawn the removal thread");
        self.removals.borrow_mut().push((plugin_id.to_string(), worker));
    }

    /// Why the last removal failed or was refused; "" if it didn't.
    pub fn message(&self) -> String {
        self.message.borrow().clone()
    }

    /// Sets that message (a removal refused by the caller).
    pub fn set_message(&self, message: String) {
        *self.message.borrow_mut() = message;
    }

    /// Starts the first waiting item, unless one is running.
    fn advance(&self) {
        let mut items = self.items.borrow_mut();
        if items.iter().any(|item| matches!(item.state, State::Downloading { .. } | State::Installing { .. })) {
            return;
        }
        let Some(item) = items.iter_mut().find(|item| matches!(item.state, State::Waiting)) else { return };
        item.state = match &item.work {
            Work::Samples(samples) => {
                let progress = Arc::new(DownloadProgress::default());
                let samples = samples.clone();
                let worker = {
                    let progress = progress.clone();
                    std::thread::Builder::new()
                        .name("sample-download".into())
                        .spawn(move || samples.install(&progress))
                        .expect("failed to spawn the download thread")
                };
                State::Downloading { progress, worker }
            }
            Work::Plugin => {
                let progress = Arc::new(Progress::default());
                let id = item.id.clone();
                let worker = {
                    let progress = progress.clone();
                    std::thread::Builder::new()
                        .name("install".into())
                        .spawn(move || live_keys_packages::install(&id, &progress))
                        .expect("failed to spawn the install thread")
                };
                State::Installing { progress, worker }
            }
        };
    }

    /// Cancels `plugin_id`'s item: a waiting or failed one is dropped, a
    /// running download stops (soon). A plugin's install can't be stopped from
    /// here (PackageKit's password dialog can).
    pub fn cancel(&self, plugin_id: &str) {
        self.items.borrow_mut().retain(|item| !same_package(&item.id, plugin_id) || !cancel(item));
    }

    /// Cancels the running item and drops the waiting (and failed) ones.
    pub fn cancel_all(&self) {
        self.items.borrow_mut().retain(|item| !cancel(item));
    }

    /// Whether anything needs [`Downloads::poll`]: an item waiting or running,
    /// or a failure still shown on a card.
    pub fn busy(&self) -> bool {
        self.planning.borrow().is_some()
            || !self.removals.borrow().is_empty()
            || self
                .items
                .borrow()
                .iter()
                .any(|item| !matches!(item.state, State::Failed { since, .. } if since.elapsed() > ERROR_SHOWN))
    }

    /// Whether anything is waiting or running (the view's Cancel).
    pub fn active(&self) -> bool {
        self.items.borrow().iter().any(|item| !matches!(item.state, State::Failed { .. }))
    }

    /// Collects finished items and removals, and starts the next item.
    pub fn poll(&self) -> Polled {
        let mut polled = Polled::default();
        self.poll_plans();
        let finished: Vec<_> = {
            let mut removals = self.removals.borrow_mut();
            let (finished, running) = std::mem::take(&mut *removals).into_iter().partition(|(_, worker)| worker.is_finished());
            *removals = running;
            finished
        };
        for (id, worker) in finished {
            let samples = self.samples_installed(&id).is_some();
            let what = if samples { "the samples" } else { "the plugin" };
            match worker.join().unwrap_or_else(|_| Err(anyhow::anyhow!("the removal stopped unexpectedly"))) {
                Ok(()) => log::info!("removed {what} for {id}"),
                Err(err) => {
                    log::error!("removing {what} for {id}: {err:#}");
                    *self.message.borrow_mut() = format!("Couldn't remove all of {what}: {err:#}");
                }
            }
            if samples {
                self.recheck(&id);
                polled.sets_changed = true;
            } else {
                *self.archived.borrow_mut() = live_keys_packages::archive::installed_packages();
                self.removed.borrow_mut().push(id);
            }
        }
        let mut items = self.items.borrow_mut();
        let mut index = 0;
        while index < items.len() {
            let item = &mut items[index];
            let finished = match &item.state {
                State::Downloading { worker, .. } => worker.is_finished(),
                State::Installing { worker, .. } => worker.is_finished(),
                _ => false,
            };
            if !finished {
                index += 1;
                continue;
            }
            match std::mem::replace(&mut item.state, State::Waiting) {
                State::Downloading { progress, worker } => {
                    let result = worker.join().unwrap_or_else(|_| Err(anyhow::anyhow!("the download stopped unexpectedly")));
                    let id = item.id.clone();
                    match result {
                        Ok(()) => {
                            log::info!("downloaded the samples for {id}");
                            items.remove(index);
                            self.recheck(&id);
                            polled.sets_changed = true;
                            continue;
                        }
                        Err(_) if progress.cancel.load(Relaxed) => {
                            items.remove(index);
                            continue;
                        }
                        Err(err) => {
                            log::error!("downloading the samples for {id}: {err:#}");
                            item.state = State::Failed { message: format!("{err:#}"), since: Instant::now() };
                        }
                    }
                }
                State::Installing { worker, .. } => {
                    *self.archived.borrow_mut() = live_keys_packages::archive::installed_packages();
                    item.state = match worker.join() {
                        Ok(Ok(Outcome::Installed | Outcome::AlreadyInstalled)) => State::NeedsScan,
                        Ok(Ok(Outcome::Website(url))) => {
                            open_website(url);
                            State::Failed { message: format!("No package for this system; opened {url}"), since: Instant::now() }
                        }
                        Ok(Err(err)) => {
                            log::error!("installing {}: {err:#}", item.id);
                            State::Failed { message: format!("{err:#}"), since: Instant::now() }
                        }
                        Err(_) => State::Failed { message: "The install stopped unexpectedly".into(), since: Instant::now() },
                    };
                }
                _ => unreachable!("only running items finish"),
            }
            index += 1;
        }
        polled.needs_scan =
            items.iter().any(|item| matches!(item.state, State::NeedsScan)) || !self.removed.borrow().is_empty();
        drop(items);
        self.advance();
        polled
    }

    /// The formats of the installs (and plugin removals) that need a scan,
    /// from their plugin ids: only those are scanned (`Engine::rescan`).
    pub fn scan_formats(&self) -> Vec<PluginFormat> {
        let mut formats = Vec::new();
        let items = self.items.borrow();
        let installed = items.iter().filter(|item| matches!(item.state, State::NeedsScan)).map(|item| &item.id);
        for id in installed.chain(self.removed.borrow().iter()) {
            let format = live_keys_engine::plugin_format(id);
            if !formats.contains(&format) {
                formats.push(format);
            }
        }
        formats
    }

    /// A scan for the installs that need one has started.
    pub fn scan_started(&self) {
        self.removed.borrow_mut().clear();
        for item in self.items.borrow_mut().iter_mut() {
            if matches!(item.state, State::NeedsScan) {
                item.state = State::Scanning;
            }
        }
    }

    /// A scan is done, having found `plugins`: the installs it was for are over.
    pub fn scanned(&self, plugins: &[PluginInfo]) {
        self.items.borrow_mut().retain_mut(|item| {
            if !matches!(item.state, State::Scanning) {
                return true;
            }
            if plugins.iter().any(|plugin| plugin.id == item.id) {
                return false;
            }
            log::error!("{}: installed, but the scan didn't find it", item.id);
            item.state = State::Failed {
                message: "Installed, but live-keys didn't find the plugin".into(),
                since: Instant::now(),
            };
            true
        });
    }

    /// What `plugin_id`'s item (or its package's) shows, if it's queued,
    /// running or failed.
    pub fn shown(&self, plugin_id: &str) -> Option<Shown> {
        if self.removing(plugin_id) {
            return Some(Shown::Removing);
        }
        let items = self.items.borrow();
        let item = items.iter().find(|item| same_package(&item.id, plugin_id))?;
        Some(match &item.state {
            State::Waiting => Shown::Waiting,
            State::Downloading { progress, .. } => {
                let Work::Samples(samples) = &item.work else { unreachable!("only samples download") };
                samples_progress(samples, progress)
            }
            State::Installing { progress, .. } => {
                let status = progress.get();
                Shown::Running { fraction: status.fraction.unwrap_or(-1.0), status: status.text }
            }
            State::NeedsScan | State::Scanning => Shown::Running { fraction: -1.0, status: "Adding it…".into() },
            State::Failed { message, since } => Shown::Failed { message: message.clone(), since: *since },
        })
    }

    /// Fills `card`'s install fields (a card that isn't installed).
    pub fn show(&self, card: &mut impl Card) {
        let id = card.id().to_string();
        let label = if self.samples_installed(&id).is_some() {
            "Download"
        } else {
            match live_keys_packages::sources(&id) {
                Some(sources) if sources.website_only() => "Get it",
                Some(_) => "Install",
                None => "",
            }
        };
        let (installing, status, progress, error) = match self.shown(&id) {
            None => (false, "".into(), -1.0, "".into()),
            Some(Shown::Waiting) => (true, "Waiting…".into(), -1.0, "".into()),
            Some(Shown::Removing) => (true, "Removing…".into(), -1.0, "".into()),
            Some(Shown::Running { fraction, status }) => (true, status, fraction, "".into()),
            Some(Shown::Failed { message, since }) if since.elapsed() <= ERROR_SHOWN => (false, "".into(), -1.0, message),
            Some(Shown::Failed { .. }) => (false, "".into(), -1.0, "".into()),
        };
        card.set_install(Install { label, installing, status, progress, error });
    }

    /// Updates the cards in `cards` that aren't installed and show something new.
    pub fn refresh<C: Card + Clone + PartialEq + 'static>(&self, cards: &VecModel<C>) {
        for row in 0..cards.row_count() {
            let Some(card) = cards.row_data(row) else { continue };
            if card.installed() {
                continue;
            }
            let mut shown = card.clone();
            self.show(&mut shown);
            if shown != card {
                cards.set_row_data(row, shown);
            }
        }
    }
}

/// A card's install fields, as [`Downloads::show`] fills them.
pub struct Install {
    /// The button: "Download", "Install", "Get it" ("" for none).
    pub label: &'static str,
    pub installing: bool,
    pub status: String,
    pub progress: f32,
    pub error: String,
}

/// A picker card that shows the queue: `InstrumentCard`, `EffectCard`.
pub trait Card {
    fn id(&self) -> &str;
    fn installed(&self) -> bool;
    fn set_install(&mut self, install: Install);
}

macro_rules! card {
    ($ty:ty) => {
        impl Card for $ty {
            fn id(&self) -> &str {
                &self.id
            }

            fn installed(&self) -> bool {
                self.installed
            }

            fn set_install(&mut self, install: Install) {
                self.install_label = install.label.into();
                self.installing = install.installing;
                self.install_status = install.status.into();
                self.install_progress = install.progress;
                self.install_error = install.error.into();
            }
        }
    };
}

card!(InstrumentCard);
card!(EffectCard);

/// Whether `loaded` goes with `plugin_id` when it's installed or removed: the
/// same plugin, or one from the same package.
pub fn same_package(loaded: &str, plugin_id: &str) -> bool {
    loaded == plugin_id || live_keys_packages::package(plugin_id).is_some_and(|package| package.has(loaded))
}

/// Stops an item if it can be; returns whether to drop it now.
fn cancel(item: &Item) -> bool {
    match &item.state {
        State::Waiting | State::Failed { .. } => true,
        State::Downloading { progress, .. } => {
            progress.cancel.store(true, Relaxed);
            false
        }
        State::Installing { .. } | State::NeedsScan | State::Scanning => false,
    }
}

/// A sample download's progress: the megabytes downloaded of the (estimated)
/// download size, the bar too, so they agree (files would be truer, but their
/// sizes vary a lot); it ends a little short of full at worst.
fn samples_progress(samples: &Samples, progress: &DownloadProgress) -> Shown {
    if progress.cancel.load(Relaxed) {
        return Shown::Running { fraction: -1.0, status: "Cancelling…".into() };
    }
    let megabytes = (progress.bytes.load(Relaxed) / 1_000_000).min(u64::from(samples.download_mb)) as u32;
    Shown::Running {
        fraction: megabytes as f32 / samples.download_mb.max(1) as f32,
        status: format!("Downloading… {}", of_size(megabytes, samples.download_mb)),
    }
}

/// "120 of 280 MB", "0.3 of 1.1 GB": both in the total's unit.
fn of_size(megabytes: u32, total: u32) -> String {
    if total >= 1000 {
        format!("{:.1} of {:.1} GB", f64::from(megabytes) / 1000.0, f64::from(total) / 1000.0)
    } else {
        format!("{megabytes} of {total} MB")
    }
}

/// Megabytes as the UI writes them: "280 MB", "1.1 GB".
pub fn size_text(megabytes: u32) -> String {
    if megabytes >= 1000 {
        format!("{:.1} GB", f64::from(megabytes) / 1000.0)
    } else {
        format!("{megabytes} MB")
    }
}

/// Opens `url` in the desktop's browser.
pub fn open_website(url: &str) {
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
