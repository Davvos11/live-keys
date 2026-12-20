# Development: manual tests and dev modes

None of these are part of the app. Run them in release (`--release`): plugin hosting is real-time audio.

## GUI dev modes

```shell
SLINT_LIVE_PREVIEW=1 cargo run -p live-keys-gui --release --features slint/live-preview
  # live reload: saving a .slint file swaps the UI in place, state kept. Never add the feature
  # to Cargo.toml. Changing a property/callback Rust uses needs a restart.
LIVE_KEYS_MOCK_DATA=1 cargo run -p live-keys-gui --release
  # on exit, writes the UI's state to crates/gui/ui/mock_data.slint, which the editor's preview
  # (the Slint plugin's "Show Preview", slint-viewer) shows instead of empty lists; needs a
  # slint-lsp at least as new as our Slint (README: "Previewing the UI")
```

## The music machine's data

`scripts/fetch-music-machine.sh [--with-samples] [user@host]` copies the config and session data
of the music machine (default `david@david-music.local`, Ubuntu Studio like the test VM) over
rsync into `debug-data/music/` (gitignored), as `config/` and `data/` XDG folders. Run the GUI on
a copy of them with `XDG_CONFIG_HOME`/`XDG_DATA_HOME`; the app saves into whatever it is given.

## Installing recommended plugins

```shell
cargo run -p live-keys-packages --example plan -- <plugin id>...
  # what an install would do here (PackageKit's Resolve, no password), installing nothing
LIVE_KEYS_NO_PACKAGEKIT=1 HOME=/tmp/scratch XDG_DATA_HOME=/tmp/scratch/share XDG_CACHE_HOME=/tmp/scratch/cache \
  cargo run -p live-keys-packages --example install --release -- <plugin id>...
  # installs as the app does; LIVE_KEYS_NO_PACKAGEKIT (the app reads it too) takes the archive
  # path even with PackageKit there; --remove <plugin id> deletes an archive install
```

A scratch `HOME` keeps your own `~/.clap`/`~/.vst3`; to see that a plugin installed this way
is the one found (not a system copy), hide the system folders: `bwrap --dev-bind / / --tmpfs
/usr/lib/clap --tmpfs /usr/share/surge-xt --setenv HOME … <command>` (with the GUI, inside
`dbus-run-session`, on an Xvfb display).

## Plugin check

```shell
cargo run -p live-keys-plugin-check --release              # all cases; exit code 1 on a failure
cargo run -p live-keys-plugin-check --release -- vst3 lsp  # cases whose name contains a filter
cargo run -p live-keys-plugin-check --release -- --info <plugin id>   # GUI kind + params (id, symbol,
                                               # name, kind, range), for a new case or a panel profile
```

One representative of every plugin class with a known quirk (`crates/plugin-check/src/cases.rs`),
each in a child process: load, play a note, set and read back a parameter, open/resize/close the
GUI, unload. ~2 minutes; windows pop up. Needs an X display and audio output; plugins not
installed are skipped. See [architecture/plugin-check.md](architecture/plugin-check.md).

## LV2

```shell
cargo run -p live-keys-lv2-ui --example test_helm    # External UI path
cargo run -p live-keys-lv2-ui --example test_surge   # X11UI path (needs Surge XT)
cargo run -p live-keys-lv2-ui --example test_setbfree --release -- [seconds] [plugin uri]
  # a plugin's GUI through a live engine (default setBfree, atom ports only; needs an audio
  # device); prints how many messages crossed each way
cargo run -p live-keys-engine --example setbfree --release
  # setBfree's control messages headless through a live engine: uiinit dump, a drawbar set and
  # read back, a state file restored; RUST_LOG=live_keys_engine=trace prints every message
cargo run -p live-keys-engine --example mono_effects --release -- [--dir <plugin folder>] <effect id>...
  # mono effects on both channels: mda EPiano through x42 Stereo Balance (left louder), then
  # each effect; prints L/R peaks plain, with a gain turned down and after a state file loaded
  # back (R/L stays the balance's, ~0.39, where it used to be 1). Master muted: plays silence
  # on the default output. No ids: lists the ZAM plugins found (unpack ZAM's archive, --dir it)
cargo run -p live-keys-lv2-host --example transport --release
  # x42's step sequencer synced to the host transport, offline: notes in 4 s at 120 BPM, at
  # 240 BPM and stopped (5, 9, 0)
```

## VST3

```shell
cargo run -p live-keys-vst3-host --example smoke --release   # scan, render a chord offline
                                                             # through every instrument found
SMOKE_WAIT_SECS=10 cargo run -p live-keys-vst3-host --example smoke --release
  # first processes silence at real-time pace for 10 s: sample-based plugins (e.g. HISE ones)
  # only finish loading while `process` runs, and render silence until then
cargo run -p live-keys-vst3-ui --example open_editor --release -- "surge xt" 10
  # opens a plugin's editor (name substring, exact match preferred) for N seconds
```

## CLAP

```shell
cargo run -p live-keys-clap-host --example smoke --release -- [name filter]
  # per instrument: render a chord offline (peak), parameter count, state round trip, presets
  # (Surge XT's ~3000 take ~2 s) and loading the first, remote-control pages, a parameter
  # indication set and cleared
cargo run -p live-keys-clap-ui --example open_gui --release -- "surge xt" 10
```

## Presets (create and delete a "Smoke Test" preset)

```shell
cargo run -p live-keys-lv2-host --example presets --release -- <lv2 uri>   # list/apply/save/delete
cargo run -p live-keys-engine --example presets --release -- [plugin id]...
  # the same through a live engine (needs an audio device), LV2 lending included
```

## SFZ engine and piano

Salamander, for testing, lives in `~/.local/share/live-keys/samples/salamander/` (a git clone of
sfzinstruments/SalamanderGrandPiano).

```shell
cargo run -p live-keys-sfz --example render --release -- <file.sfz> [out.wav]
  # loads it (time, memory), plays a fixed passage, writes a WAV, reports render speed;
  # --stream: real-time pace, reports underruns and streamed memory; --head <frames>: a smaller
  # head, to stress the loaders; without either, samples load whole
cargo run -p live-keys-sfz --example play --release -- <file.sfz> [midi port filter]
  # plays it live from every MIDI input (or the matching ones) on the default output
cargo run -p live-keys-piano --example install_samples --release -- [folder]
cargo run -p live-keys-orchestra --example install_samples --release -- <family id> [folder]
  # a family's samples (strings, brass, …), into ~/.local/share/live-keys/samples/ by default
cargo run -p live-keys-orchestra --example analyse_samples --release -- <sample folder> <sample>…
  # each sample's level and pitch, and loop points for sustained ones (what the orchestra's
  # SFZs are made from: crates/instruments/orchestra/gen/README.md)
```

Both SFZ examples take `--samples <dir>` (resolve includes and samples there). The piano:
`crates/instruments/piano/salamander.sfz --samples ~/.local/share/live-keys/samples/salamander`
(the grand alone; the upright is `upright.sfz` after it, generated by `piano/gen/upright.py`).
`crates/instruments/sfz/examples/saw-pad.sfz` needs no samples: a test patch for the filter,
envelopes and LFOs (mod wheel = vibrato, CC 74 = cutoff).

## Electric piano

```shell
cargo run -p live-keys-epiano --example render --release -- [out.wav] [--preset <name>] [symbol=value…]
  # a fixed passage (velocity sweep, pedalled chord, run, repeated notes) to a WAV; reports
  # render speed, voices and peak. --stress: all 88 keys at once, pedalled (CPU worst case)
cargo run -p live-keys-epiano --example play --release -- [midi port filter] [symbol=value…]
  # live from MIDI; CCs 70–92 drive the controls in order (it prints which), for tuning by ear
cargo run -p live-keys-epiano --example partials --release -- [key] [velocity] [symbol=value…]
  # one note's harmonics, bell partials and their sidebands over time, in dB, for tuning by numbers
cargo run -p live-keys-instrument-compare --release -- [--out <dir>] [instrument…]
  # the same MIDI tests on several instruments, compared: see docs/architecture/instrument-compare.md
```
