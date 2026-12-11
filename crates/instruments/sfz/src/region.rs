//! A region: one sample (or generator) with the conditions that play it and how
//! it sounds, built from the opcodes of its `<global>`, `<master>`, `<group>` and
//! `<region>` headers, in that order.

use live_keys_dsp::{Dahdsr, FilterMode};

/// What makes a region play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// On note-on (the default).
    Attack,
    /// On note-off, or, if the sustain pedal is down then (and `sustain_sw` is on),
    /// when the pedal lifts. With `rt_decay`.
    Release,
    /// On note-off, whatever the pedal does (key-up noises).
    ReleaseKey,
    /// On note-on when no other key is held.
    First,
    /// On note-on while another key is held.
    Legato,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMode {
    /// Plays to the end, stops on note-off after its release.
    NoLoop,
    /// Plays to the end whatever happens; note-offs are ignored.
    OneShot,
    /// Loops between `loop_start` and `loop_end` until the voice ends.
    Continuous,
    /// Loops while the note is held, then plays on to the end.
    Sustain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffMode {
    /// A few milliseconds' fade.
    Fast,
    /// The region's own release.
    Normal,
    /// `off_time`.
    Time,
}

/// What a controller (`*_onccN`) modulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Multiplies the gain by depth/100 × curve (so `amplitude_oncc7=100` with
    /// CC 7 at 0 is silent).
    Amplitude,
    /// dB, added.
    Volume,
    /// −100..100, added.
    Pan,
    /// −100..100, added.
    Width,
    /// −100..100, added (to pan, after width).
    Position,
    /// Cents, added.
    Pitch,
    /// %, added to `amp_veltrack` at note-on.
    AmpVeltrack,
    /// Frames, added to `offset` at note-on.
    Offset,
    /// Seconds (sustain: %), added to the amplitude envelope at note-on.
    EgDelay,
    EgAttack,
    EgHold,
    EgDecay,
    EgSustain,
    EgRelease,
    /// Cents, added to the filter cutoff.
    Cutoff,
    /// dB, added.
    Resonance,
    /// dB, added to `fil_gain` (shelves and peaking filters).
    FilGain,
    /// Cents, added to the envelope's depth.
    FilEgDepth,
    PitchEgDepth,
    /// Added to an LFO's depth (dB for amplitude, cents otherwise) or rate (Hz).
    AmpLfoDepth,
    AmpLfoFreq,
    FilLfoDepth,
    FilLfoFreq,
    PitchLfoDepth,
    PitchLfoFreq,
}

impl Target {
    /// Whether a change is followed while the voice plays, rather than read once
    /// at note-on.
    pub fn is_live(self) -> bool {
        !matches!(
            self,
            Target::AmpVeltrack
                | Target::Offset
                | Target::EgDelay
                | Target::EgAttack
                | Target::EgHold
                | Target::EgDecay
                | Target::EgSustain
                | Target::EgRelease
        )
    }

    fn from_name(name: &str) -> Option<Target> {
        Some(match name {
            "amplitude" => Target::Amplitude,
            "volume" | "gain" => Target::Volume,
            "pan" => Target::Pan,
            "width" => Target::Width,
            "position" => Target::Position,
            "pitch" | "tune" => Target::Pitch,
            "amp_veltrack" => Target::AmpVeltrack,
            "offset" => Target::Offset,
            "ampeg_delay" => Target::EgDelay,
            "ampeg_attack" => Target::EgAttack,
            "ampeg_hold" => Target::EgHold,
            "ampeg_decay" => Target::EgDecay,
            "ampeg_sustain" => Target::EgSustain,
            "ampeg_release" => Target::EgRelease,
            "cutoff" => Target::Cutoff,
            "resonance" => Target::Resonance,
            "fil_gain" => Target::FilGain,
            "fileg_depth" => Target::FilEgDepth,
            "pitcheg_depth" => Target::PitchEgDepth,
            "amplfo_depth" => Target::AmpLfoDepth,
            "amplfo_freq" => Target::AmpLfoFreq,
            "fillfo_depth" => Target::FilLfoDepth,
            "fillfo_freq" => Target::FilLfoFreq,
            "pitchlfo_depth" => Target::PitchLfoDepth,
            "pitchlfo_freq" => Target::PitchLfoFreq,
            _ => return None,
        })
    }
}

/// One controller modulating one target: `depth × curve(cc)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CcMod {
    pub target: Target,
    pub cc: u16,
    pub depth: f32,
    pub curve: u16,
}

/// A controller's range, in MIDI values 0..=127 (`locc64=64 hicc64=127`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CcRange {
    pub cc: u16,
    pub lo: f32,
    pub hi: f32,
}

impl CcRange {
    pub fn contains(&self, value: f32) -> bool {
        (self.lo..=self.hi).contains(&value)
    }
}

/// An SFZ v1 LFO (`amplfo_*`, `fillfo_*`, `pitchlfo_*`): a sine per voice.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LfoSettings {
    /// dB for amplitude, cents for filter and pitch.
    pub depth: f32,
    /// Hz.
    pub freq: f32,
    /// Seconds before it starts, and to fade in after that.
    pub delay: f32,
    pub fade: f32,
}

/// The filter and pitch envelopes' defaults: SFZ starts them with no sustain.
const MOD_EG: Dahdsr = Dahdsr { delay: 0.0, attack: 0.0, hold: 0.0, decay: 0.0, sustain: 0.0, release: 0.001 };

/// A sound source that isn't a sample file: SFZ's `*sine`, `*saw`… The hook for
/// modelled sounds layered with samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generator {
    Sine,
    Triangle,
    Saw,
    Square,
    Noise,
    Silence,
}

impl Generator {
    pub fn from_name(name: &str) -> Option<Generator> {
        Some(match name {
            "*sine" => Generator::Sine,
            "*tri" | "*triangle" => Generator::Triangle,
            "*saw" => Generator::Saw,
            "*square" => Generator::Square,
            "*noise" => Generator::Noise,
            "*silence" => Generator::Silence,
            _ => return None,
        })
    }
}

/// Where a region's sound comes from, once the instrument is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Not resolved yet (or failed to load).
    None,
    /// Index into the instrument's samples.
    Sample(u32),
    Generator(Generator),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    /// `sample=` as written, and the `default_path` in effect for it.
    pub sample: String,
    pub default_path: String,
    pub source: Source,

    // Sample playback, in frames.
    pub offset: u32,
    pub end: Option<u32>,
    pub loop_mode: Option<LoopMode>,
    pub loop_start: Option<u32>,
    pub loop_end: Option<u32>,
    /// Seconds before `loop_end` over which the loop's end fades into the
    /// audio before its start (`loop_crossfade`, ARIA's), equal-power.
    pub loop_crossfade: f32,

    // Conditions.
    /// Inclusive; `None` = the region has no key (it's triggered by a controller).
    pub keys: Option<(u8, u8)>,
    pub lovel: u8,
    pub hivel: u8,
    /// 1..=16, inclusive.
    pub lochan: u8,
    pub hichan: u8,
    pub cc_conditions: Vec<CcRange>,
    /// `on_loccN`/`on_hiccN`: played when controller N moves into the range.
    pub cc_triggers: Vec<CcRange>,
    pub lorand: f32,
    pub hirand: f32,
    pub seq_length: u32,
    pub seq_position: u32,
    pub trigger: Trigger,
    pub sw_last: Option<u8>,
    pub sw_lokey: Option<u8>,
    pub sw_hikey: Option<u8>,
    pub sw_default: Option<u8>,
    /// Whether the sustain pedal holds back this region's release trigger.
    pub sustain_sw: bool,

    // Voices.
    pub group: i64,
    pub off_by: Option<i64>,
    pub off_mode: OffMode,
    pub off_time: f32,
    /// Voices of this region's group at once.
    pub polyphony: Option<u32>,
    /// Voices of one key in this region's group at once.
    pub note_polyphony: Option<u32>,
    /// `note_selfmask`: a note cuts (by `note_polyphony`) only the voices of its
    /// key it's at least as loud as; a softer one plays alongside louder ones.
    pub note_selfmask: bool,

    // Pitch.
    pub pitch_keycenter: u8,
    /// Cents per key.
    pub pitch_keytrack: f32,
    /// Cents at full velocity.
    pub pitch_veltrack: f32,
    pub transpose: i32,
    /// Cents.
    pub tune: f32,
    /// Cents at full bend.
    pub bend_up: f32,
    pub bend_down: f32,

    // Amplitude.
    /// dB.
    pub volume: f32,
    /// %.
    pub amplitude: f32,
    pub pan: f32,
    pub width: f32,
    pub position: f32,
    /// %.
    pub amp_veltrack: f32,
    /// `amp_velcurve_N` points (velocity, gain).
    pub amp_velcurve: Vec<(u8, f32)>,
    /// dB per key from `amp_keycenter`.
    pub amp_keytrack: f32,
    pub amp_keycenter: u8,
    /// dB per second the note was held, for release triggers.
    pub rt_decay: f32,
    pub xfin_lovel: u8,
    pub xfin_hivel: u8,
    pub xfout_lovel: u8,
    pub xfout_hivel: u8,
    /// Equal-power (the default) rather than linear velocity crossfades.
    pub xf_power: bool,
    /// Controller crossfades (`xfin_loccN`/`xfin_hiccN`: silent at or below `lo`,
    /// full at or above `hi`; `xfout_*` the other way), followed live.
    pub xfin_cc: Vec<CcRange>,
    pub xfout_cc: Vec<CcRange>,
    /// Equal-power (the default) rather than linear controller crossfades (`xf_cccurve`).
    pub xf_cc_power: bool,
    pub ampeg: Dahdsr,

    // Filter: active when `cutoff` is given.
    pub fil_type: FilterMode,
    /// Hz.
    pub cutoff: Option<f32>,
    /// dB.
    pub resonance: f32,
    /// dB, for peaking and shelving types.
    pub fil_gain: f32,
    /// Cents per key from `fil_keycenter`.
    pub fil_keytrack: f32,
    pub fil_keycenter: u8,
    /// Cents at full velocity.
    pub fil_veltrack: f32,
    pub fileg: Dahdsr,
    /// Cents at full envelope.
    pub fileg_depth: f32,
    pub pitcheg: Dahdsr,
    pub pitcheg_depth: f32,
    pub amplfo: LfoSettings,
    pub fillfo: LfoSettings,
    pub pitchlfo: LfoSettings,

    pub mods: Vec<CcMod>,
}

impl Default for Region {
    fn default() -> Self {
        Region {
            sample: String::new(),
            default_path: String::new(),
            source: Source::None,
            offset: 0,
            end: None,
            loop_mode: None,
            loop_start: None,
            loop_end: None,
            loop_crossfade: 0.0,
            keys: Some((0, 127)),
            lovel: 1,
            hivel: 127,
            lochan: 1,
            hichan: 16,
            cc_conditions: Vec::new(),
            cc_triggers: Vec::new(),
            lorand: 0.0,
            hirand: 1.0,
            seq_length: 1,
            seq_position: 1,
            trigger: Trigger::Attack,
            sw_last: None,
            sw_lokey: None,
            sw_hikey: None,
            sw_default: None,
            sustain_sw: true,
            group: 0,
            off_by: None,
            off_mode: OffMode::Fast,
            off_time: 0.006,
            polyphony: None,
            note_polyphony: None,
            note_selfmask: true,
            pitch_keycenter: 60,
            pitch_keytrack: 100.0,
            pitch_veltrack: 0.0,
            transpose: 0,
            tune: 0.0,
            bend_up: 200.0,
            bend_down: -200.0,
            volume: 0.0,
            amplitude: 100.0,
            pan: 0.0,
            width: 100.0,
            position: 0.0,
            amp_veltrack: 100.0,
            amp_velcurve: Vec::new(),
            amp_keytrack: 0.0,
            amp_keycenter: 60,
            rt_decay: 0.0,
            xfin_lovel: 0,
            xfin_hivel: 0,
            xfout_lovel: 127,
            xfout_hivel: 127,
            xf_power: true,
            xfin_cc: Vec::new(),
            xfout_cc: Vec::new(),
            xf_cc_power: true,
            ampeg: Dahdsr::default(),
            fil_type: FilterMode::LowPass2,
            cutoff: None,
            resonance: 0.0,
            fil_gain: 0.0,
            fil_keytrack: 0.0,
            fil_keycenter: 60,
            fil_veltrack: 0.0,
            fileg: MOD_EG,
            fileg_depth: 0.0,
            pitcheg: MOD_EG,
            pitcheg_depth: 0.0,
            amplfo: LfoSettings::default(),
            fillfo: LfoSettings::default(),
            pitchlfo: LfoSettings::default(),
            mods: Vec::new(),
        }
    }
}

/// Settings from `<control>` that affect how opcodes are read.
#[derive(Debug, Clone, Default)]
pub struct ParseContext {
    /// Added to every note number (`note_offset`, `octave_offset` × 12).
    pub note_offset: i32,
}

/// Whether an opcode was understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Yes,
    /// Known name, but its value couldn't be read.
    BadValue,
    Unknown,
}

impl Region {
    /// The effective loop mode: `loop_mode` if given, else looping if loop points
    /// are, else (`one_shot` for generators, which never end) no loop.
    pub fn effective_loop_mode(&self) -> LoopMode {
        if let Some(mode) = self.loop_mode {
            return mode;
        }
        if self.loop_start.is_some() && self.loop_end.is_some() {
            LoopMode::Continuous
        } else {
            LoopMode::NoLoop
        }
    }

    /// Played on note-off (either kind of release trigger).
    pub fn is_release(&self) -> bool {
        matches!(self.trigger, Trigger::Release | Trigger::ReleaseKey)
    }

    /// A release trigger that waits for the sustain pedal to lift.
    pub fn waits_for_pedal(&self) -> bool {
        self.trigger == Trigger::Release && self.sustain_sw
    }

    pub fn applies_to_key(&self, key: u8) -> bool {
        self.keys.is_some_and(|(lo, hi)| (lo..=hi).contains(&key))
    }

    /// Applies one opcode. Unknown and unreadable ones are reported, not fatal:
    /// instruments are often written for another player's extensions.
    pub fn apply(&mut self, name: &str, value: &str, ctx: &ParseContext) -> Applied {
        let (base, number) = split_number(name);
        let ok = |o: Option<()>| if o.is_some() { Applied::Yes } else { Applied::BadValue };
        if base.ends_with("_label") {
            return Applied::Yes; // names for a player's UI (`group_label`…)
        }
        match (base, number) {
            ("sample", None) => {
                self.sample = value.to_string();
                Applied::Yes
            }
            ("offset", None) => ok(int(value).map(|v| self.offset = v.max(0) as u32)),
            ("end", None) => ok(int(value).map(|v| self.end = Some(v.max(0) as u32))),
            ("loop_mode" | "loopmode", None) => ok(match value {
                "no_loop" => Some(LoopMode::NoLoop),
                "one_shot" => Some(LoopMode::OneShot),
                "loop_continuous" => Some(LoopMode::Continuous),
                "loop_sustain" => Some(LoopMode::Sustain),
                _ => None,
            }
            .map(|m| self.loop_mode = Some(m))),
            ("loop_start" | "loopstart", None) => ok(int(value).map(|v| self.loop_start = Some(v.max(0) as u32))),
            ("loop_end" | "loopend", None) => ok(int(value).map(|v| self.loop_end = Some(v.max(0) as u32))),
            ("loop_crossfade", None) => ok(float(value).map(|v| self.loop_crossfade = v.max(0.0))),

            ("key", None) => ok(self.note_or_none(value, ctx).map(|k| {
                self.keys = k.map(|k| (k, k));
                if let Some(k) = k {
                    self.pitch_keycenter = k;
                }
            })),
            ("lokey", None) => ok(self.note_or_none(value, ctx).map(|k| {
                self.keys = k.map(|k| (k, self.keys.map_or(127, |(_, hi)| hi)));
            })),
            ("hikey", None) => ok(self.note_or_none(value, ctx).map(|k| {
                self.keys = k.map(|k| (self.keys.map_or(0, |(lo, _)| lo), k));
            })),
            ("lovel", None) => ok(midi_value(value).map(|v| self.lovel = v)),
            ("hivel", None) => ok(midi_value(value).map(|v| self.hivel = v)),
            ("lochan", None) => ok(int(value).map(|v| self.lochan = v.clamp(1, 16) as u8)),
            ("hichan", None) => ok(int(value).map(|v| self.hichan = v.clamp(1, 16) as u8)),
            ("locc", Some(cc)) => ok(float(value).map(|v| cc_range(&mut self.cc_conditions, cc).lo = v)),
            ("hicc", Some(cc)) => ok(float(value).map(|v| cc_range(&mut self.cc_conditions, cc).hi = v)),
            ("on_locc" | "start_locc", Some(cc)) => ok(float(value).map(|v| cc_range(&mut self.cc_triggers, cc).lo = v)),
            ("on_hicc" | "start_hicc", Some(cc)) => ok(float(value).map(|v| cc_range(&mut self.cc_triggers, cc).hi = v)),
            ("lorand", None) => ok(float(value).map(|v| self.lorand = v)),
            ("hirand", None) => ok(float(value).map(|v| self.hirand = v)),
            ("seq_length", None) => ok(int(value).map(|v| self.seq_length = v.max(1) as u32)),
            ("seq_position", None) => ok(int(value).map(|v| self.seq_position = v.max(1) as u32)),
            ("trigger", None) => ok(match value {
                "attack" => Some(Trigger::Attack),
                "release" => Some(Trigger::Release),
                "release_key" => Some(Trigger::ReleaseKey),
                "first" => Some(Trigger::First),
                "legato" => Some(Trigger::Legato),
                _ => None,
            }
            .map(|t| self.trigger = t)),
            ("sw_last", None) => ok(note(value, ctx).map(|k| self.sw_last = Some(k))),
            ("sw_lokey", None) => ok(note(value, ctx).map(|k| self.sw_lokey = Some(k))),
            ("sw_hikey", None) => ok(note(value, ctx).map(|k| self.sw_hikey = Some(k))),
            ("sw_default", None) => ok(note(value, ctx).map(|k| self.sw_default = Some(k))),

            ("sustain_sw", None) => ok(match value {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            }
            .map(|on| self.sustain_sw = on)),
            ("group", None) => ok(int(value).map(|v| self.group = v)),
            ("off_by", None) => ok(int(value).map(|v| self.off_by = Some(v))),
            ("off_mode", None) => ok(match value {
                "fast" => Some(OffMode::Fast),
                "normal" => Some(OffMode::Normal),
                "time" => Some(OffMode::Time),
                _ => None,
            }
            .map(|m| self.off_mode = m)),
            ("off_time", None) => ok(float(value).map(|v| {
                self.off_time = v.max(0.0);
                self.off_mode = OffMode::Time;
            })),
            ("polyphony", None) => ok(int(value).map(|v| self.polyphony = Some(v.max(1) as u32))),
            ("note_polyphony", None) => ok(int(value).map(|v| self.note_polyphony = Some(v.max(1) as u32))),
            ("note_selfmask", None) => ok(match value {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            }
            .map(|on| self.note_selfmask = on)),

            ("pitch_keycenter", None) => ok(note(value, ctx).map(|k| self.pitch_keycenter = k)),
            ("pitch_keytrack", None) => ok(float(value).map(|v| self.pitch_keytrack = v)),
            ("pitch_veltrack", None) => ok(float(value).map(|v| self.pitch_veltrack = v)),
            ("transpose", None) => ok(int(value).map(|v| self.transpose = v as i32)),
            ("tune" | "pitch", None) => ok(float(value).map(|v| self.tune = v)),
            ("bend_up" | "bendup", None) => ok(float(value).map(|v| self.bend_up = v)),
            ("bend_down" | "benddown", None) => ok(float(value).map(|v| self.bend_down = v)),

            ("volume" | "gain", None) => ok(float(value).map(|v| self.volume = v)),
            ("amplitude", None) => ok(float(value).map(|v| self.amplitude = v)),
            ("pan", None) => ok(float(value).map(|v| self.pan = v)),
            ("width", None) => ok(float(value).map(|v| self.width = v)),
            ("position", None) => ok(float(value).map(|v| self.position = v)),
            ("amp_veltrack", None) => ok(float(value).map(|v| self.amp_veltrack = v)),
            ("amp_velcurve_", Some(vel)) if vel < 128 => ok(float(value).map(|v| {
                self.amp_velcurve.retain(|&(p, _)| p as u16 != vel);
                self.amp_velcurve.push((vel as u8, v));
            })),
            ("amp_keytrack", None) => ok(float(value).map(|v| self.amp_keytrack = v)),
            ("amp_keycenter", None) => ok(note(value, ctx).map(|k| self.amp_keycenter = k)),
            ("rt_decay", None) => ok(float(value).map(|v| self.rt_decay = v)),
            ("xfin_lovel", None) => ok(midi_value(value).map(|v| self.xfin_lovel = v)),
            ("xfin_hivel", None) => ok(midi_value(value).map(|v| self.xfin_hivel = v)),
            ("xfout_lovel", None) => ok(midi_value(value).map(|v| self.xfout_lovel = v)),
            ("xfout_hivel", None) => ok(midi_value(value).map(|v| self.xfout_hivel = v)),
            ("xf_velcurve", None) => ok(match value {
                "power" => Some(true),
                "gain" => Some(false),
                _ => None,
            }
            .map(|p| self.xf_power = p)),
            // Defaults as in SFZ: a fade-in over 0..0 and a fade-out over 127..127 do nothing.
            ("xfin_locc", Some(cc)) => ok(float(value).map(|v| cc_range_or(&mut self.xfin_cc, cc, 0.0).lo = v)),
            ("xfin_hicc", Some(cc)) => ok(float(value).map(|v| cc_range_or(&mut self.xfin_cc, cc, 0.0).hi = v)),
            ("xfout_locc", Some(cc)) => ok(float(value).map(|v| cc_range_or(&mut self.xfout_cc, cc, 127.0).lo = v)),
            ("xfout_hicc", Some(cc)) => ok(float(value).map(|v| cc_range_or(&mut self.xfout_cc, cc, 127.0).hi = v)),
            ("xf_cccurve", None) => ok(match value {
                "power" => Some(true),
                "gain" => Some(false),
                _ => None,
            }
            .map(|p| self.xf_cc_power = p)),
            ("fil_type" | "filtype", None) => ok(filter_mode(value).map(|m| self.fil_type = m)),
            ("cutoff", None) => ok(float(value).map(|v| self.cutoff = Some(v.max(0.0)))),
            ("resonance", None) => ok(float(value).map(|v| self.resonance = v)),
            ("fil_gain", None) => ok(float(value).map(|v| self.fil_gain = v)),
            ("fil_keytrack", None) => ok(float(value).map(|v| self.fil_keytrack = v)),
            ("fil_keycenter", None) => ok(note(value, ctx).map(|k| self.fil_keycenter = k)),
            ("fil_veltrack", None) => ok(float(value).map(|v| self.fil_veltrack = v)),
            ("fileg_depth", None) => ok(float(value).map(|v| self.fileg_depth = v)),
            ("pitcheg_depth", None) => ok(float(value).map(|v| self.pitcheg_depth = v)),
            (name, None) if eg_stage(name).is_some() => {
                let (eg, stage) = eg_stage(name).unwrap();
                let eg = match eg {
                    "ampeg" => &mut self.ampeg,
                    "fileg" => &mut self.fileg,
                    _ => &mut self.pitcheg,
                };
                ok(float(value).map(|v| set_eg_stage(eg, stage, v)))
            }
            (name, None) if lfo_param(name).is_some() => {
                let (lfo, param) = lfo_param(name).unwrap();
                let lfo = match lfo {
                    "amplfo" => &mut self.amplfo,
                    "fillfo" => &mut self.fillfo,
                    _ => &mut self.pitchlfo,
                };
                ok(float(value).map(|v| match param {
                    "depth" => lfo.depth = v,
                    "freq" => lfo.freq = v.max(0.0),
                    "delay" => lfo.delay = v.max(0.0),
                    _ => lfo.fade = v.max(0.0),
                }))
            }

            (base, Some(cc)) => self.apply_modulation(base, cc, value),
            _ => Applied::Unknown,
        }
    }

    /// `<target>_onccN`, `<target>_ccN`, `<target>ccN` (SFZ v1) and
    /// `<target>_curveccN`.
    fn apply_modulation(&mut self, base: &str, cc: u16, value: &str) -> Applied {
        let (target_name, is_curve) = if let Some(t) = base.strip_suffix("_curvecc") {
            (t, true)
        } else if let Some(t) = base.strip_suffix("_oncc").or_else(|| base.strip_suffix("_cc")).or_else(|| base.strip_suffix("cc")) {
            (t, false)
        } else {
            return Applied::Unknown;
        };
        let Some(target) = Target::from_name(target_name) else {
            return Applied::Unknown;
        };
        let modulation = match self.mods.iter_mut().position(|m| m.target == target && m.cc == cc) {
            Some(i) => &mut self.mods[i],
            None => {
                self.mods.push(CcMod { target, cc, depth: 0.0, curve: 0 });
                self.mods.last_mut().unwrap()
            }
        };
        if is_curve {
            match int(value) {
                Some(curve) if curve >= 0 => modulation.curve = curve as u16,
                _ => return Applied::BadValue,
            }
        } else {
            match float(value) {
                Some(depth) => modulation.depth = depth,
                None => return Applied::BadValue,
            }
        }
        Applied::Yes
    }

    /// A note, or `-1` for "no key".
    fn note_or_none(&self, value: &str, ctx: &ParseContext) -> Option<Option<u8>> {
        if int(value) == Some(-1) {
            return Some(None);
        }
        note(value, ctx).map(Some)
    }
}

/// `ampeg_attack` → (`ampeg`, `attack`), for the three envelopes' stages.
fn eg_stage(name: &str) -> Option<(&str, &str)> {
    let (eg, stage) = name.split_once('_')?;
    let known_eg = matches!(eg, "ampeg" | "fileg" | "pitcheg");
    let known_stage = matches!(stage, "delay" | "attack" | "hold" | "decay" | "sustain" | "release");
    (known_eg && known_stage).then_some((eg, stage))
}

fn set_eg_stage(eg: &mut Dahdsr, stage: &str, value: f32) {
    match stage {
        "delay" => eg.delay = value.max(0.0),
        "attack" => eg.attack = value.max(0.0),
        "hold" => eg.hold = value.max(0.0),
        "decay" => eg.decay = value.max(0.0),
        "sustain" => eg.sustain = (value / 100.0).clamp(0.0, 1.0),
        _ => eg.release = value.max(0.0),
    }
}

/// `pitchlfo_freq` → (`pitchlfo`, `freq`).
fn lfo_param(name: &str) -> Option<(&str, &str)> {
    let (lfo, param) = name.split_once('_')?;
    let known = matches!(lfo, "amplfo" | "fillfo" | "pitchlfo") && matches!(param, "depth" | "freq" | "delay" | "fade");
    known.then_some((lfo, param))
}

/// SFZ's filter type names.
fn filter_mode(value: &str) -> Option<FilterMode> {
    Some(match value {
        "lpf_1p" => FilterMode::LowPass1,
        "hpf_1p" => FilterMode::HighPass1,
        "lpf_2p" | "lpf_2p_sv" => FilterMode::LowPass2,
        "hpf_2p" | "hpf_2p_sv" => FilterMode::HighPass2,
        "bpf_1p" | "bpf_2p" | "bpf_2p_sv" => FilterMode::BandPass2,
        "brf_1p" | "brf_2p" | "brf_2p_sv" => FilterMode::Notch2,
        "apf_1p" | "apf_2p" => FilterMode::AllPass2,
        "lpf_4p" => FilterMode::LowPass4,
        "hpf_4p" => FilterMode::HighPass4,
        "lpf_6p" => FilterMode::LowPass6,
        "hpf_6p" => FilterMode::HighPass6,
        "pkf_2p" | "peq" => FilterMode::Bell,
        "lsh" => FilterMode::LowShelf,
        "hsh" => FilterMode::HighShelf,
        _ => return None,
    })
}

/// `cc`'s range in `ranges`, added as `default..=default` if it isn't there.
fn cc_range_or(ranges: &mut Vec<CcRange>, cc: u16, default: f32) -> &mut CcRange {
    match ranges.iter().position(|r| r.cc == cc) {
        Some(i) => &mut ranges[i],
        None => {
            ranges.push(CcRange { cc, lo: default, hi: default });
            ranges.last_mut().unwrap()
        }
    }
}

fn cc_range(ranges: &mut Vec<CcRange>, cc: u16) -> &mut CcRange {
    match ranges.iter().position(|r| r.cc == cc) {
        Some(i) => &mut ranges[i],
        None => {
            ranges.push(CcRange { cc, lo: 0.0, hi: 127.0 });
            ranges.last_mut().unwrap()
        }
    }
}

/// Splits a trailing number off an opcode name: `amplitude_oncc7` →
/// (`amplitude_oncc`, 7). Names that end in a digit as part of the name aren't
/// opcodes we know, so this never gets in the way.
pub fn split_number(name: &str) -> (&str, Option<u16>) {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || digits == name.len() {
        return (name, None);
    }
    let (base, number) = name.split_at(name.len() - digits);
    match number.parse() {
        Ok(n) => (base, Some(n)),
        Err(_) => (name, None),
    }
}

pub fn float(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

pub fn int(value: &str) -> Option<i64> {
    let value = value.trim();
    // Some instruments write integers as "60.0".
    value.parse::<i64>().ok().or_else(|| float(value).map(|v| v.round() as i64))
}

fn midi_value(value: &str) -> Option<u8> {
    int(value).map(|v| v.clamp(0, 127) as u8)
}

/// A note number or name (`c4` = 60, `c#4`, `db4`), plus the note offset.
pub fn note(value: &str, ctx: &ParseContext) -> Option<u8> {
    let value = value.trim();
    let number = match int(value) {
        Some(n) => n,
        None => {
            let lower = value.to_ascii_lowercase();
            let mut chars = lower.chars();
            let base = match chars.next()? {
                'c' => 0,
                'd' => 2,
                'e' => 4,
                'f' => 5,
                'g' => 7,
                'a' => 9,
                'b' => 11,
                _ => return None,
            };
            let rest = chars.as_str();
            let (accidental, octave) = if let Some(o) = rest.strip_prefix('#') {
                (1, o)
            } else if let Some(o) = rest.strip_prefix('b') {
                (-1, o)
            } else {
                (0, rest)
            };
            let octave: i64 = octave.parse().ok()?;
            (octave + 1) * 12 + base + accidental
        }
    };
    let number = number + ctx.note_offset as i64;
    (0..=127).contains(&number).then_some(number as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        let ctx = ParseContext::default();
        assert_eq!(note("c4", &ctx), Some(60));
        assert_eq!(note("C#0", &ctx), Some(13));
        assert_eq!(note("db4", &ctx), Some(61));
        assert_eq!(note("a-1", &ctx), Some(9));
        assert_eq!(note("108", &ctx), Some(108));
        assert_eq!(note("128", &ctx), None);
        assert_eq!(note("c4", &ParseContext { note_offset: 12 }), Some(72));
    }

    #[test]
    fn modulation_opcodes_combine_depth_and_curve() {
        let mut r = Region::default();
        let ctx = ParseContext::default();
        assert_eq!(r.apply("amplitude_curvecc7", "4", &ctx), Applied::Yes);
        assert_eq!(r.apply("amplitude_oncc7", "100", &ctx), Applied::Yes);
        assert_eq!(r.apply("ampeg_releasecc72", "2", &ctx), Applied::Yes);
        assert_eq!(r.apply("pan_cc10", "100", &ctx), Applied::Yes);
        assert_eq!(r.apply("bitred_oncc74", "1200", &ctx), Applied::Unknown);
        assert_eq!(
            r.mods,
            [
                CcMod { target: Target::Amplitude, cc: 7, depth: 100.0, curve: 4 },
                CcMod { target: Target::EgRelease, cc: 72, depth: 2.0, curve: 0 },
                CcMod { target: Target::Pan, cc: 10, depth: 100.0, curve: 0 },
            ]
        );
    }

    #[test]
    fn filter_envelope_and_lfo_opcodes() {
        let mut r = Region::default();
        let ctx = ParseContext::default();
        for (name, value) in [
            ("fil_type", "lpf_4p"),
            ("cutoff", "800"),
            ("fileg_attack", "0.2"),
            ("fileg_sustain", "50"),
            ("fileg_depth", "2400"),
            ("pitchlfo_freq", "5.5"),
            ("pitchlfo_depthcc1", "50"),
            ("ampeg_release", "0.3"),
        ] {
            assert_eq!(r.apply(name, value, &ctx), Applied::Yes, "{name}");
        }
        assert_eq!((r.fil_type, r.cutoff), (FilterMode::LowPass4, Some(800.0)));
        assert_eq!((r.fileg.attack, r.fileg.sustain, r.fileg_depth), (0.2, 0.5, 2400.0));
        assert_eq!(r.pitchlfo.freq, 5.5);
        assert_eq!(r.mods, [CcMod { target: Target::PitchLfoDepth, cc: 1, depth: 50.0, curve: 0 }]);
        assert_eq!(r.ampeg.release, 0.3);
        assert_eq!(r.apply("fil_type", "lpf_9p", &ctx), Applied::BadValue);
    }

    #[test]
    fn key_ranges() {
        let mut r = Region::default();
        let ctx = ParseContext::default();
        r.apply("key", "62", &ctx);
        assert_eq!((r.keys, r.pitch_keycenter), (Some((62, 62)), 62));
        r.apply("lokey", "-1", &ctx);
        assert_eq!(r.keys, None);
        r.apply("lokey", "21", &ctx);
        r.apply("hikey", "22", &ctx);
        assert_eq!(r.keys, Some((21, 22)));
    }
}
