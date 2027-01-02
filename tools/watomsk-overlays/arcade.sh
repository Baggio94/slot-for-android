#!/bin/sh
# The arcade's four overlay masters (assets/watomsk/), made with ImageMagick
# from Watomsk's own Arcade frames, by the rules of n64-32x.sh: 1080 high,
# the 4:3 window cut for the full height, each side's piece centred in its
# room, and a band logo for the screens narrower than the picture.
#
# `upright` is for the games of a screen standing on its side: the window is
# 3:4, with the room a square screen leaves (135) at its sides. A wider
# screen centres the same pieces in the room it has.
#
# Usage: arcade.sh <Watomsk 1080p dir> <assets/watomsk dir>
set -eu
src=$1 out=$2
t=$(mktemp -d); trap 'rm -r "$t"' EXIT

# The window's inner shadow, the same in all his 4:3 frames, and the 3:4 one:
# its two ends side by side.
for s in 16x9 3x2; do magick "$out/nes-$s.png" -alpha extract "$t/window-$s.png"; done
magick "$t/window-16x9.png" \( -clone 0 -crop 540x1080+105+0 +repage \) \
  \( -clone 0 -crop 540x1080+1275+0 +repage \) -delete 0 +append "$t/window-upright.png"

# piece <file> <its width, grid not counted> <room> -> $t/p.png, pw, ph
piece() {
  k=$(awk "BEGIN { k = $3 * 0.84 / $2; print (k < 1 ? k : 1) * 100 }")
  magick "$1" -resize "$k%" "$t/p.png"
  pw=$(magick "$t/p.png" -format %w info:) ph=$(magick "$t/p.png" -format %h info:)
}
# put <file> <width> <y of its middle> <room> <x of the room>
put() {
  piece "$1" "$2" "$4"
  magick "$t/side.miff" "$t/p.png" -geometry "$(printf %+d%+d $(($5 + ($4 - pw) / 2)) $(($3 - ph / 2)))" \
    -composite "$t/side.miff"
}

for pair in ArcadeClassics:arcade CPS1:cps1 CPS2:cps2 CPS3:cps3; do
  name=${pair%:*} key=${pair#*:}
  magick "$src/Arcade/$name.png" -background black -flatten "$t/a.png"
  # The coin's light, and the logo on its grid, both about their own middle.
  magick "$t/a.png" -crop 96x110+98+886 +repage "$t/light.png"
  magick "$t/a.png" -crop 170x488+1711+102 +repage "$t/logo.png"
  for shape in "16x9 1920 240" "3x2 1620 90" "upright 1080 135"; do
    set -- $shape
    magick -size "$2x1080" xc:black "$t/side.miff"
    put "$t/light.png" 70 941 "$3" 0
    put "$t/logo.png" 108 346 "$3" $(($2 - $3))
    magick "$t/side.miff" -fill black -draw "rectangle $3,0 $(($2 - $3 - 1)),1080" \
      "$t/window-$1.png" -alpha off -compose CopyOpacity -composite \
      -define png:exclude-chunk=date,time -depth 8 "PNG32:$out/$key-$1.png"
  done
  magick "$t/logo.png" -rotate -90 -resize 74% -gravity center -crop x118+0+0 +repage \
    -define png:exclude-chunk=date,time -depth 8 "PNG24:$out/$key-band.png"
done
