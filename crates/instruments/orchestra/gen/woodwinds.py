# Generates woodwinds.sfz: python3 woodwinds.py <sfz dir> <analysis.tsv> > ../woodwinds.sfz
# (README.md has the steps).
from sfzgen import Writer, main, sustained_family, sustained_header

INSTRUMENTS = ["Ensemble", "Flute", "Piccolo", "Oboe", "Clarinet", "Bassoon"]
# (name, held): held ones loop while the key is down.
ARTICULATIONS = [("Sustain", True), ("Vibrato", True), ("Staccato", False)]
# Per instrument and articulation: the SFZs, the first playing, the rest filling the keys it
# lacks. The piccolo and clarinet have no vibrato recordings (a clarinet plays without), the
# bassoon's cover only part of its range; the flute's staccatos start a few keys up.
SOURCES = {
    "Flute": [["vsco2/FluteSusNV"], ["vsco2/FluteSusVib"], ["vsco2/FluteStac", "vsco2/FluteSusNV"]],
    "Piccolo": [["vsco2/PiccoloSus"], ["vsco2/PiccoloSus"], ["vsco2/PiccoloStac", "vsco2/PiccoloSus"]],
    "Oboe": [["vsco2/OboeSusNV"], ["vsco2/OboeSusVib"], ["vsco2/OboeStac"]],
    "Clarinet": [["vsco2/ClarinetSus"], ["vsco2/ClarinetSus"], ["vsco2/ClarinetStac", "vsco2/ClarinetSus"]],
    "Bassoon": [["vsco2/BassoonSus"], ["vsco2/BassoonVib", "vsco2/BassoonSus"], ["vsco2/BassoonStac", "vsco2/BassoonSus"]],
}
# The piccolo sounds an octave above where VSCO maps it (its written pitch).
SHIFTS = {"vsco2/PiccoloSus": 12, "vsco2/PiccoloStac": 12}
# The ensemble: each instrument over its part of the keyboard (unison where they overlap,
# each turned down by the number sounding there).
ENSEMBLE = {"Bassoon": (34, 57), "Clarinet": (50, 72), "Oboe": (60, 84), "Flute": (67, 96)}
RELEASE = 0.4


def generate(sfz_dir, analysis):
    out = Writer(analysis)
    out.w(sustained_header(
        "Woodwinds",
        "Versilian Studios Chamber Orchestra 2 Community Edition (VSCO 2 CE) 1.1.0, by\n"
        "// Sam Gossner and contributors (https://github.com/sgossner/VSCO-2-CE), CC0 1.0.",
        "instrument", RELEASE))
    sustained_family(out, sfz_dir, INSTRUMENTS, ARTICULATIONS, SOURCES, ENSEMBLE, RELEASE, shifts=SHIFTS)
    return out


if __name__ == "__main__":
    main(generate)
