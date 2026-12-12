# Shared by the family scripts beside it (strings.py, …), which generate the orchestra's
# SFZs from VSCO 2 CE's own SFZ files and the levels and loop points the
# `analyse_samples` example measures. See README.md for the steps.
import math
import posixpath
import re
import sys

# Every sample is brought to one level (VSCO's recordings vary by 20 dB and more
# from key to key): a sustain's loop, a short note's loudest 100 ms, at TARGET for
# a layer played up to velocity 127, and less for a softer one by how far below 127
# its top velocity is: LAYER_SPAN dB over the whole range. The usual two layers
# (0–62, 63–127) are 9 dB apart; a single layer plays at TARGET, whatever the
# instrument, and its velocities only through Dynamics.
TARGET = -14.0
LAYER_SPAN = 9.0 * 127 / 65
XF = 10  # velocity crossfade half-width between a sustain's layers
WHEEL_CC = 1  # crossfades the layers in mod-wheel mode


def fmt(v):
    return f"{v:g}"


def choice_range(index, count):
    """The `locc`/`hicc` range a choice control's value lands in (value × 127)."""
    centre = index / (count - 1) * 127
    half = 127 / (count - 1) / 2
    return max(0, round(centre - half + 0.5, 1)), min(127, round(centre + half - 0.5, 1))


class Analysis:
    """`analyse_samples`' output: each sample's loudest level, loop level and loop."""

    def __init__(self, path):
        self.loops, self.loudest, self.loop_level = {}, {}, {}
        for line in open(path):
            sample, loud, level, start, end = line.rstrip('\n').split('\t')[:5]
            self.loudest[sample] = float(loud)
            if start:
                self.loops[sample] = (int(start), int(end))
                self.loop_level[sample] = float(level)


def regions_of(sfz_dir, name):
    """An SFZ's regions, each with the opcodes it inherits and its sample's `path`. `name`:
    the SFZ's path under `sfz_dir`, without `.sfz` — its source's folder, then its path in
    the source's repository (`vsco2/Harp`), as sample paths are."""
    prefix = posixpath.dirname(name) + "/"
    text = open(f"{sfz_dir}/{name}.sfz", encoding="latin-1").read()
    text = re.sub(r'//[^\n]*', '', text)
    tokens = re.findall(r'<\w+>|[\w]+=[^\n<]*?(?=\s+[\w]+=|\s*<|\s*\n|\s*$)', text)
    glob, group, control, out, region = {}, {}, {}, [], None
    header = None
    for t in tokens:
        if t.startswith('<'):
            header = t[1:-1]
            if region is not None:
                out.append(region)
                region = None
            if header == "group":
                group = {}
            if header == "region":
                region = {}
            continue
        k, v = t.split('=', 1)
        v = v.strip()
        if header == "region":
            region[k] = v
        elif header == "group":
            group[k] = v
        elif header == "global":
            glob[k] = v
        elif header == "control":
            control[k] = v
        if header == "region":
            region["__inherit"] = (dict(glob), dict(group), dict(control))
    if region is not None:
        out.append(region)
    result = []
    for r in out:
        g, gr, c = r.pop("__inherit")
        merged = {**g, **gr, **r}
        if "key" in merged:
            merged.update(lokey=merged["key"], hikey=merged["key"], pitch_keycenter=merged["key"])
        merged = {"lokey": "0", "hikey": "127", "pitch_keycenter": "60", **merged}
        merged["path"] = posixpath.normpath(prefix + c.get("default_path", "").replace("\\", "/") + merged["sample"].replace("\\", "/"))
        result.append(merged)
    return result


def fill_gaps(primary, fallback):
    """`primary`, and `fallback`'s regions clipped to the keys `primary` doesn't cover
    (a muted trumpet's lowest notes play open)."""
    covered = set()
    for r in primary:
        covered |= set(range(int(r["lokey"]), int(r["hikey"]) + 1))
    out = list(primary)
    for r in fallback:
        keys = [k for k in range(int(r["lokey"]), int(r["hikey"]) + 1) if k not in covered]
        while keys:
            run = [keys.pop(0)]
            while keys and keys[0] == run[-1] + 1:
                run.append(keys.pop(0))
            out.append({**r, "lokey": str(run[0]), "hikey": str(run[-1])})
    return out


def velocity_crossfade_rank(r):
    return (int(r.get("xfin_lovel", -1)), int(r.get("xfout_hivel", 128)))


def split_crossfades(regions, rank=velocity_crossfade_rank):
    """Regions whose layers crossfade (by velocity, `xfin_lovel`…, as VCSL's generated SFZs
    have them, or by a controller) with each layer given its share of the velocities
    instead, evenly, softest first: the generator makes its own crossfades. `rank`: a
    region's layer, ordered softest first (`lovel`/`hivel` regions are kept)."""
    keyed = {}
    for r in regions:
        if "lovel" in r or "hivel" in r:
            continue
        keyed.setdefault((r["lokey"], r["hikey"]), set()).add(rank(r))
    out = []
    for r in regions:
        r = {k: v for k, v in r.items() if not k.startswith("xf")}
        if (r["lokey"], r["hikey"]) in keyed and "lovel" not in r:
            layers = sorted(keyed[(r["lokey"], r["hikey"])])
            orig = next(o for o in regions if o["path"] == r["path"])
            i = layers.index(rank(orig))
            n = len(layers)
            r["lovel"], r["hivel"] = str(round(i * 128 / n)), str(round((i + 1) * 128 / n) - 1)
        out.append(r)
    return out


def shift(regions, semitones):
    """`regions` moved by `semitones`, keys and pitch together (a transposing instrument
    mapped at its written pitch, moved to where it sounds)."""
    return [{**r, **{k: str(int(r[k]) + semitones) for k in ("lokey", "hikey", "pitch_keycenter")}} for r in regions]


def clip(regions, lo, hi):
    """`regions` within keys `lo`..=`hi`."""
    out = []
    for r in regions:
        a, b = max(int(r["lokey"]), lo), min(int(r["hikey"]), hi)
        if a <= b:
            out.append({**r, "lokey": str(a), "hikey": str(b)})
    return out


class Layers:
    """How many of an ensemble's key ranges sound at a key."""

    def __init__(self, ranges):
        self.ranges = ranges
        self.boundaries = sorted({a for a, _ in ranges} | {b + 1 for _, b in ranges})

    def __call__(self, key):
        return sum(1 for a, b in self.ranges if a <= key <= b)


class Writer:
    def __init__(self, analysis):
        self.analysis = analysis
        self.lines = []
        self.samples = []

    def w(self, line):
        self.lines.append(line)

    def emit(self, choices, regions, sustained, crossfade, key_range=None, layer_count=None,
             release=None, wheel=None, one_shot=False, extra="", level_of=None):
        """One `<master>` of `regions`.

        `choices`: `(cc, index, count)` per choice control selecting it. `sustained`: looped
        while held, released by the Release control. `key_range`/`layer_count`: an ensemble's
        part (turned down by how many parts sound at a key). `wheel`: None, or whether this is
        the mod-wheel (True) or velocity (False) copy of a sustain's layers, chosen by
        controller 209. `one_shot`: plays to its end whatever the note-off (mallets).
        `extra`: more opcodes for the `<master>` (a vibrato's LFO). `level_of`: a sample
        path → the sample whose level sets its region's volume (ghost notes take their
        key's plain note's, keeping how far below it they were played).
        """
        a = self.analysis
        if wheel is not None:
            choices = choices + [(209, int(wheel), 2)]
        self.w("<master> " + " ".join(
            "locc{0}={1} hicc{0}={2}".format(cc, *map(fmt, choice_range(index, count)))
            for cc, index, count in choices))
        if sustained:
            self.w(f"loop_mode=loop_sustain loop_crossfade={crossfade}")
            self.w("ampeg_attack=0.001 ampeg_attack_oncc206=2 ampeg_release=0.05 ampeg_release_oncc207=3")
        elif one_shot:
            self.w(f"loop_mode=one_shot ampeg_attack=0.001 ampeg_release={release}")
        else:
            self.w(f"ampeg_attack=0.001 ampeg_release={release}")
        if extra:
            self.w(extra)
        # Velocity layers per key range (some keys have fewer recordings).
        layers_at = {}
        for r in regions:
            layers_at.setdefault((r["lokey"], r["hikey"]), set()).add(int(r.get("lovel", 0)))
        layers_at = {k: sorted(v) for k, v in layers_at.items()}
        groups = {}
        for r in regions:
            groups.setdefault(r.get("seq_length", "1"), []).append(r)
        for seq_length, rs in groups.items():
            self.w("<group>" + (f" seq_length={seq_length}" if seq_length != "1" else ""))
            for r in rs:
                lokey, hikey = int(r["lokey"]), int(r["hikey"])
                pieces = [(lokey, hikey)]
                if key_range:
                    lo, hi = max(lokey, key_range[0]), min(hikey, key_range[1])
                    if lo > hi:
                        continue
                    # Split where the number of parts sounding changes.
                    cuts = sorted({lo, hi + 1} | {k for k in layer_count.boundaries if lo < k <= hi})
                    pieces = [(cuts[i], cuts[i + 1] - 1) for i in range(len(cuts) - 1)]
                for (pa, pb) in pieces:
                    by = level_of(r["path"]) if level_of else r["path"]
                    measured = a.loop_level[by] if sustained else a.loudest[by]
                    lovels = layers_at[(r["lokey"], r["hikey"])]
                    layer = lovels.index(int(r.get("lovel", 0)))
                    top = lovels[layer + 1] - 1 if layer + 1 < len(lovels) else 127
                    volume = TARGET - LAYER_SPAN * (127 - top) / 127 - measured
                    if key_range:
                        volume -= 10 * math.log10(layer_count(pa))
                    ops = [f"sample={r['path']}", f"lokey={pa}", f"hikey={pb}", f"pitch_keycenter={r['pitch_keycenter']}"]
                    for k in ("tune", "offset"):
                        if k in r:
                            ops.append(f"{k}={r[k]}")
                    lovel, hivel = int(r.get("lovel", 0)), int(r.get("hivel", 127))
                    if wheel:
                        # The wheel crossfades the layers over its whole travel: layer k is
                        # full at k/(n−1) of it, fading to its neighbours'.
                        n = len(lovels)
                        centre = lambda k: round(k / (n - 1) * 127) if n > 1 else 0
                        if layer > 0:
                            ops += [f"xfin_locc{WHEEL_CC}={centre(layer - 1)}", f"xfin_hicc{WHEEL_CC}={centre(layer)}"]
                        if layer < n - 1:
                            ops += [f"xfout_locc{WHEEL_CC}={centre(layer)}", f"xfout_hicc{WHEEL_CC}={centre(layer + 1)}"]
                        lovel, hivel = 0, 127
                    elif sustained and hivel < 127:
                        ops += [f"xfout_lovel={hivel - XF}", f"xfout_hivel={hivel + XF}"]
                        hivel += XF
                    if sustained and lovel > 0:
                        ops += [f"xfin_lovel={lovel - XF}", f"xfin_hivel={lovel + XF}"]
                        lovel -= XF
                    ops += [f"lovel={lovel}", f"hivel={hivel}", f"volume={fmt(round(volume, 2))}"]
                    for k in ("lorand", "hirand", "seq_position"):
                        if k in r:
                            ops.append(f"{k}={r[k]}")
                    if sustained:
                        try:
                            s, e = a.loops[r["path"]]
                        except KeyError:
                            sys.exit(f"no loop for {r['path']}")
                        ops += [f"loop_start={s}", f"loop_end={e}"]
                    self.samples.append(r["path"])
                    self.w("<region> " + " ".join(ops))
        self.w("")

    def output(self):
        print("\n".join(self.lines))


class _Unmeasured:
    """Stands in for an analysis when only listing samples."""

    def __init__(self):
        from collections import defaultdict
        self.loudest = self.loop_level = defaultdict(float)
        self.loops = defaultdict(lambda: (0, 1))


def main(generate):
    """`<script> --samples <sfz dir>`: the samples the SFZ plays, one per line (to download,
    hash and analyse); `<script> <sfz dir> <analysis.tsv>`: the SFZ. `<sfz dir>` holds the
    sources' own SFZs, a folder per source as in the sample folder (README.md)."""
    if sys.argv[1] == "--samples":
        for path in sorted(set(generate(sys.argv[2], _Unmeasured()).samples)):
            print(path)
    else:
        generate(sys.argv[1], Analysis(sys.argv[2])).output()


def sustained_header(title, samples, who, release):
    """The header of a family of held instruments (brass, woodwinds): its controllers as
    `family::sustained_controls` makes them, `release` the Release control's default (s)."""
    return f"""// live-keys' {title}.
//
// Samples: {samples}
// Mapping generated by live-keys-orchestra's gen/ scripts from the sources' own SFZ files,
// with levels and loop points measured by its `analyse_samples` example: each region's
// volume brings its sample to one level per velocity layer, and sustains loop.
// Samples resolve against the downloaded sample folder.
//
// Controllers 200–209 (beyond MIDI's 0–127, so a keyboard's knobs can't move them):
// 200 {who}, 201 articulation (a choice each, as the control's value 0..=1),
// 202 dynamics (velocity tracking), 203 brightness (±12 dB above 1.5 kHz), 204 tune
// (±100 ct), 205 stereo width, 206 attack and 207 release (the sustained articulations'),
// 208 expression (it multiplies with CC 11's), 209 layers (sustains' soft/loud
// recordings: by velocity, or crossfaded by the mod wheel).
// CC 11 is expression too, CC 7 volume, CC 10 pan.

<control>
set_hdcc200=0
set_hdcc201=0
set_hdcc202=0.6
set_hdcc203=0.5
set_hdcc204=0.5
set_hdcc205=1
set_hdcc206=0
set_hdcc207={fmt(release / 3)}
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


def sustained_family(out, sfz_dir, instruments, articulations, sources, ensemble, release, crossfade=0.25,
                     shifts={}, ranks={}):
    """Emits a held family. `articulations`: `(name, held)` or `(name, held, extra opcodes)`.
    `sources[instrument][articulation]`: a list of SFZs, the first playing, the rest filling
    the keys it lacks; each an SFZ name, or a tuple of them played together (one's soft
    layers, another's loud). `ensemble`: instrument → key range, for choice 0. `shifts`:
    SFZ name → semitones to move its regions by. `ranks`: SFZ name → its layers' order
    (see `split_crossfades`), for one whose layers crossfade rather than split."""
    def load(names):
        regions = []
        for name in (names if isinstance(names, tuple) else (names,)):
            loaded = shift(regions_of(sfz_dir, name), shifts.get(name, 0))
            regions += split_crossfades(loaded, ranks[name]) if name in ranks else loaded
        return regions
    layers = Layers(list(ensemble.values()))
    for ai, (artic, sustained, *extra) in enumerate(articulations):
        extra = extra[0] if extra else ""
        for instrument in instruments[1:]:
            ii = instruments.index(instrument)
            names = sources[instrument][ai]
            regions = load(names[0])
            for fallback in names[1:]:
                regions = fill_gaps(regions, load(fallback))
            short_release = regions[0].get("ampeg_release", "1")
            label = " + ".join(n.split("/")[-1] for item in names for n in (item if isinstance(item, tuple) else (item,)))
            for wheel in ([False, True] if sustained else [None]):
                how = {None: "", False: ", layers by velocity", True: ", layers by the mod wheel"}[wheel]
                out.w(f"// {instrument}, {artic.lower()}{how} ({label})")
                choices = [(200, ii, len(instruments)), (201, ai, len(articulations))]
                out.emit(choices, regions, sustained, crossfade, release=short_release, wheel=wheel, extra=extra)
                if instrument in ensemble:
                    lo, hi = ensemble[instrument]
                    out.w(f"// {instruments[0]}: {instrument}, {artic.lower()}{how}, keys {lo}–{hi}")
                    choices = [(200, 0, len(instruments)), (201, ai, len(articulations))]
                    out.emit(choices, regions, sustained, crossfade, (lo, hi), layers, release=short_release, wheel=wheel, extra=extra)
