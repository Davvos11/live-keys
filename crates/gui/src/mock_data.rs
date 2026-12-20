//! Writes `ui/mock_data.slint`: the UI state of a running session, as Slint
//! literals, which `AppState` and `ParamsWindow` fall back to in the editor's
//! preview (`Platform.uses-mock-data`). Run the app with `LIVE_KEYS_MOCK_DATA=1`
//! (or a path instead of `1`), set up what the preview should show, and quit: the
//! file is written on exit.

use std::fmt::Write;
use std::path::PathBuf;

use slint::{ComponentHandle, Model, ModelRc, SharedString};

use crate::{
    AppState, AppWindow, SettingsWindow, SoundsAndPlugins, AssetRow, AssetState, DiscoveredPlugin, EffectRow, EffectControl, LearnParamRow, MidiDeviceRow, MidiInputRow, SurfaceControlView, SurfaceView, ParamRow, PickerRow, InstrumentCard, EffectCard, EffectSection, PresetRow,
    SceneRow, SlotState, PanelCell, DrawbarCell, PanelPoolRow, LearnControl, LearnLevel, ColourPair,
    LearnTargetRow,
};

/// Where to write the mock data, if asked to.
pub fn requested_path() -> Option<PathBuf> {
    let value = std::env::var_os("LIVE_KEYS_MOCK_DATA")?;
    Some(if value == "1" {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/mock_data.slint"))
    } else {
        PathBuf::from(value)
    })
}

/// A value as a Slint literal.
trait ToSlint {
    fn write_slint(&self, out: &mut String, indent: usize);
}

impl ToSlint for SharedString {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        out.push('"');
        for c in self.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                c => out.push(c),
            }
        }
        out.push('"');
    }
}

impl ToSlint for i32 {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        let _ = write!(out, "{self}");
    }
}

impl ToSlint for f32 {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        // Display never uses exponents; Slint has no literal for NaN/infinity.
        let value = if self.is_finite() { *self } else { 0.0 };
        let _ = write!(out, "{value}");
    }
}

impl ToSlint for slint::Color {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        let _ = write!(out, "#{:02x}{:02x}{:02x}{:02x}", self.red(), self.green(), self.blue(), self.alpha());
    }
}

impl ToSlint for bool {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        out.push_str(if *self { "true" } else { "false" });
    }
}

impl<T: ToSlint + Clone + 'static> ToSlint for ModelRc<T> {
    fn write_slint(&self, out: &mut String, indent: usize) {
        if self.row_count() == 0 {
            out.push_str("[]");
            return;
        }
        out.push_str("[\n");
        for row in self.iter() {
            pad(out, indent + 1);
            row.write_slint(out, indent + 1);
            out.push_str(",\n");
        }
        pad(out, indent);
        out.push(']');
    }
}

fn pad(out: &mut String, indent: usize) {
    out.push_str(&"    ".repeat(indent));
}

/// Implements [`ToSlint`] for a struct the UI defines, as an anonymous struct
/// literal of the listed fields (Rust's snake_case names become Slint's
/// kebab-case). A field missing from the list is left at its default.
macro_rules! slint_struct {
    ($ty:ident { $($field:ident),* $(,)? }) => {
        impl ToSlint for $ty {
            fn write_slint(&self, out: &mut String, indent: usize) {
                out.push_str("{\n");
                $(
                    pad(out, indent + 1);
                    out.push_str(&stringify!($field).replace('_', "-"));
                    out.push_str(": ");
                    self.$field.write_slint(out, indent + 1);
                    out.push_str(",\n");
                )*
                pad(out, indent);
                out.push('}');
            }
        }
    };
}

slint_struct!(PickerRow { id, name, format, pinned, after_pinned });
slint_struct!(InstrumentCard {
    id, name, description, info, format, artwork, pinned, installed, install_label, installing, install_status, install_progress, presets,
    preset_ids, preset_index,
});
slint_struct!(EffectCard {
    id, name, description, category, category_index, glyph, info, format, pinned, installed, install_label, installing, install_status,
    install_progress, install_error,
});
slint_struct!(EffectSection { title, cards });
slint_struct!(DiscoveredPlugin { name, kind });
slint_struct!(AssetRow { id, section, name, detail, credit, info, provides, size, state, progress, status, selected, get_it, can_remove, remove_note });

impl ToSlint for AssetState {
    fn write_slint(&self, out: &mut String, _indent: usize) {
        out.push_str(match self {
            AssetState::NotInstalled => "AssetState.not-installed",
            AssetState::Installed => "AssetState.installed",
            AssetState::Waiting => "AssetState.waiting",
            AssetState::Running => "AssetState.running",
            AssetState::Failed => "AssetState.failed",
            AssetState::Removing => "AssetState.removing",
        });
    }
}
slint_struct!(ParamRow {
    param_id, name, heading, kind, min_value, max_value, steps, logarithmic, value, text, choices,
    choice_values, choice_index,
});
slint_struct!(PresetRow { name, user, pinned, after_pinned, current });
slint_struct!(EffectRow {
    key, name, gui_supported, gui_open, params_open, graph, display, preset_name, preset_user, preset_changed, controls,
});
slint_struct!(EffectControl { label, position, default_position, text, steps, learn, modulated, mod_low, mod_high, mod_value });
slint_struct!(LearnParamRow { name, place });
slint_struct!(MidiDeviceRow { name, checked, available });
slint_struct!(MidiInputRow { summary, devices });
slint_struct!(SurfaceControlView {
    kind, label, x, y, width, height, value, pressed, moving, mapped, selected, waiting, target, hidden, active,
});
slint_struct!(LearnControl { selected, label, detail, kind, takeover, pass_through, feedback, palette, palette_colours });
slint_struct!(ColourPair { unlit, lit });
slint_struct!(LearnLevel { position, text });
slint_struct!(LearnTargetRow {
    name, place, chip, greyed, mode, from, to, from_text, to_text, levels, value, value_text, velocity, light_follows, invert_light,
    light_colour, lit_value, kept,
    can_keep_with_scene, panel,
});
slint_struct!(SurfaceView { name, device, known, connected, width, height, controls, pages, page, variant, driver, driver_on });
slint_struct!(SceneRow { name, current, changed });
slint_struct!(PanelCell {
    widget, label, text, position, default_position, steps, on, choices, index, default_index, value_text, modulated,
    mod_low, mod_high, mod_value,
});
slint_struct!(DrawbarCell { label, colour, level });
slint_struct!(PanelPoolRow { index, name, cell });
slint_struct!(SlotState {
    artwork, muted, transpose, closed_name, drawbars, cells, pool, instrument, status, midi_effects, audio_effects, midi_inputs, midi_channel, note_low,
    note_high, velocity_low, velocity_high, volume_db, cell_learn, drawbar_learn, volume_learn, mute_learn,
    transpose_learn,
});

/// One `out property` of the `MockData` global.
fn property(out: &mut String, ty: &str, name: &str, value: &dyn ToSlint) {
    let _ = write!(out, "    out property <{ty}> {name}: ");
    value.write_slint(out, 1);
    out.push_str(";\n");
}

/// The mock data file for the window's current state; `params_window` is a
/// plugin's name and parameter rows, for previewing `ParamsWindow`.
pub fn generate(app: &AppWindow, settings: &SettingsWindow, params_window: (SharedString, ModelRc<ParamRow>)) -> String {
    let state = app.global::<AppState>();
    let mut out = String::from(
        "// Generated from a running session by `LIVE_KEYS_MOCK_DATA=1 cargo run -p live-keys-gui`\n\
         // (see `src/mock_data.rs`), for the editor's preview: `AppState` and `ParamsWindow` fall\n\
         // back to these when `Platform.uses-mock-data`. Regenerate rather than edit by hand.\n\n\
         import { PickerRow, InstrumentCard, EffectCard, EffectSection, ParamRow, PresetRow, EffectRow, MidiDeviceRow, MidiInputRow, \
         SceneRow, SlotState, SurfaceView, SurfaceControlView, LearnControl, LearnTargetRow, PanelPoolRow, LearnParamRow, AssetRow, AssetState, DiscoveredPlugin } \
         from \"types.slint\";\n\n\
         export global MockData {\n",
    );
    property(&mut out, "[string]", "audio-devices", &state.get_audio_devices());
    property(&mut out, "int", "selected-audio-index", &state.get_selected_audio_index());
    property(&mut out, "[MidiInputRow]", "midi-inputs", &state.get_midi_inputs());
    property(&mut out, "[SurfaceView]", "surfaces", &state.get_surfaces());
    property(&mut out, "int", "selected-slot", &state.get_selected_slot());
    property(&mut out, "[MidiDeviceRow]", "surface-devices", &state.get_surface_devices());
    property(&mut out, "string", "surface-summary", &state.get_surface_summary());
    property(&mut out, "bool", "learning", &state.get_learning());
    property(&mut out, "LearnControl", "learn-control", &state.get_learn_control());
    property(&mut out, "[LearnTargetRow]", "learn-rows", &state.get_learn_rows());
    property(&mut out, "[LearnParamRow]", "learn-param-rows", &state.get_learn_param_rows());
    property(&mut out, "int", "learn-param-count", &state.get_learn_param_count());
    property(&mut out, "[SceneRow]", "scene-rows", &state.get_scene_rows());
    property(&mut out, "int", "scene-count", &state.get_scene_count());
    property(&mut out, "string", "current-scene", &state.get_current_scene());
    property(&mut out, "string", "scene-status", &state.get_scene_status());
    property(&mut out, "string", "scene-target-name", &state.get_scene_target_name());
    property(&mut out, "[string]", "default-plugin-folders", &settings.get_default_plugin_folders());
    property(&mut out, "[string]", "extra-plugin-folders", &settings.get_extra_plugin_folders());
    property(&mut out, "[DiscoveredPlugin]", "discovered-plugins", &settings.get_discovered_plugins());
    property(&mut out, "[PickerRow]", "picker-rows", &state.get_picker_rows());
    property(&mut out, "[InstrumentCard]", "picker-cards", &state.get_picker_cards());
    property(&mut out, "[EffectSection]", "picker-effect-sections", &state.get_picker_effect_sections());
    // Settings' rows: every one (the popup's are some of them).
    let sounds = settings.global::<SoundsAndPlugins>();
    property(&mut out, "[AssetRow]", "asset-rows", &sounds.get_rows());
    property(&mut out, "string", "asset-selected-size", &sounds.get_selected_size());
    property(&mut out, "int", "asset-selected-count", &sounds.get_selected_count());
    property(&mut out, "bool", "asset-all-selected", &sounds.get_all_selected());
    property(&mut out, "bool", "asset-busy", &sounds.get_busy());
    property(&mut out, "string", "asset-queue", &sounds.get_queue());
    property(&mut out, "string", "asset-samples-folder", &sounds.get_samples_folder());
    property(&mut out, "[SlotState]", "slots", &state.get_slots());
    property(&mut out, "int", "preset-browser-key", &state.get_preset_browser_key());
    property(&mut out, "[PresetRow]", "preset-rows", &state.get_preset_rows());
    property(&mut out, "int", "preset-count", &state.get_preset_count());
    property(&mut out, "string", "preset-query", &state.get_preset_query());
    property(&mut out, "[string]", "param-search-rows", &state.get_param_search_rows());
    property(&mut out, "int", "param-search-count", &state.get_param_search_count());
    property(&mut out, "[PanelPoolRow]", "effect-control-pool", &state.get_effect_control_pool());
    property(&mut out, "[EffectRow]", "master-effects", &state.get_master_effects());
    property(&mut out, "float", "master-volume-db", &state.get_master_volume_db());
    property(&mut out, "int", "master-transpose", &state.get_master_transpose());
    property(&mut out, "int", "metronome-bpm", &state.get_metronome_bpm());
    property(&mut out, "string", "params-window-name", &params_window.0);
    property(&mut out, "[ParamRow]", "params-window-params", &params_window.1);
    out.push_str("}\n");
    out
}
