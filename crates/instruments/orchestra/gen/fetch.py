# Downloads samples for generating an SFZ (before there's a manifest to install from):
# python3 fetch.py <sample folder> < paths   (paths as `<family>.py --samples` prints them)
# Skips files already there. The sources mirror `SOURCES` in ../src/samples.rs.
import os
import sys
import urllib.parse
import urllib.request

SOURCES = {
    "vsco2": ("sgossner/VSCO-2-CE", "28092772094b2d9f1148d84cea97f4545b8c687d"),
    "vcsl": ("sgossner/VCSL", "c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e"),
    "war-tuba": ("sfzinstruments/karoryfer.war-tuba", "5b62dd6ef6b00281bb734769e44a63f5e013018a"),
    "weresax": ("sfzinstruments/karoryfer.weresax", "a4d756b21d2a573aca0d840cce7e71ba5effd4c6"),
    "bear-sax": ("sfzinstruments/karoryfer.bear-sax", "7abb3c652525a15dfac80e1b5dfbba9964ee568f"),
    "black-and-blue-basses": ("sfzinstruments/karoryfer.black-and-blue-basses", "6e7d674cdb41be7a54dbccb15472401ad01099b9"),
    "meatbass": ("sfzinstruments/karoryfer.meatbass", "ac9e859564bda286ab5ec672d00ff1aa2fef2895"),
}

root = sys.argv[1]
for line in sys.stdin:
    path = line.rstrip("\n")
    target = os.path.join(root, path)
    if not path or os.path.isfile(target):
        continue
    folder, rest = path.split("/", 1)
    repository, commit = SOURCES[folder]
    url = f"https://raw.githubusercontent.com/{repository}/{commit}/{urllib.parse.quote(rest)}"
    os.makedirs(os.path.dirname(target), exist_ok=True)
    with urllib.request.urlopen(url) as response, open(target + ".part", "wb") as out:
        out.write(response.read())
    os.rename(target + ".part", target)
    print(path, file=sys.stderr)
