#!/usr/bin/env python3
"""The arcade's marquees and logos of a trial harvest, made ready to publish on their own.

Harvesting them takes hours of ScreenScraper's quota, so a trial run's artifact is reused. Only
the arcade's files come out (ARCADE.json, its names and titles, the images they name): the
bucket's other indexes are neither read nor written. A generic marquee is cut on the game's name
(harvest.sign_only); a real one and a logo (Cart Studio's Logo Only) are the very files harvested.
"""
import argparse
import json
import re
from pathlib import Path

import harvest

FILE = re.compile(r'files/[0-9a-f]{2}/[0-9a-f]{40}\.(png|webp|jpg)')


def prepare(trial, out):
    """Write the set and return what it holds: games with a real sign, a cut one, no sign, a logo."""
    trial, out = Path(trial), Path(out)
    index, count = {}, {'real': 0, 'cut': 0, 'none': 0, 'logo': 0}
    for name, entry in json.loads((trial / 'ARCADE.json').read_text()).items():
        index[name] = []
        for kind, region, file in entry:
            if kind not in harvest.MARQUEES + (harvest.LOGO,):
                continue
            if not FILE.fullmatch(file):
                raise ValueError(f'{name}: {file!r} is not a file of the set')
            body = (trial / file).read_bytes()
            cut = harvest.sign_only(body, kind, name)
            rel = harvest.store(cut, out, webp=cut is not body)
            if not rel:
                raise ValueError(f'{name}: {file} is not an image the app accepts')
            index[name].append([kind, region, rel])
            count[{'marquee': 'real', harvest.LOGO: 'logo'}.get(kind, 'cut')] += 1
        if not harvest.labelled(index[name]):
            count['none'] += 1
    harvest.write_json(out / 'ARCADE.json', index)
    for part in ('names', 'titles'):
        held = json.loads((trial / f'ARCADE.{part}.json').read_text())
        harvest.write_json(out / f'ARCADE.{part}.json', {k: v for k, v in held.items() if index.get(k)})
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--trial', required=True, help='the unpacked artifact of a trial harvest')
    ap.add_argument('--out', required=True, help='a new folder for the set to publish')
    args = ap.parse_args()
    count = prepare(args.trial, args.out)
    files = list((Path(args.out) / 'files').rglob('*.*'))
    print(f"{count['real']} games with a real marquee, {count['cut']} with their name cut out of the "
          f"generic one, {count['none']} with none; {count['logo']} with a logo; {len(files)} files, "
          f"{sum(f.stat().st_size for f in files) / 1048576:.0f} MiB")


if __name__ == '__main__':
    main()
