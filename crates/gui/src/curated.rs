//! The pickers' curated tabs. The instrument picker's Instruments tab: a fixed,
//! curated set of instruments shown as cards, each the one default format
//! variant of its plugin, with an alias, a description, a slot photo and a
//! preset to start from. The audio-effect picker's Effects tab: curated effects
//! in categories ([`CURATED_EFFECTS`]), each one format variant with an alias and
//! a description, starting from the plugin's defaults; the "Sounds and plugins"
//! view lists their packages ([`effect_packages`]).

use live_keys_engine::{Engine, PluginFormat, PluginInfo, PresetInfo};
use slint::{ModelRc, SharedString, VecModel};

use crate::downloads::Downloads;
use crate::{EffectCard, InstrumentCard};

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

/// A curated effect's category: the Effects tab's sections, in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectCategory {
    Eq,
    Dynamics,
    Reverb,
    Delay,
    Modulation,
    Distortion,
}

impl EffectCategory {
    pub const ALL: [EffectCategory; 6] = [
        EffectCategory::Eq,
        EffectCategory::Dynamics,
        EffectCategory::Reverb,
        EffectCategory::Delay,
        EffectCategory::Modulation,
        EffectCategory::Distortion,
    ];

    /// The category chip `index` stands for (`AppState.effect-category`: 0
    /// All, then [`EffectCategory::ALL`]'s order); `None` for All.
    pub fn from_chip(index: i32) -> Option<EffectCategory> {
        usize::try_from(index).ok().and_then(|index| index.checked_sub(1)).and_then(|index| Self::ALL.get(index).copied())
    }

    /// Its section's heading and chip.
    pub fn label(self) -> &'static str {
        match self {
            EffectCategory::Eq => "EQ",
            EffectCategory::Dynamics => "Dynamics",
            EffectCategory::Reverb => "Reverb",
            EffectCategory::Delay => "Delay",
            EffectCategory::Modulation => "Modulation",
            EffectCategory::Distortion => "Distortion",
        }
    }
}

/// One curated audio effect.
pub struct CuratedEffect {
    /// `PluginInfo::id` of the format variant the card inserts.
    pub id: &'static str,
    pub format: PluginFormat,
    /// The card's name, in place of the plugin's own.
    pub alias: &'static str,
    /// The plugin's own name (as the scan reports it), for the search.
    pub name: &'static str,
    /// Who makes it, for the search; the description names it too.
    pub vendor: &'static str,
    pub description: &'static str,
    pub category: EffectCategory,
    /// The drawing in front of its name.
    pub glyph: EffectGlyph,
}

/// The curated effects' drawings (`ui/assets/fx/`), as `FxGlyphs.images` in
/// theme.slint numbers them (`EffectCard.glyph`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectGlyph {
    EqBell,
    EqShelf,
    CompKnee,
    CompMultiband,
    Limiter,
    RevHall,
    RevRoom,
    RevPlate,
    DelayTaps,
    DelaySlap,
    DelaySimple,
    ModChorus,
    ModFlanger,
    ModPhaser,
    Rotary,
    DistClip,
    DistTube,
}

const LSP: &str = "LSP";
const X42: &str = "x42";
const DRAGONFLY: &str = "Dragonfly";
const ZAM: &str = "ZAM";

/// In category order, then in the order their cards show. Each one's package
/// is a recommended one (`live_keys_packages::package`).
pub const CURATED_EFFECTS: &[CuratedEffect] = &[
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/para_equalizer_x8_stereo",
        format: PluginFormat::Lv2,
        alias: "Parametric EQ",
        name: "LSP Parametric Equalizer x8 Stereo",
        vendor: LSP,
        description: "Eight-band parametric equalizer (LSP)",
        category: EffectCategory::Eq,
        glyph: EffectGlyph::EqBell,
    },
    CuratedEffect {
        id: "http://gareus.org/oss/lv2/fil4#stereo",
        format: PluginFormat::Lv2,
        alias: "x42 EQ",
        name: "x42-eq - Parametric Equalizer Stereo",
        vendor: X42,
        description: "Shelves, four bands and low/high cut (x42)",
        category: EffectCategory::Eq,
        glyph: EffectGlyph::EqShelf,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/compressor_stereo",
        format: PluginFormat::Lv2,
        alias: "Compressor",
        name: "LSP Compressor Stereo",
        vendor: LSP,
        description: "Evens out the level (LSP)",
        category: EffectCategory::Dynamics,
        glyph: EffectGlyph::CompKnee,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/mb_compressor_stereo",
        format: PluginFormat::Lv2,
        alias: "Multiband Compressor",
        name: "LSP Multiband Compressor Stereo x8",
        vendor: LSP,
        description: "Compresses up to eight bands apart (LSP)",
        category: EffectCategory::Dynamics,
        glyph: EffectGlyph::CompMultiband,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/limiter_stereo",
        format: PluginFormat::Lv2,
        alias: "Limiter",
        name: "LSP Limiter Stereo",
        vendor: LSP,
        description: "Keeps peaks under a ceiling (LSP)",
        category: EffectCategory::Dynamics,
        glyph: EffectGlyph::Limiter,
    },
    CuratedEffect {
        // The Hall's LV2 URI is the project's page, the others' are URNs.
        id: "https://github.com/michaelwillis/dragonfly-reverb",
        format: PluginFormat::Lv2,
        alias: "Hall Reverb",
        name: "Dragonfly Hall Reverb",
        vendor: DRAGONFLY,
        description: "Concert halls and large spaces (Dragonfly)",
        category: EffectCategory::Reverb,
        glyph: EffectGlyph::RevHall,
    },
    CuratedEffect {
        id: "urn:dragonfly:room",
        format: PluginFormat::Lv2,
        alias: "Room Reverb",
        name: "Dragonfly Room Reverb",
        vendor: DRAGONFLY,
        description: "Small and mid-sized rooms (Dragonfly)",
        category: EffectCategory::Reverb,
        glyph: EffectGlyph::RevRoom,
    },
    CuratedEffect {
        id: "urn:dragonfly:plate",
        format: PluginFormat::Lv2,
        alias: "Plate Reverb",
        name: "Dragonfly Plate Reverb",
        vendor: DRAGONFLY,
        description: "Bright, dense plate reverb (Dragonfly)",
        category: EffectCategory::Reverb,
        glyph: EffectGlyph::RevPlate,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/art_delay_stereo",
        format: PluginFormat::Lv2,
        alias: "Artistic Delay",
        name: "LSP Artistic Delay Stereo",
        vendor: LSP,
        description: "Multi-tap delay in time with the tempo (LSP)",
        category: EffectCategory::Delay,
        glyph: EffectGlyph::DelayTaps,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/slap_delay_stereo",
        format: PluginFormat::Lv2,
        alias: "Slapback Delay",
        name: "LSP Slapback Delay Stereo",
        vendor: LSP,
        description: "Short echoes, as off a nearby wall (LSP)",
        category: EffectCategory::Delay,
        glyph: EffectGlyph::DelaySlap,
    },
    CuratedEffect {
        // Mono: the engine runs one instance per channel.
        id: "urn:zamaudio:ZamDelay",
        format: PluginFormat::Lv2,
        alias: "Simple Delay",
        name: "ZamDelay",
        vendor: ZAM,
        description: "A plain delay with feedback (ZAM)",
        category: EffectCategory::Delay,
        glyph: EffectGlyph::DelaySimple,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/chorus_stereo",
        format: PluginFormat::Lv2,
        alias: "Chorus",
        name: "LSP Chorus Stereo",
        vendor: LSP,
        description: "Thickens and widens the sound (LSP)",
        category: EffectCategory::Modulation,
        glyph: EffectGlyph::ModChorus,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/flanger_stereo",
        format: PluginFormat::Lv2,
        alias: "Flanger",
        name: "LSP Flanger Stereo",
        vendor: LSP,
        description: "Sweeping, jet-like comb filter (LSP)",
        category: EffectCategory::Modulation,
        glyph: EffectGlyph::ModFlanger,
    },
    CuratedEffect {
        id: "http://lsp-plug.in/plugins/lv2/phaser_stereo",
        format: PluginFormat::Lv2,
        alias: "Phaser",
        name: "LSP Phaser Stereo",
        vendor: LSP,
        description: "Swirling phase shifter (LSP)",
        category: EffectCategory::Modulation,
        glyph: EffectGlyph::ModPhaser,
    },
    CuratedEffect {
        id: "http://gareus.org/oss/lv2/b_whirl#simple",
        format: PluginFormat::Lv2,
        alias: "Rotary Speaker",
        name: "x42 Whirl - Rotary Speaker -- Simple",
        vendor: X42,
        description: "Leslie-style rotating speaker (x42 Whirl)",
        category: EffectCategory::Modulation,
        glyph: EffectGlyph::Rotary,
    },
    CuratedEffect {
        id: "vst3:ABCDEF019182FAEB4D62647344697374",
        format: PluginFormat::Vst3,
        alias: "Sledge Distortion",
        name: "Sledge Distortion",
        vendor: "Monolit Beatz",
        description: "Drive, fuzz and saturation (Monolit Beatz)",
        category: EffectCategory::Distortion,
        glyph: EffectGlyph::DistClip,
    },
    CuratedEffect {
        // Mono, like ZamDelay: one instance per channel.
        id: "urn:zamaudio:ZamTube",
        format: PluginFormat::Lv2,
        alias: "Tube Saturation",
        name: "ZamTube",
        vendor: ZAM,
        description: "Valve amplifier warmth (ZAM)",
        category: EffectCategory::Distortion,
        glyph: EffectGlyph::DistTube,
    },
];

/// The Effects tab's sections for `query` (matched on alias, plugin name,
/// vendor, category, description and format) and the category chip
/// (`category`; `None` for All). All: "Pinned" first if any effect matching
/// is pinned (those effects aren't repeated in their categories), then each
/// category with an effect matching, in [`EffectCategory::ALL`]'s order. A
/// category: that section alone, its pinned effects first.
pub fn effect_groups(
    query: &str,
    category: Option<EffectCategory>,
    pinned: &[String],
) -> Vec<(&'static str, Vec<&'static CuratedEffect>)> {
    let is_pinned = |effect: &CuratedEffect| pinned.iter().any(|id| id == effect.id);
    let matching: Vec<&CuratedEffect> = CURATED_EFFECTS
        .iter()
        .filter(|effect| category.is_none_or(|category| effect.category == category))
        .filter(|effect| {
            crate::matches_query(
                &format!(
                    "{} {} {} {} {} {}",
                    effect.alias,
                    effect.name,
                    effect.vendor,
                    effect.category.label(),
                    effect.description,
                    effect.format.label()
                ),
                query,
            )
        })
        .collect();
    let (pinned_effects, others): (Vec<_>, Vec<_>) = matching.into_iter().partition(|effect| is_pinned(effect));
    if let Some(category) = category {
        let effects: Vec<_> = pinned_effects.into_iter().chain(others).collect();
        return if effects.is_empty() { Vec::new() } else { vec![(category.label(), effects)] };
    }
    let mut groups = Vec::new();
    if !pinned_effects.is_empty() {
        groups.push(("Pinned", pinned_effects));
    }
    for category in EffectCategory::ALL {
        let effects: Vec<_> = others.iter().copied().filter(|effect| effect.category == category).collect();
        if !effects.is_empty() {
            groups.push((category.label(), effects));
        }
    }
    groups
}

/// The Effects tab's sections for `query` ([`effect_groups`]) as cards.
/// `plugins` are the installed ones; the others' cards offer to install them
/// (`downloads`).
pub fn effect_sections(
    plugins: &[PluginInfo],
    query: &str,
    category: Option<EffectCategory>,
    pinned: &[String],
    downloads: &Downloads,
) -> Vec<(&'static str, Vec<EffectCard>)> {
    effect_groups(query, category, pinned)
        .into_iter()
        .map(|(title, effects)| {
            let cards = effects
                .into_iter()
                .map(|effect| {
                    let installed = plugins.iter().any(|plugin| plugin.id == effect.id);
                    let mut card = effect_card(effect, installed, pinned.iter().any(|id| id == effect.id));
                    if !installed {
                        downloads.show(&mut card);
                    }
                    card
                })
                .collect();
            (title, cards)
        })
        .collect()
}

/// `effect`'s card, without its install fields (see `Downloads::show`).
pub fn effect_card(effect: &CuratedEffect, installed: bool, pinned: bool) -> EffectCard {
    EffectCard {
        id: effect.id.into(),
        name: effect.alias.into(),
        description: effect.description.into(),
        category: effect.category.label().into(),
        category_index: EffectCategory::ALL.iter().position(|category| *category == effect.category).unwrap_or_default() as i32,
        glyph: effect.glyph as i32,
        info: live_keys_packages::about(effect.id).and_then(|about| about.note).unwrap_or_default().into(),
        format: effect.format.label().into(),
        pinned,
        installed,
        ..Default::default()
    }
}

/// The packages of the curated effects, as the "Sounds and plugins" view lists
/// them: one row per package (installing one effect installs its package's
/// others), in the order their first effect shows. Each with the effects it
/// brings, the first of which stands for the package (its row's id: what the
/// download queue installs and the scan looks for).
pub fn effect_packages() -> Vec<EffectPackage> {
    let mut packages: Vec<EffectPackage> = Vec::new();
    for effect in CURATED_EFFECTS {
        let Some(package) = live_keys_packages::package(effect.id) else { continue };
        match packages.iter_mut().find(|known| known.package == package.name) {
            Some(known) => known.effects.push(effect),
            None => packages.push(EffectPackage { package: package.name, effects: vec![effect] }),
        }
    }
    packages
}

/// A package of curated effects ([`effect_packages`]).
pub struct EffectPackage {
    /// `Package::name`.
    pub package: &'static str,
    /// Its curated effects, in [`CURATED_EFFECTS`]' order.
    pub effects: Vec<&'static CuratedEffect>,
}

impl EffectPackage {
    /// The plugin id standing for the package: its first curated effect's.
    pub fn id(&self) -> &'static str {
        self.effects[0].id
    }

    /// Its row's name.
    pub fn title(&self) -> &'static str {
        match self.package {
            "lsp-plugins" => "LSP Plugins",
            "dragonfly-reverb" => "Dragonfly Reverb",
            "zam-plugins" => "ZAM Plugins",
            "x42-plugins" => "x42 Plugins",
            "x42-whirl" => "x42 Whirl",
            "sledge-distortion" => "Sledge Distortion",
            other => other,
        }
    }

    /// The effects it brings, as the picker names them: "Hall Reverb, Room
    /// Reverb, Plate Reverb".
    pub fn provides(&self) -> String {
        self.effects.iter().map(|effect| effect.alias).collect::<Vec<_>>().join(", ")
    }
}

/// What the "Sounds and plugins" view and its messages call the curated
/// plugin `id` (an instrument's alias, an effect package's title).
pub fn display_name(id: &str) -> Option<&'static str> {
    CURATED.iter().find(|curated| curated.id == id).map(|curated| curated.alias).or_else(|| {
        effect_packages().into_iter().find(|package| package.id() == id).map(|package| package.title())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FxGlyphs.images` (theme.slint) must list the drawings in
    /// `EffectGlyph`'s order: `EffectCard.glyph` indexes it.
    #[test]
    fn glyph_images_follow_the_enum() {
        let theme = include_str!("../ui/theme.slint");
        let start = theme.find("export global FxGlyphs").expect("FxGlyphs in theme.slint");
        let files: Vec<&str> = theme[start..]
            .split("@image-url(\"assets/fx/")
            .skip(1)
            .map(|rest| rest.split(".svg").next().unwrap_or_default())
            .collect();
        for effect in CURATED_EFFECTS {
            let kebab = format!("{:?}", effect.glyph).chars().enumerate().fold(String::new(), |mut name, (i, c)| {
                if c.is_uppercase() && i > 0 {
                    name.push('-');
                }
                name.push(c.to_ascii_lowercase());
                name
            });
            assert_eq!(files.get(effect.glyph as usize), Some(&kebab.as_str()), "{}", effect.alias);
        }
    }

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

    fn names(groups: &[(&str, Vec<&CuratedEffect>)]) -> Vec<(String, Vec<&'static str>)> {
        groups.iter().map(|(title, effects)| (title.to_string(), effects.iter().map(|e| e.alias).collect())).collect()
    }

    #[test]
    fn effect_sections_in_category_order_pinned_first() {
        let all = effect_groups("", None, &[]);
        let titles: Vec<_> = all.iter().map(|(title, _)| *title).collect();
        assert_eq!(titles, ["EQ", "Dynamics", "Reverb", "Delay", "Modulation", "Distortion"]);
        assert_eq!(all.iter().map(|(_, effects)| effects.len()).sum::<usize>(), CURATED_EFFECTS.len());

        // Pinned ones move to a section of their own on top.
        let pinned = vec!["urn:dragonfly:plate".to_string(), "http://lsp-plug.in/plugins/lv2/limiter_stereo".to_string()];
        let groups = effect_groups("", None, &pinned);
        assert_eq!(names(&groups[..1]), [("Pinned".to_string(), vec!["Limiter", "Plate Reverb"])]);
        assert_eq!(names(&groups[3..4]), [("Reverb".to_string(), vec!["Hall Reverb", "Room Reverb"])]);
        // Pinned but not matching: no Pinned section.
        assert_eq!(names(&effect_groups("chorus", None, &pinned)), [("Modulation".to_string(), vec!["Chorus"])]);
        // A category chip: its section alone, its pinned ones first.
        assert_eq!(
            names(&effect_groups("", Some(EffectCategory::Reverb), &pinned)),
            [("Reverb".to_string(), vec!["Plate Reverb", "Hall Reverb", "Room Reverb"])]
        );
        assert_eq!(EffectCategory::from_chip(0), None);
        assert_eq!(EffectCategory::from_chip(3), Some(EffectCategory::Reverb));
        assert_eq!(EffectCategory::from_chip(7), None);
    }

    #[test]
    fn effect_search_across_categories() {
        // By category: the whole section.
        assert_eq!(
            names(&effect_groups("reverb", None, &[])),
            [("Reverb".to_string(), vec!["Hall Reverb", "Room Reverb", "Plate Reverb"])]
        );
        // By vendor, across sections; by the plugin's own name.
        assert_eq!(
            names(&effect_groups("zam", None, &[])),
            [("Delay".to_string(), vec!["Simple Delay"]), ("Distortion".to_string(), vec!["Tube Saturation"])]
        );
        assert_eq!(names(&effect_groups("whirl", None, &[])), [("Modulation".to_string(), vec!["Rotary Speaker"])]);
        // Combined with a chip.
        assert_eq!(names(&effect_groups("zam", Some(EffectCategory::Delay), &[])), [("Delay".to_string(), vec!["Simple Delay"])]);
        assert!(effect_groups("lsp", Some(EffectCategory::Reverb), &[]).is_empty());
        assert!(effect_groups("no such effect", None, &[]).is_empty());
    }

    /// Every curated effect can be installed: its package is a recommended
    /// one, with a name for its source lines, and is listed once.
    #[test]
    fn curated_effects_have_packages() {
        for effect in CURATED_EFFECTS {
            assert!(live_keys_packages::package(effect.id).is_some(), "{}: no package", effect.id);
            assert!(live_keys_packages::about(effect.id).is_some(), "{}: no About", effect.id);
            assert_eq!(CURATED_EFFECTS.iter().filter(|other| other.id == effect.id).count(), 1, "{}", effect.id);
        }
        let packages = effect_packages();
        let titles: Vec<_> = packages.iter().map(EffectPackage::title).collect();
        assert_eq!(titles, ["LSP Plugins", "x42 Plugins", "Dragonfly Reverb", "ZAM Plugins", "x42 Whirl", "Sledge Distortion"]);
    }
}
