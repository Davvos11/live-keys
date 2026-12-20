# Windows and macOS: known gaps

live-keys is Linux-only today. This lists what is known to need work before shipping Windows or
macOS builds, so it isn't rediscovered then. Nothing here is being worked on; pick it up when
those builds start. Gaps in the app itself (plugin GUI embedding, audio/MIDI backends, packaging)
come first and aren't all listed yet.

## The app

- **Plugin GUIs**: VST3 editors and CLAP GUIs are embedded as X11 windows only. Windows needs
  HWND and macOS NSView embedding (`crates/vst3-ui-host`, `crates/clap-ui-host`). LV2 UIs on
  those systems: none of ours are validated (`docs/architecture/lv2.md`).
- **LV2 hosting** has to work there too: the plugin downloads install the LV2 builds of setBfree,
  AVL Drums, Dragonfly, ZAM and LSP (so their ids match the Linux distribution packages and
  inline displays work). That means lilv (and its dependencies) built and shipped for each
  platform. The alternative is the VST3/CLAP builds where vendors have them, with other ids:
  then scenes don't move between platforms for those plugins.
- **Packaging and signing**: no installer, notarisation or code signing yet. A hardened-runtime
  macOS build needs the `disable-library-validation` entitlement to load other vendors'
  plugins.

## The plugin downloads (`crates/packages`, `docs/design/plugins.md` Part D)

Archives for Windows and macOS are pinned in `recommended.rs` and unpack with our unpacker,
but none was tried on those systems.

- **macOS archives missing** (vendors ship only `.dmg`/`.pkg`): Surge XT (its "plugins only" zip
  lacks the factory data), Dragonfly, ZAM. Supporting them means mounting a `.dmg` (`hdiutil`)
  or unpacking a `.pkg`, or leaving them as "Get it" links.
- **Windows archives missing** (installers only): x42 `.exe`s for other plugins, Surge's setup
  `.exe` (the portable zip is used instead), Sledge's `.exe`.
- **LSP**: no Windows build without paying, no macOS build. Linux only.
- **x42 on macOS** (setBfree, AVL Drums): x86_64 only, no arm64; on Apple silicon that needs
  Rosetta and an x86_64 host, so in practice unavailable.
- **Surge XT on Windows**: the portable zip's `SurgeXTData` goes into the CLAP folder, because
  portable mode looks beside the binary. The usual place, `%LOCALAPPDATA%\Surge XT`, isn't a
  folder our `Folder` model can name yet.
- **Sledge Distortion on Windows** needs the Visual C++ runtime, which we don't install.
- **Locked DLLs**: on Windows a loaded plugin's DLL can't be replaced or removed; an update or
  Remove needs the plugin unloaded (maybe a restart).
- **No quarantine/Mark-of-the-Web**: our downloads aren't marked, so Gatekeeper/SmartScreen
  don't step in. Keep it that way (it's what makes loading them work), and keep the checksums.
- **No PackageKit**: the archive is the only install path there, so every curated plugin
  without an archive for the platform falls back to its website.
