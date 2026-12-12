# Generating the families' SFZs

Each family's SFZ (`../<family>.sfz`) and manifest (`../<family>.sha256`) are generated here,
by the family's script (`strings.py`, `brass.py`, `woodwinds.py`, `mallets.py`,
`saxophones.py`, `bass.py`) on `sfzgen.py`. Edit the script, never the SFZ.

The scripts read the sources' own SFZ files, kept by path under one folder (`<sfz dir>`) a
subfolder per source, as the samples are (`../src/samples.rs`' `SOURCES`):

- `vsco2/*.sfz`: the SFZ files at the root of VSCO 2 CE at its pinned commit;
- `vcsl/<path>.sfz`: VCSL's generated SFZs, from its tag `v1.2.2-RC` (master has none; the
  samples they name are the same at the pinned commit), under their paths in the tag;
- `war-tuba/Programs/{sustain,staccato}_cnd.sfz`: War Tuba's `Programs/poly/*.sfz`;
  `bear-sax/Programs/{dynfade,staccato}_map.sfz`: Bear Sax's `Programs/poly/*.sfz` — both in
  `Programs/`, since `Programs/2-solo-poly.sfz` includes them and their sample paths resolve
  from there;
- `weresax/Programs/alto_map_{piano,forte}_condenser.sfz`: Weresax's, as they are;
- `black-and-blue-basses/Programs/*_map.sfz`: Black And Blue Basses' `Programs/maps/*.sfz`,
  in `Programs/` for the same reason;
- `meatbass/Programs/{pizz_basic,arco_looped_basic}_map.sfz`: Meatbass's, as they are.

Then, with `S` the sample folder (`~/.local/share/live-keys/samples`, or a scratch one):

```shell
python3 brass.py --samples <sfz dir> > files.txt      # the samples it plays
python3 -I fetch.py $S < files.txt                    # download those missing
cargo run -p live-keys-orchestra --example analyse_samples --release -- $S $(cat files.txt) > analysis.tsv
  # (paths have spaces: pass them through `tr '\n' '\0' | xargs -0`)
python3 brass.py <sfz dir> analysis.tsv > ../brass.sfz
python3 check_pitch.py ../brass.sfz analysis.tsv $S   # every keycenter against the samples
(cd $S && LC_ALL=C sort files.txt | tr '\n' '\0' | xargs -0 sha256sum) > ../brass.sha256
```

A new source goes into `SOURCES` in both `../src/samples.rs` and `fetch.py`. The family's
module (`../src/<family>.rs`) has its download size, controls and presets; `cargo test -p
live-keys-orchestra` checks them against the SFZ and manifest.
