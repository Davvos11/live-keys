# Checks a generated SFZ's pitch_keycenters (and tunes) against the samples:
#   python3 check_pitch.py <sfz> <analysis.tsv> <sample folder>
# `analyse_samples`' pitch estimate screens them; one more than half a semitone off is
# then measured again here — a quick estimate is easily fooled by a strong second harmonic
# (horns) or a low note: the fundamental within a semitone of the expected one whose first
# four harmonics hold the most energy, and whether it's really an octave higher (its odd
# harmonics, the expected note's 1st and 3rd, at the noise floor: under 0.1 % of the 2nd and
# 4th's — a violin's lowest notes have weak fundamentals, but not that weak) or lower (the
# half-frequency's 1st and 3rd holding as much as the expected note's 1st and 2nd). Those two
# are measured over a shorter stretch, as the best within ±0.2 semitones, so that vibrato or
# a slightly sharp note doesn't hide a harmonic.
# Prints what's still off: an octave (a mapping error) or a fraction (a tuning to correct;
# low brass scoops into its notes, so a fraction there is worth a listen, not a fix).
import math
import re
import struct
import sys

pitch = {}
for line in open(sys.argv[2]):
    fields = line.rstrip("\n").split("\t")
    m = re.search(r"pitch (-?[\d.]+)", fields[-1])
    if m:
        pitch[fields[0]] = float(m.group(1))


def mono(path):
    """The first channel of a WAV (PCM 16/24/32-bit or 32-bit float), and its rate."""
    data = open(path, "rb").read()
    pos, fmt, raw = 12, None, None
    while pos + 8 <= len(data):
        tag, size = data[pos:pos + 4], int.from_bytes(data[pos + 4:pos + 8], "little")
        if tag == b"fmt ":
            fmt = data[pos + 8:pos + 8 + size]
        elif tag == b"data":
            raw = data[pos + 8:pos + 8 + size]
        pos += 8 + size + (size & 1)
    kind, channels, rate = int.from_bytes(fmt[0:2], "little"), int.from_bytes(fmt[2:4], "little"), int.from_bytes(fmt[4:8], "little")
    width = int.from_bytes(fmt[14:16], "little") // 8
    if kind == 0xFFFE:  # extensible: the sub-format's first two bytes
        kind = int.from_bytes(fmt[24:26], "little")
    step = width * channels
    if kind == 3:
        values = struct.unpack(f"<{len(raw) // 4}f", raw[:len(raw) // 4 * 4])
        return list(values[::channels]), rate
    return [int.from_bytes(raw[i:i + width], "little", signed=True) for i in range(0, len(raw) - step + 1, step)], rate


def energy(x, frequency, rate):
    c = 2 * math.cos(2 * math.pi * frequency / rate)
    s1 = s2 = 0.0
    for v in x:
        s1, s2 = v + c * s1 - s2, s1
    return s1 * s1 + s2 * s2 - c * s1 * s2


def fundamental(path, expected):
    x, rate = mono(path)
    # The loudest stretch after the attack.
    hop = rate // 20
    start = max(range(2 * hop, max(2 * hop + 1, len(x) - 16384), hop), key=lambda i: sum(abs(v) for v in x[i:i + hop]))
    segment = x[start:start + 16384]
    def harmonics(note, which):
        f = 440 * 2 ** ((note - 69) / 12)
        return sum(energy(segment, h * f, rate) for h in which if h * f < rate / 2)
    found = max((expected + d / 10 for d in range(-10, 11)), key=lambda n: harmonics(n, (1, 2, 3, 4)))
    short = segment[:4096]
    def near(note, which):
        f = 440 * 2 ** ((note - 69) / 12)
        return sum(max(energy(short, h * f * 2 ** (d / 120), rate) for d in (-2, -1, 0, 1, 2)) for h in which if h * f < rate / 2)
    if near(found, (1, 3)) < 0.001 * near(found, (2, 4)):
        return found + 12
    # (Over the long stretch, and not below 40 Hz, which the stretch can't resolve.)
    if found - 12 >= 28 and harmonics(found - 12, (1, 3)) > harmonics(found, (1, 2)):
        return found - 12
    return found


seen = set()
for line in open(sys.argv[1]):
    if not line.startswith("<region>"):
        continue
    sample = re.search(r"sample=(.+?\.(?:wav|flac))", line).group(1)
    centre = int(re.search(r"pitch_keycenter=(\d+)", line).group(1))
    tune = re.search(r" tune=(-?\d+)", line)
    expected = centre - (int(tune.group(1)) / 100 if tune else 0)
    if sample in seen:
        continue
    seen.add(sample)
    if sample in pitch and abs(pitch[sample] - expected) <= 0.5:
        continue
    found = fundamental(f"{sys.argv[3]}/{sample}", expected)
    if abs(found - expected) > 0.5:
        print(f"{found - expected:+6.2f}  {sample} (keycenter {centre}, measured {found:.1f})")
