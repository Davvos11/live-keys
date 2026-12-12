# Generates brass.sfz: python3 brass.py <sfz dir> <analysis.tsv> > ../brass.sfz
# (README.md has the steps).
from sfzgen import Writer, main, sustained_family, sustained_header

INSTRUMENTS = ["Ensemble", "Trumpet", "Horn", "Trombone", "Tuba"]
# (name, held): held ones loop while the key is down.
ARTICULATIONS = [("Sustain", True), ("Muted", True), ("Staccato", False)]
# poly/*.sfz, as included by Programs/2-solo-poly.sfz (so their samples resolve from Programs/).
TUBA = "war-tuba/Programs/"
# Per instrument and articulation: the SFZs, the first playing, the rest filling the keys it
# lacks. Trombone and tuba have no muted recordings: they play open.
SOURCES = {
    "Trumpet": [["vsco2/TrumpetSus"], ["vsco2/TrumpetStraightMuteSus", "vsco2/TrumpetSus"], ["vsco2/TrumpetStac"]],
    "Horn": [["vsco2/FHornSus"], ["vsco2/FHornMute", "vsco2/FHornSus"], ["vsco2/FHornStac"]],
    "Trombone": [["vsco2/TromboneSus"], ["vsco2/TromboneSus"], ["vsco2/TromboneStac"]],
    "Tuba": [[TUBA + "sustain_cnd"], [TUBA + "sustain_cnd"], [TUBA + "staccato_cnd"]],
}
# The ensemble: each instrument over its part of the keyboard (unison where they overlap,
# each turned down by the number sounding there).
ENSEMBLE = {"Tuba": (28, 50), "Trombone": (40, 62), "Horn": (50, 72), "Trumpet": (60, 84)}
RELEASE = 0.4


def generate(sfz_dir, analysis):
    out = Writer(analysis)
    out.w(sustained_header(
        "Brass",
        "Versilian Studios Chamber Orchestra 2 Community Edition (VSCO 2 CE) 1.1.0\n"
        "// (https://github.com/sgossner/VSCO-2-CE): trumpet, horn, trombone; Karoryfer Samples'\n"
        "// War Tuba (https://github.com/sfzinstruments/karoryfer.war-tuba). Both CC0 1.0.",
        "instrument", RELEASE))
    sustained_family(out, sfz_dir, INSTRUMENTS, ARTICULATIONS, SOURCES, ENSEMBLE, RELEASE)
    return out


if __name__ == "__main__":
    main(generate)
