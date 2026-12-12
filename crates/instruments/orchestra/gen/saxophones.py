# Generates saxophones.sfz: python3 saxophones.py <sfz dir> <analysis.tsv> > ../saxophones.sfz
# (README.md has the steps).
from sfzgen import Writer, main, sustained_family, sustained_header

INSTRUMENTS = ["Section", "Alto", "Tenor", "Baritone"]
# Vibrato: the sustains with a delayed pitch LFO (only the tenor was recorded with
# vibrato, sparsely: one layer, a sample every two keys).
VIBRATO = "pitchlfo_depth=20 pitchlfo_freq=5.2 pitchlfo_delay=0.35 pitchlfo_fade=0.6"
# (name, held[, extra opcodes]): held ones loop while the key is down.
ARTICULATIONS = [("Sustain", True), ("Vibrato", True, VIBRATO), ("Staccato", False)]
# Weresax's soft and loud long notes are maps of their own (condenser mic); Bear Sax's
# poly/*.sfz are included by Programs/2-solo-poly.sfz, so their samples resolve from there.
ALTO = ("weresax/Programs/alto_map_piano_condenser", "weresax/Programs/alto_map_forte_condenser")
TENOR = "vcsl/Aerophones/Reed Aerophones/Tenor Saxophone - "
BARITONE = "bear-sax/Programs/"
# Per instrument and articulation: the SFZs, the first playing, the rest filling the keys
# it lacks. The alto has no staccato recordings: it plays its long notes, cut at release.
SOURCES = {
    "Alto": [[ALTO], [ALTO], [ALTO]],
    "Tenor": [[TENOR + "Non-Vibrato"], [TENOR + "Non-Vibrato"], [TENOR + "Staccato"]],
    "Baritone": [[BARITONE + "dynfade_map"], [BARITONE + "dynfade_map"], [BARITONE + "staccato_map"]],
}
# Bear Sax's sustains crossfade soft to loud by the mod wheel (`_looped_p`, `_looped_f`).
RANKS = {BARITONE + "dynfade_map": lambda r: "_looped_f" in r["path"]}
# The section: each saxophone over its part of the keyboard (unison where they overlap,
# each turned down by the number sounding there).
ENSEMBLE = {"Baritone": (36, 55), "Tenor": (48, 67), "Alto": (56, 80)}
RELEASE = 0.4


def generate(sfz_dir, analysis):
    out = Writer(analysis)
    out.w(sustained_header(
        "Saxophones",
        "Karoryfer Samples' Weresax (alto, https://github.com/sfzinstruments/karoryfer.weresax)\n"
        "// and Bear Sax (baritone, https://github.com/sfzinstruments/karoryfer.bear-sax); the\n"
        "// Versilian Community Sample Library's tenor (https://github.com/sgossner/VCSL). All CC0 1.0.",
        "instrument", RELEASE))
    sustained_family(out, sfz_dir, INSTRUMENTS, ARTICULATIONS, SOURCES, ENSEMBLE, RELEASE, ranks=RANKS)
    return out


if __name__ == "__main__":
    main(generate)
