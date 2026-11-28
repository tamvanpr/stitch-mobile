#!/usr/bin/env bash
# Generate adaptive/legacy launcher icons and the Play Store icon from
# assets/logo-src.* (the final scissors logo). Runs in CI only.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$(find "$ROOT/assets" -maxdepth 1 -type f -name 'logo-src.*' | head -n 1)"
if [ -z "$SRC" ]; then
  echo "::error::assets/logo-src.* is missing" >&2
  exit 1
fi

if command -v magick >/dev/null 2>&1; then CONV="magick"; else CONV="convert"; fi

RES="$ROOT/app/src/main/res"
ART="$ROOT/artifacts"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$ART" "$RES/values"

# 1. Normalize to a 1024px RGBA PNG, preserving any transparency.
"$CONV" "$SRC" -background none -alpha on -resize 1024x1024 \
  -gravity center -extent 1024x1024 "$TMP/norm.png"

ALPHA_MEAN="$("$CONV" "$SRC" -alpha extract -format '%[fx:mean]' info:)"
ALPHA_PCT="$(awk -v m="$ALPHA_MEAN" 'BEGIN { printf "%.1f", m * 100 }')"
BBOX="$("$CONV" "$TMP/norm.png" -format '%@' info:)"

# 2. Adaptive background: dominant/edge color of the logo, teal fallback.
DOM="$(printf '%s\n' "$("$CONV" "$SRC" -format %c histogram:info:- | sort -nr | head -n 1)" \
  | grep -o '#[0-9A-Fa-f]\{6,8\}' | head -n 1 || true)"
CORNER="$(printf '%s\n' "$("$CONV" "$SRC" -crop 1x1+0+0 +repage -format %c info:)" \
  | grep -o '#[0-9A-Fa-f]\{6,8\}' | head -n 1 || true)"
BG_HEX="#0F766E"
if awk -v m="$ALPHA_MEAN" 'BEGIN { exit !(m > 0.99) }'; then
  if [ -n "$CORNER" ]; then BG_HEX="${CORNER:0:7}"; fi
elif [ -n "$DOM" ]; then
  BG_HEX="${DOM:0:7}"
fi

cat > "$RES/values/ic_launcher_background.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="ic_launcher_background">$BG_HEX</color>
</resources>
XML

# 3. Foreground content: trim transparent edges, fit to the 66% safe zone.
if awk -v m="$ALPHA_MEAN" 'BEGIN { exit !(m < 0.99) }'; then
  "$CONV" "$TMP/norm.png" -trim +repage "$TMP/content.png"
else
  cp "$TMP/norm.png" "$TMP/content.png"
fi

for entry in mdpi:108 hdpi:162 xhdpi:216 xxhdpi:324 xxxhdpi:432; do
  density="${entry%%:*}"
  px="${entry##*:}"
  safe="$(( px * 66 / 100 ))"
  dir="$RES/mipmap-$density"
  mkdir -p "$dir"
  "$CONV" "$TMP/content.png" -background none -resize "${safe}x${safe}" \
    -gravity center -extent "${px}x${px}" "$dir/ic_launcher_foreground.png"
  "$CONV" "$dir/ic_launcher_foreground.png" -channel RGB -evaluate set 100% +channel \
    "$dir/ic_launcher_foreground_monochrome.png"
done

# 4. Legacy icons: rounded square and circle masks.
legacy() {
  local size="$1" out="$2" mask="$3"
  local inner=$(( size * 80 / 100 ))
  "$CONV" -size "${size}x${size}" "xc:$BG_HEX" "$TMP/content.png" \
    -resize "${inner}x${inner}" -gravity center -composite "$TMP/base.png"
  if [ "$mask" = "round" ]; then
    local r=$(( (size - 1) / 2 ))
    "$CONV" "$TMP/base.png" \
      \( +clone -alpha transparent -fill white -draw "circle ${r},${r} ${r},0" \) \
      -compose CopyOpacity -composite "$out"
  elif [ "$mask" = "rounded" ]; then
    local rad=$(( size * 20 / 100 )) last=$(( size - 1 ))
    "$CONV" "$TMP/base.png" \
      \( +clone -alpha transparent -fill white \
         -draw "roundrectangle 0,0 ${last},${last} ${rad},${rad}" \) \
      -compose CopyOpacity -composite "$out"
  else
    cp "$TMP/base.png" "$out"
  fi
}

for entry in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  density="${entry%%:*}"
  px="${entry##*:}"
  dir="$RES/mipmap-$density"
  mkdir -p "$dir"
  legacy "$px" "$dir/ic_launcher.png" rounded
  legacy "$px" "$dir/ic_launcher_round.png" round
done

# 5. Play Store 512px opaque icon, shipped as a CI artifact.
legacy 512 "$ART/playstore-icon.png" none

echo "logo source : $SRC"
echo "content bbox: $BBOX (trimmed from 1024x1024)"
echo "alpha       : $ALPHA_PCT%"
echo "background  : $BG_HEX"
identify -format 'generated  : %wx%h %[channels]\n' "$ART/playstore-icon.png"
echo "icons generated from the final scissors logo"
