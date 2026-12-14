#!/usr/bin/env bash
# Makes the thumbnails of the starter documents that the desktop app ships: for each file
# `starters/KEY.flm`, the picture `pages/thumbnails/KEY.svg` of the upper part of the
# rendered document, which the welcome window shows on the starter's card.
#
#     flm-app/make-thumbnails.sh
#
# Run it after a change of a shipped starter, or after a change of the HTML output that the
# thumbnails are to show, and commit the pictures.
#
# Each starter is copied with sample values for its variables, rendered to HTML by the `flm`
# of this checkout, and printed by Chrome on a narrow page; Poppler then converts the upper
# part of the page to SVG, its text as outlines, so that a picture needs no font.
#
# Needs a Rust toolchain, Google Chrome or Chromium (the variable CHROME may give its path),
# Poppler's `pdftocairo`, and a network connection: the page loads MathJax, and the starters
# may cite works.
set -euo pipefail

cd "$(dirname "$0")"
work=target/thumbnails
pictures=pages/thumbnails

# The sample values of the variables `@@NAME…@@` and `@@DATE…@@`. The date is fixed, so that
# the pictures of an unchanged starter stay the same.
name="Document Title"
date=2027-01-01

# The page, in CSS pixels: the width at which the document is laid out, the margin, and the
# height of the part shown, which has the proportions of the card's sheet (`--sheet-ratio` in
# `pages/welcome.css`). The printed page is taller, so that no page break falls in the part
# shown.
width=400
margin=30
height=$((width * 1294 / 1000))
page_height=$((height * 3 / 2))

# The part shown, in points (72 to the inch, where CSS has 96 pixels to the inch).
shown_width=$((width * 72 / 96))
shown_height=$((height * 72 / 96))

chrome=${CHROME:-}
if [ -z "$chrome" ]; then
    for candidate in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" google-chrome chromium chromium-browser; do
        if command -v "$candidate" > /dev/null; then chrome=$candidate; break; fi
    done
fi
if [ -z "$chrome" ]; then echo "Missing program: Google Chrome or Chromium" >&2; exit 1; fi
if ! command -v pdftocairo > /dev/null; then echo "Missing program ‘pdftocairo’ (Poppler)" >&2; exit 1; fi

rm -rf "$work"
mkdir -p "$work" "$pictures"
rm -f "$pictures"/*.svg

for starter in starters/*.flm; do
    key=$(basename "$starter" .flm)
    sed -e "s/@@NAME\(_YAML_SQ_ESCAPED\)\{0,1\}@@/$name/g" \
        -e "s/@@DATE\(_YAML_SQ_ESCAPED\)\{0,1\}@@/$date/g" "$starter" > "$work/$key.flm"
    cargo run --quiet --manifest-path ../Cargo.toml -p flm -- render "$work/$key.flm" -p html -o "$work/$key.html"
    echo "<style>@page { size: ${width}px ${page_height}px; margin: ${margin}px }</style>" >> "$work/$key.html"
    "$chrome" --headless --disable-gpu --no-pdf-header-footer --virtual-time-budget=20000 \
        --user-data-dir="$PWD/$work/chrome" --print-to-pdf="$work/$key.pdf" "file://$PWD/$work/$key.html" 2> "$work/$key.chrome.log"
    pdftocairo -svg -f 1 -l 1 -x 0 -y 0 -W "$shown_width" -H "$shown_height" \
        -paperw "$shown_width" -paperh "$shown_height" -nocenter -noshrink "$work/$key.pdf" "$work/$key.svg"
    # Two decimals are enough for a picture of this size, and halve the file.
    sed -E 's/(\.[0-9]{2})[0-9]+/\1/g' "$work/$key.svg" > "$pictures/$key.svg"
    echo "$pictures/$key.svg"
done
