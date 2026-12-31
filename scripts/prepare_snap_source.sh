#!/usr/bin/env bash
# Stage the built .deb's file tree for the snapcraft `dump` part (see snap/snapcraft.yaml).
# Run after `npm run app:build` and before `snapcraft pack`.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUNDLE_DIR="$ROOT/src-tauri/target/release/bundle/deb"
DEB="$(ls -t "$BUNDLE_DIR"/downman_*_amd64.deb 2>/dev/null | head -n1)"

if [[ -z "$DEB" ]]; then
  echo "No .deb found under $BUNDLE_DIR — run 'npm run app:build' first." >&2
  exit 1
fi

DEST="$ROOT/snap/local/deb-root"
rm -rf "$DEST"
mkdir -p "$DEST"
dpkg-deb -x "$DEB" "$DEST"
dpkg-deb -f "$DEB" Version > "$ROOT/snap/local/version.txt"

echo "Prepared snap source from $(basename "$DEB") (version $(cat "$ROOT/snap/local/version.txt"))"
