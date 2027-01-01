#!/usr/bin/env bash
# Put both Finder extensions in an app bundle, before it is signed.
# Usage: stage.sh APP FIGCRAFT_QL VERSION [APP_ID]
set -euo pipefail
app="$1" bin="$2" short="${3%%-*}" app_id="${4:-ai.storyteller.figcraft}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

for kind in Preview Thumbnail; do
  point="$(tr '[:upper:]' '[:lower:]' <<<"$kind")"
  contents="$app/Contents/PlugIns/FigCraft$kind.appex/Contents"
  mkdir -p "$contents/MacOS"
  cp "$bin" "$contents/MacOS/FigCraft$kind"
  sed -e "s/@KIND@/$kind/g" -e "s/@POINT@/$point/g" -e "s/@APP_ID@/$app_id/g" -e "s/@SHORT_VERSION@/$short/g" \
    "$here/Info.plist.in" >"$contents/Info.plist"
  plutil -lint "$contents/Info.plist"
done
