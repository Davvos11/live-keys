# Licensing

The project is MIT (`LICENSE`; `license`/`publish = false` set once in `[workspace.package]`).
Slint is used under its royalty-free licence, whose one condition is the "Made with Slint"
attribution — the `AboutSlint` widget at the bottom of the Settings window; don't remove it.
`deny.toml` makes `cargo deny --workspace check` (cargo-deny; `--workspace`, or only the CLI's
dependencies are checked) reject any dependency licence that isn't permissive, with the Slint
crates as named exceptions. Run it after adding or updating a dependency; a new licence or a
new Slint crate is a decision for the developer, not something to just add to the list. It
checks the platforms we build for (`[graph] targets`: Linux, Windows and macOS on x86_64 and
aarch64), so a dependency only some other platform pulls in (wasm32's `webpki-root-certs`,
CDLA-Permissive-2.0) doesn't count.

`vendor/livi` is `livi` 0.9.0 (MIT, its `LICENSE` kept) with two additions,
`Plugin::instantiate_with_features` (host features beyond livi's own — the inline display's
`queue_draw`) and `World::load_bundle` (a bundle installed after the scan, loaded into the
world there is), used through `[patch.crates-io]` and excluded from the workspace (not linted or
tested as ours). Updating livi means re-applying those additions to the new version (vendored
only, by decision; no upstream PR so far).

Assets compiled into the GUI (`crates/gui/ui/assets/`, embedded by Slint) carry their own
licences next to them: Source Sans 3 under the SIL OFL (`fonts/OFL.txt`), Lucide icons under ISC
(`icons/LICENSE`), and photos that are CC0 or public domain only, each listed with its source
page in `photos/CREDITS.md` — checked on the file's own page, not a search filter; no CC BY(-SA),
Unsplash/Pexels/Pixabay-licence images. A new asset gets the same treatment. Those three files ship with the release tarball
(`licenses/`) and the `.deb` (`usr/share/doc/live-keys/`); a new kind of asset adds its own.
The effect glyphs (`fx/`) are our own drawings, MIT like the project: `fx/CREDITS.md` says so,
and `LICENSE` ships already.

Our own instruments' sample sets aren't compiled in or shipped: they're downloaded on request
(see `docs/design/own-plugins.md`). Their licence is CC0 or CC BY (no NonCommercial or
ShareAlike), credited. The piano's SFZ (`crates/instruments/piano/salamander.sfz`, compiled
into `live-keys-piano`) is adapted from sfzinstruments' Salamander SFZ, CC BY 3.0: its header
credits the authors and says what changed (the upright's, `upright.sfz`, from VCSL's, CC0); `crates/instruments/piano/CREDITS.md` ships with
the release tarball (`licenses/piano-credits.md`) and the `.deb`
(`usr/share/doc/live-keys/piano-credits.md`), like the assets above. The orchestra's SFZs
(`crates/instruments/orchestra/*.sfz`) are adapted from the SFZ files of VSCO 2 Community
Edition, VCSL and Karoryfer's War Tuba, Weresax and Bear Sax, CC0 like their samples; their
headers and `crates/instruments/orchestra/CREDITS.md` (shipped as `orchestra-credits.md`, the
same way) credit them anyway. A new sample source is CC0 or CC BY, its licence read in its own
LICENSE file, and goes into that file.
