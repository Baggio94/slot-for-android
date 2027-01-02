#!/bin/sh
# The arcade cart's bar without the screws and vents of its two wings: the
# hints (BACK, SIZE) are written there. Their places take the bar's own grain,
# from the plain part between them, at the same height.
#
#     sh tools/slot-bars/clear_arcade.sh assets/home/slot_front_arcade*.png
set -e
for png; do
    set -- # one wing (the left), then the other mirrored
    work=$(mktemp -d)
    cp "$png" "$work/bar.png"
    for side in left right; do
        magick "$work/bar.png" -crop 210x126+138+20 +repage "$work/plain.png"
        magick "$work/plain.png" \( +clone -flop \) \( "$work/plain.png" \) +append "$work/long.png"
        for place in 104x126+24+20 244x126+350+20; do
            size=${place%%+*}
            magick "$work/long.png" -crop "$size+100+0" +repage \
                \( -size "$size" xc:black -fill white -draw "rectangle 8,8 $((${size%x*} - 9)),117" -blur 0x3 \) \
                -alpha off -compose CopyOpacity -composite "$work/patch.png"
            magick "$work/bar.png" "$work/patch.png" -geometry "+${place#*+}" -compose Over -composite "$work/bar.png"
        done
        magick "$work/bar.png" -flop "$work/bar.png"
    done
    # The bar's own outline, untouched.
    magick "$work/bar.png" "$png" -compose CopyOpacity -composite -define png:color-type=6 -define png:compression-level=9 -strip "$png"
    rm -r "$work"
done
