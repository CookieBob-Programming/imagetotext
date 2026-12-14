#!/usr/bin/env bash
# Installiert Tesseract-Sprachdaten in den Nutzer-Datenbereich.
# Nutzung: ./setup.sh [eng] [deu] ...   (ohne Argumente: eng)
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
    echo "$lang ist bereits installiert."
  else
    echo "Lade $lang nach $dest ..."
    curl -fsSL -o "$dest/$lang.traineddata" "$base/$lang.traineddata"
  fi
done

# Die TSV-Konfiguration liegt bei vielen Distributionen nicht im Nutzerpfad.
if [ -d /usr/share/tessdata/configs ] && [ ! -d "$dest/configs" ]; then
  cp -r /usr/share/tessdata/configs "$dest/configs"
fi

echo "Fertig. TESSDATA_PREFIX muss nicht gesetzt werden."
