# Live Keys

Plugin host (LV2, VST3 and CLAP) focussed on playing keyboard live.

It also has instruments of its own. The first is a sampled piano ("Piano" in the plugin picker):
a grand on the [Salamander Grand Piano](https://github.com/sfzinstruments/SalamanderGrandPiano)
samples by Alexander Holm (CC BY 3.0), or an upright on the
[Versilian Community Sample Library](https://github.com/sgossner/VCSL)'s (CC0). Its samples
(~1.1 GB) aren't part of the package: the
first time you pick it, the app offers to download them into `~/.local/share/live-keys/samples/`.
**Strings** (string sections, solo violin and contrabass, harp), **Brass**, **Woodwinds**,
**Mallets** (vibraphone, marimba, xylophone, glockenspiel, tubular bells, timpani) and
**Saxophones** and **Bass** (electric, upright, bowed) play CC0 samples, each family downloaded the same way (~280–700 MB): Versilian
Studios' [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) and
[Community Sample Library](https://github.com/sgossner/VCSL), and Karoryfer Samples' War Tuba,
Weresax, Bear Sax, Black And Blue Basses and Meatbass.

## Dev dependencies

```shell
sudo apt install liblilv-dev lv2-dev libsuil-dev
```

- `liblilv-dev`/`lv2-dev`: LV2 plugin hosting (`livi`/`lilv`).
- `libsuil-dev`: hosting LV2 plugins' own native GUIs (X11UI embedding via `suil`).

VST3 and CLAP hosting need no extra system packages.

## Installing

On Ubuntu 24.04 or newer, download `live-keys_<version>_amd64.deb` from the
[latest release](https://github.com/Davvos11/live-keys/releases/latest) and install it:

```shell
sudo apt install ./live-keys_<version>_amd64.deb
```

Later versions then come with `apt upgrade`: the package adds this project's APT repository
(`/etc/apt/sources.list.d/live-keys.sources` and its key in `/usr/share/keyrings/`). Delete that
`.sources` file to turn updates off; `live-keys_<version>_amd64-no-repo.deb` is the same package
without it. If you added the repository by hand before, remove
`/etc/apt/sources.list.d/live-keys.list` and `/etc/apt/keyrings/live-keys.gpg`, or `apt update`
fails on the conflicting entries.

This installs `live-keys-gui` (the app, also in the applications menu as Live Keys) and
`live-keys` (the headless CLI).

Each release also has a Linux x86_64 tarball with both binaries. They need these libraries at
run time (Ubuntu 24.04 or newer):

```shell
sudo apt install liblilv-0-0 libsuil-0-0 libasound2t64 libfontconfig1
```

## Previewing the UI

The `.slint` files under `crates/gui/ui/` can be previewed in the editor (e.g. the Slint
plugin's "Show Preview" in RustRover), filled with data from a real session in
`crates/gui/ui/mock_data.slint`. To regenerate that file from your own setup, run the app with
`LIVE_KEYS_MOCK_DATA=1 cargo run -p live-keys-gui --release`, set it up the way the preview
should show it, and quit.

The preview needs a language server at least as new as the project's Slint version (see
`Cargo.lock`). The one bundled with an editor plugin can be older, which shows up as errors
like "Element 'Platform' does not have a property 'uses-mock-data'". Install a matching one:

```shell
cargo install slint-lsp --version <Slint version> --locked
```

In RustRover, tick **Use external LSP server** in the Slint settings; the default command
finds `slint-lsp` on the `PATH` (`~/.cargo/bin`). Reinstall it whenever Slint is upgraded.

## License

Live Keys is licensed under the [MIT License](LICENSE).

It's built with [Slint](https://slint.dev), used under the
[Slint Royalty-free Desktop, Mobile, and Web Applications License](https://slint.dev/terms-and-conditions#royalty-free),
which asks for the "Made with Slint" attribution shown in the Settings window. Dependencies'
licences are checked with [cargo-deny](https://github.com/EmbarkStudios/cargo-deny)
(`cargo install cargo-deny`, then `cargo deny --workspace check`; see `deny.toml`).
