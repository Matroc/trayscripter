#!/bin/sh
# Regenerate the pictures the documentation embeds.
#
# Each menu is rendered by trayscripter itself (`--render-menu` writes a
# self-contained document: symbols are base64 mask images, so there is no font
# to load and no external file to fetch), then rasterised by headless Chromium
# at twice the panel size, so the screenshots are sharp on a HiDPI screen.
#
# Usage: scripts/doc-images.sh
#   TRAYS   the binary to render with (default target/release/trayscripter)
set -eu

TRAYS=${TRAYS:-target/release/trayscripter}
OUT=docs/images

if [ ! -x "$TRAYS" ]; then
    echo "build the release binary first (cargo build --release)" >&2
    exit 1
fi
if ! command -v chromium >/dev/null 2>&1; then
    echo "chromium is required to regenerate $OUT" >&2
    exit 1
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM HUP

# `fixture width height output`: the panel is content-sized and anchored at
# 8,8, so the numbers below are the panel plus its shadow and a few pixels of
# margin — a smaller window clips the widest row, a taller one adds empty space.
shot() {
    fixture=$1
    width=$2
    height=$3
    output=$4
    "$TRAYS" --render-menu "$fixture" --out "$tmp/menu.html"
    chromium --headless --no-sandbox --disable-gpu --hide-scrollbars \
        --force-device-scale-factor=2 \
        --screenshot="$OUT/$output" --window-size="$width,$height" \
        "file://$tmp/menu.html" >/dev/null 2>&1
    echo "$OUT/$output"
}

shot testdata/manual/styled.5s.sh 270 510 menu-styled.png
shot testdata/manual/overview.1m.sh 250 350 menu-overview.png
shot testdata/manual/images.1m.sh 380 400 menu-images.png

"$TRAYS" --render-tray testdata/manual/overview.1m.sh --out "$OUT/tray-icon.png"
echo "$OUT/tray-icon.png"
