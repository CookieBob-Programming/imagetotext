#!/usr/bin/env bash
# Installs Tesseract language data into the user data directory.
# Usage: ./setup.sh [eng] [deu] ...   (defaults to eng)
set -euo pipefail

dest="${XDG_DATA_HOME:-$HOME/.local/share}/tessdata"
base="https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main"

langs=("$@")
if [ ${#langs[@]} -eq 0 ]; then
  langs=(eng)
fi

mkdir -p "$dest"
for lang in "${langs[@]}"; do
  if [ -f "$dest/$lang.traineddata" ]; then
    echo "$lang is already installed."
  else
    echo "Downloading $lang to $dest ..."
    curl -fsSL -o "$dest/$lang.traineddata" "$base/$lang.traineddata"
  fi
done

# Many distributions do not put the TSV config in the user's search path.
if [ -d /usr/share/tessdata/configs ] && [ ! -d "$dest/configs" ]; then
  cp -r /usr/share/tessdata/configs "$dest/configs"
fi

echo "Done. TESSDATA_PREFIX does not need to be set."
