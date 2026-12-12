# Generates strings.sfz: python3 strings.py <vsco sfz dir> <analysis.tsv> > ../strings.sfz
# (README.md has the steps).
from sfzgen import Layers, Writer, main

SECTIONS = ["Full", "Violins", "Violas", "Cellos", "Contrabass", "Solo violin", "Harp"]
ARTICULATIONS = ["Sustain", "Tremolo", "Pizzicato", "Spiccato"]
SECTION_CC, ARTIC_CC = 200, 201
SOURCES = {  # section -> articulation -> VSCO file
    "Violins": ["ViolinEnsSusVib", "ViolinEnsTrem", "ViolinEnsPizz", "ViolinEnsSpic"],
    "Violas": ["ViolaEnsSusVib", "ViolaEnsTrem", "ViolaEnsPizz", "ViolaEnsSpic"],
    "Cellos": ["CelloEnsSusVib", "CelloEnsTrem", "CelloEnsPizz", "CelloEnsSpic"],
    "Contrabass": ["ContrabassSusVB", "ContrabassTrem", "ContrabassPizz", "ContrabassSpic"],
    "Solo violin": ["SViolinVib", "SViolinTrem", "SViolinPizz", "SViolinSpic"],
}
# The full section: each section over its part of the keyboard (unison where they overlap,
# each turned down by the number sounding there).
FULL = {"Contrabass": (24, 47), "Cellos": (36, 67), "Violas": (48, 74), "Violins": (55, 86)}
SOLO = {"Contrabass", "Solo violin"}

HEADER = """\
// live-keys' Strings.
//
// Samples: Versilian Studios Chamber Orchestra 2 Community Edition (VSCO 2 CE) 1.1.0, by
// Sam Gossner and contributors (https://github.com/sgossner/VSCO-2-CE), CC0 1.0. Mapping
// adapted from its SFZ files (CC0 too); generated, with the levels and loop points
// measured by live-keys-orchestra's `analyse_samples` example (VSCO's sustains aren't
// looped, and its recordings' levels vary a lot from key to key: each region's volume
// brings its sample to one level per velocity layer).
// Samples resolve against the downloaded sample folder.
//
// Controllers 200–207 (beyond MIDI's 0–127, so a keyboard's knobs can't move them):
// 200 section, 201 articulation (a choice each, as the control's value 0..=1),
// 202 dynamics (velocity tracking), 203 brightness (±12 dB above 1.5 kHz), 204 tune
// (±100 ct), 205 stereo width, 206 attack and 207 release (the sustained articulations'),
// 208 expression (a control, so it can be mapped; it multiplies with CC 11's), 209 layers
// (sustains' and tremolos' soft/loud recordings: by velocity, or crossfaded by the mod wheel).
// CC 11 is expression too, CC 7 volume, CC 10 pan.

<control>
set_hdcc200=0
set_hdcc201=0
set_hdcc202=0.6
set_hdcc203=0.5
set_hdcc204=0.5
set_hdcc205=1
set_hdcc206=0
set_hdcc207=0.25
set_hdcc208=1
set_hdcc209=0

<global>
amplitude_oncc7=100
amplitude_curvecc7=4
pan_oncc10=100
pan_curvecc10=1
amplitude_oncc11=100
amplitude_curvecc11=4
amplitude_oncc208=100
amplitude_curvecc208=4
amp_veltrack=0
amp_veltrack_oncc202=100
fil_type=hsh cutoff=1500 fil_gain_oncc203=12 fil_gain_curvecc203=1
pitch_oncc204=100 pitch_curvecc204=1
width=0 width_oncc205=100
"""


def generate(sfz_dir, analysis):
    from sfzgen import regions_of
    out = Writer(analysis)
    out.w(HEADER)
    layers = Layers(list(FULL.values()))
    for ai, artic in enumerate(ARTICULATIONS):
        sustained = ai < 2
        for section in ["Violins", "Violas", "Cellos", "Contrabass", "Solo violin"]:
            si = SECTIONS.index(section)
            name = SOURCES[section][ai]
            regions = regions_of(sfz_dir, f"vsco2/{name}")
            release = regions[0].get("ampeg_release", "1")
            crossfade = 0.25 if section in SOLO else 0.5
            for wheel in ([False, True] if sustained else [None]):
                how = {None: "", False: ", layers by velocity", True: ", layers by the mod wheel"}[wheel]
                out.w(f"// {section}, {artic.lower()}{how} ({name}.sfz)")
                choices = [(SECTION_CC, si, len(SECTIONS)), (ARTIC_CC, ai, len(ARTICULATIONS))]
                out.emit(choices, regions, sustained, crossfade, release=release, wheel=wheel)
                if section in FULL:
                    out.w(f"// Full: {section}, {artic.lower()}{how}, keys {FULL[section][0]}–{FULL[section][1]}")
                    choices = [(SECTION_CC, 0, len(SECTIONS)), (ARTIC_CC, ai, len(ARTICULATIONS))]
                    out.emit(choices, regions, sustained, crossfade, FULL[section], layers, release=release, wheel=wheel)
    harp = regions_of(sfz_dir, "vsco2/Harp")
    out.w("// Harp (Harp.sfz), whatever the articulation")
    out.emit([(SECTION_CC, SECTIONS.index("Harp"), len(SECTIONS))], harp, False, 0,
             release=harp[0].get("ampeg_release", "12"))
    return out


if __name__ == "__main__":
    main(generate)
