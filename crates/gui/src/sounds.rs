//! The "Sounds and plugins" view's data (`SoundsAndPlugins` in
//! `globals.slint`): a row per built-in instrument that downloads samples and
//! per curated plugin, kept up to date from the download queue
//! (`downloads.rs`), the sample sets and the plugin scan; plus the ticks for
//! "Download selected". The view shows in the Settings window and in the main
//! window's first-start popup: both bind the same rows model, and the totals are
//! set on both windows' globals.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use live_keys_engine::{PluginFormat, PluginInfo};
use slint::{Model, ModelRc, VecModel};

use crate::curated::CURATED;
use crate::downloads::{Downloads, Shown, size_text};
use crate::{AssetRow, AssetState};

/// The rows, and what the user ticked.
#[derive(Default)]
pub struct Sounds {
    rows: Rc<VecModel<AssetRow>>,
    /// Ticks the user changed, by id; otherwise every row that can be ticked is.
    choices: RefCell<HashMap<String, bool>>,
    /// The built-in instruments loaded in the rack, by plugin id: their
    /// samples can't be removed.
    in_use: RefCell<Vec<String>>,
    /// Download sizes of the sample rows, by id (for the total).
    sizes: RefCell<HashMap<String, u32>>,
}

/// The totals shown under the rows.
#[derive(Default, PartialEq)]
pub struct Summary {
    pub selected_size: String,
    pub selected_count: i32,
    pub all_selected: bool,
    pub busy: bool,
}

impl Sounds {
    pub fn rows(&self) -> ModelRc<AssetRow> {
        ModelRc::from(self.rows.clone())
    }

    /// Sets the built-in instruments in the rack; returns whether that changed.
    pub fn set_in_use<'a>(&self, ids: impl Iterator<Item = &'a str> + Clone) -> bool {
        let mut in_use = self.in_use.borrow_mut();
        if in_use.iter().map(String::as_str).eq(ids.clone()) {
            return false;
        }
        *in_use = ids.map(str::to_string).collect();
        true
    }

    /// Whether `plugin_id` is loaded in the rack.
    pub fn in_use(&self, plugin_id: &str) -> bool {
        self.in_use.borrow().iter().any(|id| id == plugin_id)
    }

    /// Ticks or unticks a row (only rows that can be ticked).
    pub fn toggle(&self, plugin_id: &str) {
        if let Some(row) = self.rows.iter().find(|row| row.id == plugin_id) {
            self.choices.borrow_mut().insert(plugin_id.to_string(), !row.selected);
        }
    }

    /// Ticks or unticks every row that can be.
    pub fn select_all(&self, selected: bool) {
        let mut choices = self.choices.borrow_mut();
        for row in self.rows.iter() {
            choices.insert(row.id.to_string(), selected);
        }
    }

    /// The ticked rows' ids, in order.
    pub fn selected(&self) -> Vec<String> {
        self.rows.iter().filter(|row| row.selected).map(|row| row.id.to_string()).collect()
    }

    /// Rebuilds the rows from the queue, the sample sets and `plugins` (the
    /// scan's); returns the totals.
    pub fn refresh(&self, downloads: &Downloads, plugins: &[PluginInfo]) -> Summary {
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
                detail: curated.map_or("", |curated| curated.description).into(),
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
            let sources = live_keys_packages::sources(curated.id);
            let installed = plugins.iter().any(|plugin| plugin.id == curated.id);
            let get_it = sources.is_some_and(|sources| sources.website_only());
            let mut row = AssetRow {
                id: curated.id.into(),
                section: 1,
                name: curated.alias.into(),
                detail: curated.description.into(),
                state: state(downloads.shown(curated.id), installed),
                get_it,
                ..Default::default()
            };
            progress(&mut row, downloads.shown(curated.id));
            row.selected = selectable(&row) && choices.get(curated.id).copied().unwrap_or(true);
            rows.push(row);
        }
        crate::sync_model(&self.rows, rows);

        let selected: Vec<AssetRow> = self.rows.iter().filter(|row| row.selected).collect();
        let megabytes: u32 = selected.iter().filter_map(|row| sizes.get(row.id.as_str())).sum();
        let plugins = selected.iter().filter(|row| row.section == 1).count();
        let mut parts = Vec::new();
        if megabytes > 0 {
            parts.push(size_text(megabytes));
        }
        match plugins {
            0 => {}
            1 => parts.push("1 plugin".into()),
            n => parts.push(format!("{n} plugins")),
        }
        let selectable_rows = self.rows.iter().filter(selectable).count();
        Summary {
            selected_size: parts.join(" + "),
            selected_count: selected.len() as i32,
            all_selected: selectable_rows > 0 && selected.len() == selectable_rows,
            busy: downloads.active(),
        }
    }
}

/// Whether the first-start popup shows: none of our instruments' samples is
/// installed (plugins don't count: a distribution may ship setBfree), and the
/// user didn't turn it off.
pub fn popup_wanted(downloads: &Downloads, dismissed: bool) -> bool {
    !dismissed && downloads.sets().iter().all(|set| !set.installed)
}

fn state(shown: Option<Shown>, installed: bool) -> AssetState {
    match shown {
        Some(Shown::Waiting) => AssetState::Waiting,
        Some(Shown::Running { .. }) => AssetState::Running,
        Some(Shown::Failed { .. }) => AssetState::Failed,
        None if installed => AssetState::Installed,
        None => AssetState::NotInstalled,
    }
}

fn progress(row: &mut AssetRow, shown: Option<Shown>) {
    (row.progress, row.status) = match shown {
        Some(Shown::Waiting) => (-1.0, "Waiting…".into()),
        Some(Shown::Running { fraction, status }) => (fraction, status.into()),
        Some(Shown::Failed { message, .. }) => (-1.0, message.into()),
        None => (-1.0, "".into()),
    };
}

/// Whether a row has a checkbox.
fn selectable(row: &AssetRow) -> bool {
    // (Every curated plugin has sources: an install or its website.)
    !row.get_it && matches!(row.state, AssetState::NotInstalled | AssetState::Failed)
}
