use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait};

/// What plays an output's sound: a sound server, or the sound card directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioEngine {
    PipeWire,
    PulseAudio,
    Jack,
    /// ALSA straight to the card: no server in between, and the card is ours
    /// alone while we play.
    Alsa,
}

impl AudioEngine {
    pub fn label(self) -> &'static str {
        match self {
            AudioEngine::PipeWire => "PipeWire",
            AudioEngine::PulseAudio => "PulseAudio",
            AudioEngine::Jack => "JACK",
            AudioEngine::Alsa => "ALSA",
        }
    }

    /// The server ALSA's `default` device says it currently goes to:
    /// "Default ALSA Output (currently PipeWire Media Server)".
    fn of_default(description: &str) -> AudioEngine {
        let description = description.to_lowercase();
        if description.contains("pipewire") {
            AudioEngine::PipeWire
        } else if description.contains("pulseaudio") {
            AudioEngine::PulseAudio
        } else if description.contains("jack") {
            AudioEngine::Jack
        } else {
            AudioEngine::Alsa
        }
    }
}

/// An audio output to offer: `id` is what [`find_output_device`] takes (and
/// what the GUI saves), `name` what to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
    pub engine: AudioEngine,
}

/// The id of the system's default output (ALSA's `default`).
pub const DEFAULT_OUTPUT_ID: &str = "default";

/// The outputs worth choosing between, system default first:
/// - `default`, badged with the server it currently goes to;
/// - the sound servers ALSA can reach (`pipewire`, `pulse`, `jack`), each only
///   when it isn't what `default` already is: under PipeWire all three are
///   PipeWire (its Pulse and JACK replacements), so none is listed;
/// - every output of every card once, as its `plughw` device (direct, with
///   ALSA's conversions: cards seldom take our F32 themselves). The other ALSA
///   devices of a card (`hw`, `front`, `surround51`, `dmix`, …) are the same
///   output again, as is a card by number (`CARD=0`), and ALSA's plugin types
///   (`null`, `samplerate`, …) no output at all.
pub fn list_outputs() -> Result<Vec<AudioOutput>> {
    let host = cpal::default_host();
    let devices: Vec<(String, String)> = host
        .output_devices()?
        .filter_map(|device| {
            let description = device.description().ok()?;
            Some((description.driver()?.to_string(), description.name().to_string()))
        })
        .collect();
    Ok(choose_outputs(&devices))
}

/// [`list_outputs`] on (driver id, name) pairs.
fn choose_outputs(devices: &[(String, String)]) -> Vec<AudioOutput> {
    let default_engine = devices
        .iter()
        .find(|(driver, _)| driver == DEFAULT_OUTPUT_ID)
        .map(|(_, name)| AudioEngine::of_default(name))
        .unwrap_or(AudioEngine::Alsa);
    let mut outputs = vec![AudioOutput {
        id: DEFAULT_OUTPUT_ID.to_string(),
        name: "System default".to_string(),
        engine: default_engine,
    }];
    for (id, name, engine) in [
        ("pipewire", "PipeWire", AudioEngine::PipeWire),
        ("pulse", "PulseAudio", AudioEngine::PulseAudio),
        ("jack", "JACK", AudioEngine::Jack),
    ] {
        let present = devices.iter().any(|(driver, _)| driver == id);
        if present && default_engine != AudioEngine::PipeWire && engine != default_engine {
            outputs.push(AudioOutput { id: id.to_string(), name: name.to_string(), engine });
        }
    }
    let cards: Vec<(&String, &str, &str)> = devices
        .iter()
        // ALSA lists each card by name and again by number
        // (`CARD=Generic`, `CARD=0`): the name stays the same across reboots.
        .filter(|(driver, _)| {
            driver
                .strip_prefix("plughw:CARD=")
                .is_some_and(|card| !card.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(|(driver, name)| {
            let (card, output) = name.split_once(", ").unwrap_or((name, name));
            (driver, card, output)
        })
        .collect();
    for &(driver, card, output) in &cards {
        // ALSA names it "card, output" ("HD-Audio Generic, HDMI 0"); the
        // output's own name says enough, unless another card has one alike.
        let shared = cards.iter().filter(|(_, _, other)| *other == output).count() > 1;
        let name = if shared && card != output { format!("{output} ({card})") } else { output.to_string() };
        outputs.push(AudioOutput { id: driver.clone(), name, engine: AudioEngine::Alsa });
    }
    outputs
}

/// Finds an audio output by its id from [`list_outputs`] (any ALSA device
/// name works, as `plughw:CARD=Audio,DEV=0`), else by a case-insensitive
/// substring of its name (for the CLI); the system default with `None`.
pub fn find_output_device(host: &cpal::Host, filter: Option<&str>) -> Result<cpal::Device> {
    let Some(filter) = filter else {
        return host
            .default_output_device()
            .context("no default audio output device found");
    };
    let driver = |device: &cpal::Device| {
        device.description().ok().and_then(|description| description.driver().map(str::to_string))
    };
    if let Some(device) = host.output_devices()?.find(|device| driver(device).as_deref() == Some(filter)) {
        return Ok(device);
    }
    let lower = filter.to_lowercase();
    list_outputs()?
        .into_iter()
        .find(|output| output.name.to_lowercase().contains(&lower))
        .and_then(|output| host.output_devices().ok()?.find(|device| driver(device).as_deref() == Some(&output.id)))
        .with_context(|| format!("no audio output matching '{filter}' found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn one_entry_per_output_and_no_servers_twice_under_pipewire() {
        let outputs = choose_outputs(&devices(&[
            ("null", "Discard all samples"),
            ("jack", "JACK Audio Connection Kit"),
            ("pipewire", "PipeWire Sound Server"),
            ("pulse", "PulseAudio Sound Server"),
            ("default", "Default ALSA Output (currently PipeWire Media Server)"),
            ("hw:CARD=Audio,DEV=0", "USB Audio, USB Audio"),
            ("plughw:CARD=Audio,DEV=0", "USB Audio, USB Audio"),
            ("front:CARD=Audio,DEV=0", "USB Audio, USB Audio"),
            ("plughw:CARD=Generic_1,DEV=0", "HD-Audio Generic, ALC245 Analog"),
            ("plughw:CARD=1,DEV=0", "HD-Audio Generic, ALC245 Analog"),
            ("surround51:CARD=Generic_1,DEV=0", "HD-Audio Generic, ALC245 Analog"),
        ]));
        let shown: Vec<(&str, &str, AudioEngine)> =
            outputs.iter().map(|o| (o.id.as_str(), o.name.as_str(), o.engine)).collect();
        assert_eq!(
            shown,
            [
                ("default", "System default", AudioEngine::PipeWire),
                ("plughw:CARD=Audio,DEV=0", "USB Audio", AudioEngine::Alsa),
                ("plughw:CARD=Generic_1,DEV=0", "ALC245 Analog", AudioEngine::Alsa),
            ]
        );
    }

    #[test]
    fn the_card_names_outputs_that_are_alike() {
        let outputs = choose_outputs(&devices(&[
            ("plughw:CARD=Generic,DEV=3", "HD-Audio Generic, HDMI 0"),
            ("plughw:CARD=NVidia,DEV=3", "HDA NVidia, HDMI 0"),
        ]));
        let names: Vec<&str> = outputs[1..].iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["HDMI 0 (HD-Audio Generic)", "HDMI 0 (HDA NVidia)"]);
    }

    #[test]
    fn other_servers_are_listed_beside_a_plain_alsa_default() {
        let outputs = choose_outputs(&devices(&[
            ("default", "Default ALSA Output"),
            ("jack", "JACK Audio Connection Kit"),
            ("pulse", "PulseAudio Sound Server"),
        ]));
        let engines: Vec<AudioEngine> = outputs.iter().map(|o| o.engine).collect();
        assert_eq!(engines, [AudioEngine::Alsa, AudioEngine::PulseAudio, AudioEngine::Jack]);
    }
}
