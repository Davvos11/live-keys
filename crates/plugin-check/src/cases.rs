//! Every class of plugin this host has met a quirk of, one representative each.
//! Add a case when a new kind of plugin turns up a new problem.

use std::time::Duration;

pub enum Role {
    Instrument,
    /// After [`crate::SOURCE`] in the audio section.
    AudioEffect,
    /// In front of [`crate::SOURCE`] in the MIDI section.
    MidiEffect,
}

/// What resizing the plugin's GUI window should do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Resize {
    /// The plugin's widget fills the resized window.
    Follows,
    /// The widget keeps its size.
    Fixed,
    /// The plugin owns its window (External UI); the host can't resize it.
    NotByHost,
    /// No GUI the host can show.
    NoGui,
}

pub enum Target {
    Min,
    Max,
}

/// A parameter to set (by exact name) and read back.
pub struct ParamCheck {
    pub name: &'static str,
    pub target: Target,
    /// Setting it should make a note at least this many dB quieter (a volume
    /// at its minimum): proof the change reached the DSP, not just our records.
    pub quieter_db: Option<f32>,
}

pub struct Case {
    pub name: &'static str,
    pub plugin: &'static str,
    /// What's special about this class of plugin.
    pub quirks: &'static str,
    pub role: Role,
    /// A note should be heard.
    pub sound: bool,
    pub param: Option<ParamCheck>,
    pub resize: Resize,
    /// The GUI talks to the DSP through atoms, both ways.
    pub atoms: bool,
    /// It has an inline display (Ardour's LV2 extension) that draws something,
    /// and asks to be redrawn (`queue_draw`) after a note or parameter change.
    pub inline_display: bool,
    /// Its GUI shows control outputs (meters) the host must send it
    /// (`ui:floatProtocol`): while a note plays through it, the GUI should be
    /// sent values that change.
    pub meters: bool,
    /// Time to let the plugin get ready before playing.
    pub warmup: Duration,
}

const fn param(name: &'static str, target: Target, quieter_db: Option<f32>) -> Option<ParamCheck> {
    Some(ParamCheck { name, target, quieter_db })
}

const NO_WAIT: Duration = Duration::ZERO;

pub const CASES: &[Case] = &[
    Case {
        name: "builtin-piano",
        plugin: "builtin:piano",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the Salamander samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-strings",
        plugin: "builtin:strings",
        quirks: "our own instrument (live-keys-builtin): streamed, looped samples, no GUI of its own, \
                 needs the VSCO 2 strings downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-brass",
        plugin: "builtin:brass",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the VSCO 2 brass and War Tuba samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-woodwinds",
        plugin: "builtin:woodwinds",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the VSCO 2 woodwinds samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-mallets",
        plugin: "builtin:mallets",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the VCSL mallets (one-shot bars, a damped vibraphone) samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-saxophones",
        plugin: "builtin:saxophones",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the Weresax, Bear Sax and VCSL tenor samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-bass",
        plugin: "builtin:bass",
        quirks: "our own instrument (live-keys-builtin): streamed samples, no GUI of its own, \
                 needs the Black And Blue Basses and Meatbass samples downloaded",
        role: Role::Instrument,
        sound: true,
        param: param("Brightness", Target::Min, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "builtin-epiano",
        plugin: "builtin:epiano",
        quirks: "our own modelled instrument (live-keys-builtin): nothing to load, no GUI of its own",
        role: Role::Instrument,
        sound: true,
        param: param("Bark", Target::Max, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-plain",
        plugin: "http://drobilla.net/plugins/mda/EPiano",
        quirks: "LV2 baseline: control ports only, no state, no GUI",
        role: Role::Instrument,
        sound: true,
        param: param("Envelope Decay", Target::Max, None),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-x11-juce",
        plugin: "https://surge-synthesizer.github.io/lv2/surge-xt",
        quirks: "JUCE X11 UI with instance access: its ui:resize takes the UI handle, it reads the \
                 instance while closing, no control ports, an atom output",
        role: Role::Instrument,
        sound: true,
        param: None,
        resize: Resize::Follows,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-atom-gui",
        plugin: "http://gareus.org/oss/lv2/b_synth",
        quirks: "no control ports at all: GUI and DSP talk only through atoms (setBfree)",
        role: Role::Instrument,
        sound: true,
        param: None,
        resize: Resize::Follows,
        atoms: true,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-external-ui",
        plugin: "http://tytel.org/helm",
        quirks: "External UI owning its window (JUCE; wedges if closed while starting up)",
        role: Role::Instrument,
        sound: true,
        param: param("volume", Target::Min, Some(20.0)),
        resize: Resize::NotByHost,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-lsp",
        plugin: "http://lsp-plug.in/plugins/lv2/sampler_mono",
        quirks: "LSP toolkit X11 UI; a sampler, silent without samples",
        role: Role::Instrument,
        sound: false,
        param: param("Output gain", Target::Min, None),
        resize: Resize::Follows,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-audio-effect",
        plugin: "http://gareus.org/oss/lv2/fil4#stereo",
        quirks: "audio effect with a robtk X11 UI fed through its atom ports (x42-eq); its UI \
                 leaves GLib thread-local data behind, so UI binaries must never be unloaded",
        role: Role::AudioEffect,
        sound: true,
        param: param("Gain", Target::Min, Some(12.0)),
        resize: Resize::Follows,
        atoms: true,
        inline_display: true,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-inline-display",
        plugin: "http://gareus.org/oss/lv2/darc#stereo",
        quirks: "inline display that only takes the snapshot it draws while the host offers \
                 queue_draw (x42-comp); a thin bar, not a square",
        role: Role::AudioEffect,
        sound: true,
        param: param("Ratio", Target::Max, None),
        resize: Resize::Follows,
        atoms: false,
        inline_display: true,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-lsp-effect",
        plugin: "http://lsp-plug.in/plugins/lv2/compressor_stereo",
        quirks: "LSP audio effect whose GUI meters are control output ports: the host has to \
                 send their values (ui:floatProtocol), or the meters stay empty while its \
                 graph (atoms) still moves",
        role: Role::AudioEffect,
        sound: true,
        param: param("Output gain", Target::Min, Some(20.0)),
        resize: Resize::Follows,
        atoms: false,
        inline_display: true,
        meters: true,
        warmup: NO_WAIT,
    },
    Case {
        name: "lv2-midi-effect",
        plugin: "http://gareus.org/oss/lv2/midifilter#miditranspose",
        quirks: "LV2 MIDI effect: MIDI in, MIDI out to the instrument (transposing out of range \
                 silences it)",
        role: Role::MidiEffect,
        sound: true,
        param: param("Transpose", Target::Min, Some(20.0)),
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "vst3-juce",
        plugin: "vst3:ABCDEF019182FAEB566D624153675854",
        quirks: "JUCE VST3 (Surge XT): editor on the main thread with its run loop, MIDI CCs as \
                 parameters, state applied asynchronously",
        role: Role::Instrument,
        sound: true,
        param: param("Global Volume", Target::Min, Some(20.0)),
        resize: Resize::Follows,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "vst3-juce-effect",
        plugin: "vst3:ABCDEF019182FAEB4D62647344697374",
        quirks: "JUCE VST3 effect (Sledge Distortion): fixed size (canResize false), yet resizes \
                 itself through resizeView (its display-scale setting), so the window's pinned \
                 size has to move along (not checked here: it takes clicks in its settings)",
        role: Role::AudioEffect,
        sound: true,
        param: param("Output Gain", Target::Min, None),
        resize: Resize::Fixed,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "vst3-lsp-effect",
        plugin: "vst3:647370206B31732020202020756E7363",
        quirks: "LSP: a controller apart from its processor, talking over IConnectionPoint \
                 with host-made IMessages (its GUI asks for meters and graphs that way; \
                 without them it shows nothing of the audio)",
        role: Role::AudioEffect,
        sound: true,
        param: param("Output gain", Target::Min, Some(20.0)),
        resize: Resize::Follows,
        atoms: false,
        inline_display: false,
        meters: true,
        warmup: NO_WAIT,
    },
    Case {
        name: "vst3-hise",
        plugin: "vst3:ABCDEF019182FAEB4162636441626364",
        quirks: "HISE VST3 (OT P1ANO S): loads its samples only while processing runs",
        role: Role::Instrument,
        sound: true,
        param: param("Bypass", Target::Max, None),
        resize: Resize::Fixed,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: Duration::from_secs(10),
    },
    Case {
        name: "vst3-midi-effect",
        plugin: "vst3:4B6579626F6172644D6972726F727272",
        quirks: "VST3 MIDI effect (JUCE): found by probing its buses, MIDI out as events, no editor",
        role: Role::MidiEffect,
        sound: true,
        param: None,
        resize: Resize::NoGui,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "clap-juce",
        plugin: "clap:org.surge-synth-team.surge-xt",
        quirks: "JUCE CLAP (Surge XT, clap-juce-extensions): GUI on the host's timers and fds, \
                 notes as CLAP events and CCs as MIDI, preset discovery, every default reported as 0",
        role: Role::Instrument,
        sound: true,
        param: param("Global Volume", Target::Min, Some(20.0)),
        resize: Resize::Follows,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "clap-vital",
        plugin: "clap:audio.vital.synth",
        quirks: "Vital's CLAP: an OpenGL GUI that can't be resized by dragging its window",
        role: Role::Instrument,
        sound: true,
        param: param("Volume", Target::Min, Some(20.0)),
        resize: Resize::Fixed,
        atoms: false,
        inline_display: false,
        meters: false,
        warmup: NO_WAIT,
    },
    Case {
        name: "clap-lsp",
        plugin: "clap:in.lsp-plug.compressor_stereo",
        quirks: "LSP toolkit CLAP audio effect: plain-valued dB parameters; its GUI knows its \
                 size only once embedded, and can't be resized by the host",
        role: Role::AudioEffect,
        sound: true,
        param: param("Output gain", Target::Min, Some(40.0)),
        resize: Resize::Fixed,
        atoms: false,
        inline_display: false,
        meters: true,
        warmup: NO_WAIT,
    },
];
