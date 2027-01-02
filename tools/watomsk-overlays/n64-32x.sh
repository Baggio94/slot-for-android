#!/bin/sh
# The Nintendo 64's and the Sega 32X's overlay masters (assets/watomsk/),
# made with ImageMagick, by the rules of export.py: 1080 high, the 4:3
# window cut for the full height, each side's pieces centred in its room,
# and a band logo for the screens narrower than the picture.
#
# Usage: n64-32x.sh <Watomsk 1080p dir> <32X logo.png> <assets/watomsk dir>
#
# * Nintendo 64: Watomsk's own (N64/N64.png), its light and logo re-centred.
# * 32X: his pack has none. slot.'s, in the style of his Sega ones: their
#   grid, the SEGA of his Master System across the 32X's own logo (its red
#   made as bright as his, its black shadow kept over the grid), a red light
#   alone on the left (no POWER strip: Siham, 2026-12-29).
set -eu
src=$1 logo=$2 out=$3
t=$(mktemp -d); trap 'rm -r "$t"' EXIT

# The window's inner shadow, the same in all his 4:3 frames.
for s in 16x9 3x2; do magick "$out/nes-$s.png" -alpha extract "$t/window-$s.png"; done
# sides <key> <light> <its y> <its width> <logo> <its y> <its width>: both side
# frames. Each piece is centred in its room at that height, and shrunk so that
# its width (its glow or grid not counted) takes 84% of a narrower room.
piece() { # <piece> <width> <room> -> $t/p.png, pw, ph
  k=$(awk "BEGIN { k = $3 * 0.84 / $2; print (k < 1 ? k : 1) * 100 }")
  magick "$1" -resize "$k%" "$t/p.png"
  pw=$(magick "$t/p.png" -format %w info:) ph=$(magick "$t/p.png" -format %h info:)
}
sides() {
  for shape in "16x9 1920 240" "3x2 1620 90"; do
    set -- "$1" "$2" "$3" "$4" "$5" "$6" "$7" $shape
    magick -size "$9x1080" xc:black "$t/side.miff"
    room=${10}
    piece "$2" "$4" "$room"
    magick "$t/side.miff" "$t/p.png" -geometry "$(printf %+d%+d $(((room - pw) / 2)) $(($3 - ph / 2)))" \
      -composite "$t/side.miff"
    piece "$5" "$7" "$room"
    magick "$t/side.miff" "$t/p.png" -geometry "$(printf %+d%+d $(($9 - room + (room - pw) / 2)) $(($6 - ph / 2)))" \
      -composite -fill black -draw "rectangle $room,0 $(($9 - room - 1)),1080" \
      "$t/window-$8.png" -alpha off -compose CopyOpacity -composite \
      -define png:exclude-chunk=date,time -depth 8 "PNG32:$out/$1-$8.png"
  done
}

# --- Nintendo 64: light 124..202 x 942..1018, logo and its two lines from the top.
magick "$src/N64/N64.png" -background black -flatten "$t/n64.png"
magick "$t/n64.png" -crop 100x90+113+936 +repage "$t/n64-light.png"
magick "$t/n64.png" -crop 90x760+1708+0 +repage "$t/n64-logo.png"
sides n64 "$t/n64-light.png" 981 38 "$t/n64-logo.png" 380 75
magick "$t/n64.png" -crop 90x448+1708+308 +repage -rotate -90 \
  -define png:exclude-chunk=date,time -depth 8 "PNG24:$out/n64-band.png"

# --- Sega 32X
short=88
# Its logo without the TM: the red parts, then the black ones under them.
magick "$logo" -crop 1826x711+0+0 +repage -trim +repage -strip "$t/l.png"
magick "$t/l.png" -alpha extract -resize "x$short" "$t/shape.png"
magick "$t/l.png" -background black -flatten -channel R -separate -level 0,67% -resize "x$short" "$t/red.png"
long=$(magick "$t/shape.png" -format %w info:)
# SEGA, off the grid it stands on: how blue each point is.
magick "$out/mastersystem-16x9.png" -background black -flatten -crop 34x99+1822+308 +repage -rotate -90 \
  \( +clone -channel B -separate \) \( -clone 0 -channel R -separate \) -delete 0 \
  -compose MinusSrc -composite -auto-level -level 12%,85% -trim +repage -resize "${short}x" "$t/sega.png"
sh=$(magick "$t/sega.png" -format %h info:)
gap=16 w=$((sh + gap + long))
bw=$((w + 260)) bh=240
x=$(((bw - w) / 2)) y=$(((bh - short) / 2))
# The grid of his Sega frames: lines 24 apart, fading out.
magick -size 24x24 xc:black -fill white -draw "rectangle 11,0 12,23 rectangle 0,11 23,12" "$t/tile.png"
magick -size "${bw}x${bh}" "tile:$t/tile.png" \
  \( -size "${bw}x${bh}" xc: -fx "0.32*exp(-pow((i-w/2)/(w*0.29),4))*exp(-pow((j-h/2)/(h*0.33),2))" \) \
  -compose Multiply -composite -define png:color-type=2 "$t/grid.png"
magick "$t/grid.png" -set colorspace sRGB -type TrueColor \
  \( -size "${long}x${short}" xc:black "$t/shape.png" -alpha off -compose CopyOpacity -composite \) \
    -geometry "+$((x + sh + gap))+$y" -compose Over -composite \
  \( -size "${long}x${short}" "xc:#e6000f" "$t/red.png" -alpha off -compose CopyOpacity -composite \) \
    -geometry "+$((x + sh + gap))+$y" -compose Over -composite \
  \( -size "${short}x${sh}" "xc:#1f63b5" "$t/sega.png" -alpha off -compose CopyOpacity -composite -background none -rotate -90 \) \
    -geometry "+$x+$y" -compose Over -composite \
  -define png:exclude-chunk=date,time -depth 8 "PNG24:$out/sega32x-band.png"
magick "$out/sega32x-band.png" -rotate 90 "$t/32x-logo.png"
magick -size 200x200 xc:black \
  \( -size 200x200 xc: -fx "0.42*exp(-pow(hypot(i-99.5,j-99.5)/34,1.3))" \
     \( +clone -fill black -colorize 100 \) \( +clone \) -combine \) -composite \
  -fill "#d80000" -draw "circle 99.5,99.5 99.5,90.5" -fill "#ff2a22" -draw "circle 99.5,99.5 99.5,93" \
  -fill "#ff8a80" -draw "circle 98,97.5 98,95" "$t/32x-light.png"
sides sega32x "$t/32x-light.png" 954 18 "$t/32x-logo.png" 380 88
