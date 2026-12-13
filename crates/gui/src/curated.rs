//! The instrument picker's Instruments tab: a fixed, curated set of instruments
//! shown as cards, each the one default format variant of its plugin, with an
//! alias, a description, a slot photo and a preset to start from.

use live_keys_engine::{Engine, PluginFormat, PluginInfo, PresetInfo};
use slint::{ModelRc, SharedString, VecModel};

use crate::InstrumentCard;
use crate::downloads::Downloads;

/// One curated instrument.
pub struct Curated {
    /// `PluginInfo::id` of the format variant the card loads.
    pub id: &'static str,
    pub format: PluginFormat,
    /// The card's name, in place of the plugin's own.
    pub alias: &'static str,
    pub description: &'static str,
    /// The photo and tint, as numbered by the UI's `Artwork` (see
    /// `slot_view::artwork`).
    pub artwork: i32,
    /// The preset selected at first, if the plugin has one of that name.
    pub default_preset: Option<&'static str>,
}

/// In the order the cards show (pinned ones go first).
pub const CURATED: &[Curated] = &[
    Curated {
        id: "builtin:piano",
        format: PluginFormat::Builtin,
        alias: "Grand Piano",
        description: "Salamander concert grand, or an upright",
        artwork: 1,
        default_preset: Some("Concert Grand"),
    },
    Curated {
        id: "builtin:epiano",
        format: PluginFormat::Builtin,
        alias: "Electric Piano",
        description: "Modelled tine and reed pianos",
        artwork: 2,
        default_preset: Some("Tine Classic"),
    },
    Curated {
        id: "http://gareus.org/oss/lv2/b_synth",
        format: PluginFormat::Lv2,
        alias: "setBfree Organ",
        description: "Drawbar organ with a rotary speaker",
        artwork: 3,
        default_preset: None,
    },
    Curated {
        id: "clap:org.surge-synth-team.surge-xt",
        format: PluginFormat::Clap,
        alias: "Surge XT",
        description: "Hybrid subtractive synthesizer",
        artwork: 4,
        default_preset: Some("Init Saw"),
    },
    Curated {
        id: "clap:audio.vital.synth",
        format: PluginFormat::Clap,
        alias: "Vital",
        description: "Spectral warping wavetable synth",
        artwork: 4,
        default_preset: None,
    },
    Curated {
        id: "builtin:strings",
        format: PluginFormat::Builtin,
        alias: "Strings",
        description: "Orchestral strings (VSCO 2)",
        artwork: 5,
        default_preset: Some("String Section"),
    },
    Curated {
        id: "builtin:brass",
        format: PluginFormat::Builtin,
        alias: "Brass",
        description: "Trumpets, horns, trombones and tuba (VSCO 2)",
        artwork: 7,
        default_preset: Some("Brass Section"),
    },
    Curated {
        id: "builtin:woodwinds",
        format: PluginFormat::Builtin,
        alias: "Woodwinds",
        description: "Flutes, oboe, clarinet and bassoon (VSCO 2)",
        artwork: 8,
        default_preset: Some("Woodwind Choir"),
    },
    Curated {
        id: "builtin:saxophones",
        format: PluginFormat::Builtin,
        alias: "Saxophones",
        description: "Alto, tenor and baritone sax section",
        artwork: 10,
        default_preset: Some("Sax Section"),
    },
    Curated {
        id: "builtin:mallets",
        format: PluginFormat::Builtin,
        alias: "Mallets",
        description: "Vibraphone, marimba, bells and timpani (VCSL)",
        artwork: 9,
        default_preset: Some("Vibraphone"),
    },
    Curated {
        id: "builtin:bass",
        format: PluginFormat::Builtin,
        alias: "Bass",
        description: "Fingered and picked electric, upright and bowed basses",
        artwork: 11,
        default_preset: Some("Fingered Bass"),
    },
];

/// The cards matching `query` (on alias, description and format), pinned ones
/// first. `plugins` are the installed ones; the others' cards say so, and offer
/// to install them (`downloads`), as do built-ins whose samples aren't
/// downloaded. A plugin's presets come from `presets` (asked only for
/// installed plugins; `None` while listing them would be slow).
pub fn cards(
    plugins: &[PluginInfo],
    query: &str,
    pinned: &[String],
    downloads: &Downloads,
    mut presets: impl FnMut(&Curated) -> Option<Vec<PresetInfo>>,
) -> Vec<InstrumentCard> {
    let matching = CURATED.iter().filter(|curated| {
        crate::matches_query(
            &format!("{} {} {}", curated.alias, curated.description, curated.format.label()),
            query,
        )
    });
    let (pinned_cards, others): (Vec<_>, Vec<_>) =
        matching.partition(|curated| pinned.iter().any(|id| id == curated.id));
    pinned_cards
        .into_iter()
        .chain(others)
        .map(|curated| {
            let installed = plugins.iter().any(|plugin| plugin.id == curated.id)
                && downloads.samples_installed(curated.id) != Some(false);
            let presets = if installed { presets(curated) } else { Some(Vec::new()) };
            let mut card = card(curated, installed, pinned.iter().any(|id| id == curated.id), presets.as_deref());
            if !installed {
                downloads.show(&mut card);
            }
            card
        })
        .collect()
}

/// The preset id of a card's default preset while its presets aren't listed
/// (`InstrumentCard.presets-pending`): inserting it looks the preset up
/// ([`preset_id`]).
const DEFAULT_PRESET: &str = "curated:default";

/// `curated`'s card. Without presets to list, the dropdown has one entry,
/// "Default" (no preset applied, id ""); with `presets` `None` (not listed
/// yet), one for the default preset (see [`DEFAULT_PRESET`]).
fn card(curated: &Curated, installed: bool, pinned: bool, presets: Option<&[PresetInfo]>) -> InstrumentCard {
    let mut card = InstrumentCard {
        id: curated.id.into(),
        name: curated.alias.into(),
        description: curated.description.into(),
        info: live_keys_packages::about(curated.id).and_then(|about| about.note).unwrap_or_default().into(),
        format: curated.format.label().into(),
        artwork: curated.artwork,
        pinned,
        installed,
        ..Default::default()
    };
    match presets {
        Some(presets) => set_presets(&mut card, curated, presets),
        None => {
            let (name, id) = match curated.default_preset {
                Some(name) => (name, DEFAULT_PRESET),
                None => ("Default", ""),
            };
            card.presets = ModelRc::new(VecModel::from(vec![SharedString::from(name)]));
            card.preset_ids = ModelRc::new(VecModel::from(vec![SharedString::from(id)]));
            card.presets_pending = true;
        }
    }
    card
}

/// Fills `card`'s dropdown with `presets`, the default one selected.
fn set_presets(card: &mut InstrumentCard, curated: &Curated, presets: &[PresetInfo]) {
    let (names, ids): (Vec<SharedString>, Vec<SharedString>) = if presets.is_empty() {
        (vec!["Default".into()], vec![SharedString::new()])
    } else {
        presets.iter().map(|preset| (preset.name.as_str().into(), preset.id.as_str().into())).unzip()
    };
    card.preset_index = curated
        .default_preset
        .and_then(|name| presets.iter().position(|preset| preset.name == name))
        .unwrap_or(0) as i32;
    card.presets = ModelRc::new(VecModel::from(names));
    card.preset_ids = ModelRc::new(VecModel::from(ids));
    card.presets_pending = false;
}

/// Lists the presets of `card` (pending, see [`card`]): its dropdown opens.
pub fn list_presets(engine: &Engine, card: &mut InstrumentCard) {
    let Some(curated) = CURATED.iter().find(|curated| curated.id == card.id.as_str()) else { return };
    set_presets(card, curated, &engine.plugin_presets(curated.format, curated.id));
}

/// `curated`'s presets as the engine lists them, or `None` if that would be
/// slow (see `Engine::plugin_presets_listed`).
pub fn presets(engine: &Engine, curated: &Curated) -> Option<Vec<PresetInfo>> {
    engine
        .plugin_presets_listed(curated.format, curated.id)
        .then(|| engine.plugin_presets(curated.format, curated.id))
}

/// The preset to apply for a card's `preset_id` of plugin `plugin_id`: its
/// default preset's, looked up now, for [`DEFAULT_PRESET`].
pub fn preset_id(engine: &Engine, plugin_id: &str, preset_id: &str) -> String {
    if preset_id != DEFAULT_PRESET {
        return preset_id.to_string();
    }
    CURATED
        .iter()
        .find(|curated| curated.id == plugin_id)
        .and_then(|curated| {
            let name = curated.default_preset?;
            engine
                .plugin_presets(curated.format, curated.id)
                .into_iter()
                .find(|preset| preset.name == name)
        })
        .map(|preset| preset.id)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A renamed shipped preset would silently fall back to the first.
    #[test]
    fn builtin_default_presets_exist() {
        let host = live_keys_builtin::BuiltinHost::new();
        for curated in CURATED.iter().filter(|c| c.format == PluginFormat::Builtin) {
            let presets = host.presets(curated.id);
            if let Some(name) = curated.default_preset {
                assert!(presets.iter().any(|p| p.name == name), "{}: no preset {name}", curated.id);
            }
        }
    }
}
