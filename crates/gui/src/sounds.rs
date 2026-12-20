//! The "Sounds and plugins" view's data (`SoundsAndPlugins` in
//! `globals.slint`): a row per built-in instrument that downloads samples, per
//! curated instrument plugin and per package of curated effects (one install
//! brings all of its effects), kept up to date from the download queue
//! (`downloads.rs`), the sample sets and the plugin scan; plus the ticks for
//! "Download selected". The view shows in the Settings window (every row) and
//! in the main window's first-start popup (the rows it hasn't been done with:
//! `AppConfig.sounds_popup_seen`), each window's global with its own rows
//! model and totals.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use live_keys_engine::{PluginFormat, PluginInfo};
use slint::{Model, ModelRc, VecModel};

use crate::curated::{CURATED, effect_packages};
use crate::downloads::{Downloads, Shown, same_package, size_text};
use crate::{AssetRow, AssetState};

/// The rows, and what the user ticked.
#[derive(Default)]
pub struct Sounds {
    /// Every row (Settings).
    rows: Rc<VecModel<AssetRow>>,
    /// The popup's: those whose ids aren't in `seen`.
    popup_rows: Rc<VecModel<AssetRow>>,
    /// Row ids the popup was done with, as of this start (it lists the others).
    seen: RefCell<Vec<String>>,
    /// Ticks the user changed, by id; otherwise every row that can be ticked is.
    choices: RefCell<HashMap<String, bool>>,
    /// The instruments loaded in the rack, by plugin id: their samples (or
    /// the plugin) can't be removed.
    in_use: RefCell<Vec<String>>,
    /// Download sizes of the sample rows and the plugins downloaded from
    /// their archives, by id (for the totals).
    sizes: RefCell<HashMap<String, u32>>,
    /// The rows queued since the queue was last empty, in order: the batch
    /// the footer counts through ("2 of 3").
    batch: RefCell<Vec<String>>,
    /// The last batch ended with something in it not installed (failed or
    /// cancelled); judged as it ended, so removing something later doesn't count.
    batch_failed: Cell<bool>,
}

/// The totals shown under the rows.
#[derive(Default, PartialEq)]
pub struct Summary {
    pub selected_size: String,
    pub selected_count: i32,
    pub all_selected: bool,
    pub busy: bool,
    pub message: String,
    /// While the queue runs: how far through its batch ("2 of 3 · 1.5 GB in all").
    pub queue: String,
    /// The last batch didn't get everything installed.
    pub batch_failed: bool,
}

impl Sounds {
    /// `seen`: the row ids the popup was done with (`AppConfig.sounds_popup_seen`).
    pub fn new(seen: Vec<String>) -> Self {
        Self { seen: RefCell::new(seen), ..Self::default() }
    }

    /// Every row (Settings), or the popup's.
    pub fn rows(&self, popup: bool) -> ModelRc<AssetRow> {
        ModelRc::from(if popup { self.popup_rows.clone() } else { self.rows.clone() })
    }

    fn view(&self, popup: bool) -> &Rc<VecModel<AssetRow>> {
        if popup { &self.popup_rows } else { &self.rows }
    }

    /// The ids the popup lists.
    pub fn popup_ids(&self) -> Vec<String> {
        self.popup_rows.iter().map(|row| row.id.to_string()).collect()
    }

    /// Whether the popup has something to offer: a row it lists that isn't
    /// installed. (Asked once the first scan is in, so plugins are known.)
    pub fn popup_wanted(&self) -> bool {
        self.popup_rows.iter().any(|row| row.state != AssetState::Installed)
    }

    /// Sets the plugins in the rack; returns whether that changed.
    pub fn set_in_use<'a>(&self, ids: impl Iterator<Item = &'a str> + Clone) -> bool {
        let mut in_use = self.in_use.borrow_mut();
        if in_use.iter().map(String::as_str).eq(ids.clone()) {
            return false;
        }
        *in_use = ids.map(str::to_string).collect();
        true
    }

    /// Whether `plugin_id`, or another plugin its package installs (removed
    /// with it), is loaded in the rack.
    pub fn in_use(&self, plugin_id: &str) -> bool {
        self.in_use.borrow().iter().any(|id| same_package(id, plugin_id))
    }

    /// Ticks or unticks a row (only rows that can be ticked).
    pub fn toggle(&self, plugin_id: &str) {
        if let Some(row) = self.rows.iter().find(|row| row.id == plugin_id) {
            self.choices.borrow_mut().insert(plugin_id.to_string(), !row.selected);
        }
    }

    /// Ticks or unticks every row of the popup's or Settings' view that can be.
    pub fn select_all(&self, selected: bool, popup: bool) {
        let mut choices = self.choices.borrow_mut();
        for row in self.view(popup).iter() {
            choices.insert(row.id.to_string(), selected);
        }
    }

    /// The ticked rows' ids of the popup's or Settings' view, in order.
    pub fn selected(&self, popup: bool) -> Vec<String> {
        self.view(popup).iter().filter(|row| row.selected).map(|row| row.id.to_string()).collect()
    }

    /// Rebuilds the rows from the queue, the sample sets and `plugins` (the
    /// scan's); returns the totals of Settings' view and the popup's.
    pub fn refresh(&self, downloads: &Downloads, plugins: &[PluginInfo]) -> (Summary, Summary) {
        let choices = self.choices.borrow();
        let mut sizes = self.sizes.borrow_mut();
        let mut rows = Vec::new();
        for set in downloads.sets().iter() {
            let curated = CURATED.iter().find(|curated| curated.id == set.plugin_id);
            let state = state(downloads.shown(&set.plugin_id), set.installed);
            let in_use = self.in_use(&set.plugin_id);
            sizes.insert(set.plugin_id.clone(), set.download_mb);
            let mut row = AssetRow {
                id: set.plugin_id.as_str().into(),
                section: 0,
                name: curated.map_or(set.instrument, |curated| curated.alias).into(),
                // "VSCO 2 Community Edition (CC0)"; the full credit is the tooltip.
                detail: format!("{} ({})", set.name, set.licence).into(),
                credit: set.credit.into(),
                size: size_text(if set.installed { set.installed_mb } else { set.download_mb }).into(),
                state,
                can_remove: state == AssetState::Installed && !in_use,
                remove_note: if state == AssetState::Installed && in_use { "In use".into() } else { "".into() },
                ..Default::default()
            };
            progress(&mut row, downloads.shown(&set.plugin_id));
            row.selected = selectable(&row) && choices.get(&set.plugin_id).copied().unwrap_or(true);
            rows.push(row);
        }
        for curated in CURATED.iter().filter(|curated| curated.format != PluginFormat::Builtin) {
            let installed = plugins.iter().any(|plugin| plugin.id == curated.id);
            let row = AssetRow { section: 1, name: curated.alias.into(), ..Default::default() };
            rows.push(self.plugin_row(row, curated.id, curated.description, installed, downloads, &choices, &mut sizes));
        }
        // A package counts as installed when the scan finds the effect standing for it.
        for package in effect_packages() {
            let installed = plugins.iter().any(|plugin| plugin.id == package.id());
            let provides = package.provides();
            let row = AssetRow { section: 2, name: package.title().into(), provides: provides.as_str().into(), ..Default::default() };
            rows.push(self.plugin_row(row, package.id(), &provides, installed, downloads, &choices, &mut sizes));
        }
        let seen = self.seen.borrow();
        let popup_rows = rows.iter().filter(|row| !seen.iter().any(|id| *id == row.id.as_str())).cloned().collect();
        crate::sync_model(&self.rows, rows);
        crate::sync_model(&self.popup_rows, popup_rows);
        let queue = self.queue(&sizes);
        let batch_failed = self.batch_failed.get();
        let summary = |view: &VecModel<AssetRow>| Summary {
            queue: queue.clone(),
            batch_failed,
            ..summary(view, &sizes, downloads)
        };
        (summary(&self.rows), summary(&self.popup_rows))
    }

    /// Fills in `row` (its section and name set) for the curated plugin `id`
    /// (an effect package's standing for it): where it comes from, its size and
    /// state; `description` until where it comes from is known.
    #[allow(clippy::too_many_arguments)]
    fn plugin_row(
        &self,
        mut row: AssetRow,
        id: &str,
        description: &str,
        installed: bool,
        downloads: &Downloads,
        choices: &HashMap<String, bool>,
        sizes: &mut HashMap<String, u32>,
    ) -> AssetRow {
        let sources = live_keys_packages::sources(id);
        let get_it = !installed && sources.is_some_and(|sources| sources.website_only());
        let state = state(downloads.shown(id), installed);
        // Only one installed from its archive can be removed from here.
        let removable = state == AssetState::Installed && downloads.archive_installed(id);
        let in_use = self.in_use(id);
        // Where it comes from (or came from), else what it is.
        let (detail, megabytes) =
            downloads.source_line(id, state == AssetState::Installed).unwrap_or_else(|| (description.to_string(), None));
        // The download's size, for the totals (kept once it's installed, for
        // the batch's).
        if state != AssetState::Installed {
            match megabytes {
                Some(megabytes) => sizes.insert(id.to_string(), megabytes),
                None => sizes.remove(id),
            };
        }
        row.id = id.into();
        row.detail = detail.into();
        row.info = live_keys_packages::about(id).and_then(|about| about.note).unwrap_or_default().into();
        row.size = megabytes.map(size_text).unwrap_or_default().into();
        row.state = state;
        row.get_it = get_it;
        row.can_remove = removable && !in_use;
        row.remove_note = if removable && in_use { "In use".into() } else { "".into() };
        progress(&mut row, downloads.shown(id));
        row.selected = selectable(&row) && choices.get(id).copied().unwrap_or(true);
        row
    }

    /// Follows the batch through the queue (from the rows just refreshed) and
    /// says how far it is: "2 of 3", and how big it is in all.
    fn queue(&self, sizes: &HashMap<String, u32>) -> String {
        let active: Vec<String> = self
            .rows
            .iter()
            .filter(|row| matches!(row.state, AssetState::Waiting | AssetState::Running))
            .map(|row| row.id.to_string())
            .collect();
        let mut batch = self.batch.borrow_mut();
        if active.is_empty() {
            if !batch.is_empty() {
                let installed = |id: &String| self.rows.iter().any(|row| row.id == id.as_str() && row.state == AssetState::Installed);
                self.batch_failed.set(!batch.iter().all(installed));
                batch.clear();
            }
            return String::new();
        }
        for id in &active {
            if !batch.contains(id) {
                batch.push(id.clone());
            }
        }
        let mut parts = Vec::new();
        if batch.len() > 1 {
            parts.push(format!("{} of {}", batch.len() - active.len() + 1, batch.len()));
        }
        let megabytes: u32 = batch.iter().filter_map(|id| sizes.get(id)).sum();
        if megabytes > 0 {
            parts.push(if batch.len() > 1 { format!("{} in all", size_text(megabytes)) } else { size_text(megabytes) });
        }
        parts.join(" · ")
    }
}

/// The totals of the rows in `view`.
fn summary(view: &VecModel<AssetRow>, sizes: &HashMap<String, u32>, downloads: &Downloads) -> Summary {
    {
        let selected: Vec<AssetRow> = view.iter().filter(|row| row.selected).collect();
        let megabytes: u32 = selected.iter().filter_map(|row| sizes.get(row.id.as_str())).sum();
        // Plugins of unknown size (from packages) are counted instead.
        let plugins = selected.iter().filter(|row| row.section > 0 && !sizes.contains_key(row.id.as_str())).count();
        let mut parts = Vec::new();
        if megabytes > 0 {
            parts.push(size_text(megabytes));
        }
        match plugins {
            0 => {}
            1 => parts.push("1 plugin".into()),
            n => parts.push(format!("{n} plugins")),
        }
        let selectable_rows = view.iter().filter(selectable).count();
        Summary {
            selected_size: parts.join(" + "),
            selected_count: selected.len() as i32,
            all_selected: selectable_rows > 0 && selected.len() == selectable_rows,
            busy: downloads.active(),
            message: downloads.message(),
            queue: String::new(),
            batch_failed: false,
        }
    }
}

fn state(shown: Option<Shown>, installed: bool) -> AssetState {
    match shown {
        Some(Shown::Waiting) => AssetState::Waiting,
        Some(Shown::Running { .. }) => AssetState::Running,
        Some(Shown::Failed { .. }) => AssetState::Failed,
        Some(Shown::Removing) => AssetState::Removing,
        None if installed => AssetState::Installed,
        None => AssetState::NotInstalled,
    }
}

fn progress(row: &mut AssetRow, shown: Option<Shown>) {
    (row.progress, row.status) = match shown {
        Some(Shown::Waiting) => (-1.0, "Waiting…".into()),
        Some(Shown::Running { fraction, status }) => (fraction, status.into()),
        Some(Shown::Failed { message, .. }) => (-1.0, message.into()),
        Some(Shown::Removing) => (-1.0, "Removing…".into()),
        None => (-1.0, "".into()),
    };
}

/// Whether a row has a checkbox.
fn selectable(row: &AssetRow) -> bool {
    // (Every curated plugin has sources: an install or its website.)
    !row.get_it && matches!(row.state, AssetState::NotInstalled | AssetState::Failed)
}
