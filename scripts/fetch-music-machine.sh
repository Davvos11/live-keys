#!/usr/bin/env bash
# Copies live-keys' config and session data from the music machine into debug-data/ (gitignored),
# laid out as XDG folders so the GUI can run on it directly:
#
#   XDG_CONFIG_HOME=debug-data/music/config XDG_DATA_HOME=debug-data/music/data \
#     cargo run -p live-keys-gui --release
#
# (Run that on a scratch copy if the app should not save over the snapshot.)
#
# Usage: scripts/fetch-music-machine.sh [--with-samples] [user@host]
# Downloaded sample sets (~/.local/share/live-keys/samples) are skipped unless --with-samples.
set -euo pipefail

samples=0
host=david@david-music.local
for arg in "$@"; do
  case "$arg" in
    --with-samples) samples=1 ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) host=$arg ;;
  esac
done

dest="$(cd "$(dirname "$0")/.." && pwd)/debug-data/music"
mkdir -p "$dest/config/live-keys" "$dest/data/live-keys"

exclude=()
[[ $samples == 1 ]] || exclude=(--exclude=/samples/)

echo "config  <- $host:~/.config/live-keys/"
rsync -a --delete "$host:.config/live-keys/" "$dest/config/live-keys/"
echo "data    <- $host:~/.local/share/live-keys/"
rsync -a --delete "${exclude[@]}" "$host:.local/share/live-keys/" "$dest/data/live-keys/"

date -Is > "$dest/fetched-at"
echo "done: $dest"
