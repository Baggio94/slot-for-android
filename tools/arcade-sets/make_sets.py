#!/usr/bin/env python3
"""The arcade sets slot. knows, from FinalBurn Neo's own arcade dat at the
pinned FBNeo commit (scripts/build-home-core-android.sh):

    git show <pin>:"dats/FinalBurn Neo (ClrMame Pro XML, Arcade only).dat" > arcade.dat
    python3 tools/arcade-sets/make_sets.py arcade.dat > android/app/src/main/assets/arcade-sets.tsv

One line per set, tab-separated:
    set name
    the set whose files it also needs: its parent, or its board's BIOS
    "clone" of that set, "bios" (never a cart), or nothing
    the driver's folder and file (capcom/d_cps2): its board
    "v" for a vertical screen, or nothing
    the dat's title
    the ZIP of recorded sounds it plays, for the few that have one
    for a clone sharing files with its original, how many are its own: a ZIP
    with no more than those needs the original's beside it
The Neo Geo is left out: tools/neogeo-sets has its own list and shelf."""
import sys
import xml.etree.ElementTree as ET

NEO_GEO = {'neogeo', 'neocdz'}

root = ET.parse(sys.argv[1]).getroot()
for game in root.iter('game'):
    name = game.get('name', '').strip().lower()
    title = ' '.join((game.findtext('description') or '').split())
    driver = game.get('sourcefile', '').removesuffix('.cpp')
    if not name or not title or '\t' in title:
        continue
    if name in NEO_GEO or driver.startswith('neogeo/'):
        continue
    needs = (game.get('romof') or game.get('cloneof') or '').lower()
    kind = 'bios' if game.get('isbios') == 'yes' else 'clone' if game.get('cloneof') else ''
    video = game.find('video')
    tall = 'v' if video is not None and video.get('orientation') == 'vertical' else ''
    row = [name, needs, kind, driver, tall, title]
    # The dat names the ZIP only when it isn't the game's own name.
    if game.find('sample') is not None:
        row.append((game.get('sampleof') or name).lower())
    roms = [r for r in game.findall('rom') if r.get('status') != 'nodump']
    own = sum(1 for r in roms if not r.get('merge'))
    if kind == 'clone' and own < len(roms):
        row += [''] * (7 - len(row)) + [str(own)]
    print('\t'.join(row))
