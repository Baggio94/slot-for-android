#!/usr/bin/env python3
"""Add the Game Boy, Game Boy Color and Game Boy Advance labels of slot. original's art set
(art.slot-cfw.fyi, Brandon Kowalski's, imported with his permission, 2026-12-14) that slot.'s
own set has none of.

Only where the set has no label: a ScreenScraper scan, a contributed label or a hack label
is never replaced. A dump of the set that only had a logo, or nothing, gets the old label, and
so does a CRC32 that is in no dat (another dump, a translation, a hack). A hack the old set
keeps by name joins HACKS.json like the hack labels, unless a hack label already has it, with
its CRC32s in its system's index.

What was imported is kept in .state/OLDSET.json, so that later runs put it back without
asking the old set again (import_hacks.py writes HACKS.json anew each run). If the old set
cannot be reached, nothing changes.
"""
import argparse
import hashlib
import io
import json
import re
import urllib.request
from pathlib import Path

from PIL import Image

from import_hacks import MAX_WIDTH, extra_key, fill_edges, key_of, load, save, words

BASE = 'https://art.slot-cfw.fyi/'
PLATFORMS = ('GB', 'GBC', 'GBA')
LABEL_TYPES = ('support-texture', 'support-2D')
SOURCE = {'name': 'slot. original', 'source': BASE,
          'permission': 'Brandon Kowalski, author of slot. original, 2026-12-14',
          'credits': 'Brandon Kowalski'}


def fetch(url):
    req = urllib.request.Request(url, headers={'User-Agent': 'slot. art harvest'})
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def labelled(entry):
    return any(isinstance(e, list) and e and e[0] in LABEL_TYPES for e in entry or [])


def is_crc(key):
    return re.fullmatch(r'[0-9A-F]{8}', key) is not None


def prepare(body):
    """The old label as stored: opaque (transparent corners take the label's own colours, the
    app shows them black), at most MAX_WIDTH wide, as PNG. Nothing else is cut or changed."""
    with Image.open(io.BytesIO(body)) as im:
        im.load()
        has_alpha = 'A' in im.getbands() or 'transparency' in im.info
        im = im.convert('RGBA') if has_alpha else im.convert('RGB')
    if has_alpha:
        im = fill_edges(im, pale=256) if im.getchannel('A').getextrema()[0] < 255 else im.convert('RGB')
    if im.width > MAX_WIDTH:
        im = im.resize((MAX_WIDTH, round(im.height * MAX_WIDTH / im.width)), Image.LANCZOS)
    buf = io.BytesIO()
    im.save(buf, 'PNG', optimize=True)
    return buf.getvalue()


def title_of(name):
    """'Pokemon Ash Gray' -> 'Pokémon Ash Gray', as the hack labels write it."""
    return re.sub(r'^Pokemon\b', 'Pokémon', name.strip())


def build(out, old_index=None, get=fetch):
    """`old_index`: the old set's index.json as a dict (fetched when None). `get`: url -> bytes."""
    out = Path(out)
    state_path = out / '.state' / 'OLDSET.json'
    state = load(state_path) or {'crc': {}, 'hacks': {}}
    if old_index is None:
        try:
            old_index = json.loads(get(BASE + 'index.json'))
        except Exception as e:  # the old set gone: what was imported stays, nothing is added
            print(f'old set not reached ({e}): {len(state["crc"])} labels and '
                  f'{len(state["hacks"])} hacks put back from earlier runs only')
            old_index = {}

    idx = {p: load(out / f'{p}.json') for p in PLATFORMS}
    nms = {p: load(out / f'{p}.names.json') for p in PLATFORMS}
    derived = {p: load(out / '.state' / f'{p}.derived.json') for p in PLATFORMS}
    asked = {p: load(out / '.state' / f'{p}.asked.json') for p in PLATFORMS}
    hacks, hack_names = load(out / 'HACKS.json'), load(out / 'HACKS.names.json')
    hack_platforms = load(out / 'HACKS.platforms.json')
    count = {'labels': 0, 'hacks': 0, 'kept': 0, 'failed': 0}

    def stored(path):
        body = get(BASE + path.rsplit('.', 1)[0] + '.webp')  # the index names .png, it serves .webp
        png = prepare(body)
        sha = hashlib.sha1(png).hexdigest()
        rel = f'files/{sha[:2]}/{sha}.png'
        dest = out / rel
        if not dest.exists():
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(png)
        return rel

    def home(crc, fallback):
        """The system whose index or names already hold a CRC32, else the old set's."""
        return next((p for p in PLATFORMS if crc in idx[p] or crc in nms[p]), fallback)

    def put(platform, crc, rel, name=None):
        """The label on a CRC32 that has none; False when it has one already."""
        entries = idx[platform].get(crc, [])
        if labelled(entries) and not any(e[2] == rel for e in entries):
            return False
        idx[platform][crc] = [['support-texture', 'wor', rel]] + \
            [e for e in entries if e[0] not in LABEL_TYPES]
        if name:
            nms[platform].setdefault(crc, name)
        derived[platform].pop(crc, None)
        asked[platform].pop(crc, None)
        return True

    # New labels from the old set: a key of state is never asked again.
    for key, entry in sorted(old_index.items()):
        art = entry.get('support-texture') if isinstance(entry, dict) else None
        old_platform = art.split('/', 1)[0] if art else None
        if old_platform not in PLATFORMS:
            continue
        if is_crc(key):
            platform = home(key, old_platform)
            if f'{platform}|{key}' in state['crc'] or labelled(idx[platform].get(key)):
                continue
            try:
                state['crc'][f'{platform}|{key}'] = stored(art)
            except Exception as e:
                print(f'FAILED {platform} {key}: {e}')
                count['failed'] += 1
            continue
        if key in state['hacks']:
            continue
        title = title_of(entry.get('name') or key.replace('-', ' ').title())
        names = [title] + [title_of(a) for a in entry.get('aka', [])]
        crcs = [c.upper() for c in entry.get('crcs', []) if is_crc(c.upper())]
        if any(key_of(n, hack_names) for n in names) or \
                (crcs and all(labelled(idx[home(c, old_platform)].get(c)) for c in crcs)):
            continue  # a hack label or a scan has it already
        try:
            rel = stored(art)
        except Exception as e:
            print(f'FAILED {old_platform} {key}: {e}')
            count['failed'] += 1
            continue
        state['hacks'][key] = {'platform': old_platform, 'title': title, 'rel': rel,
                               'keys': [], 'crcs': crcs}
        main = words(title)
        for n in names:
            k = words(n)
            # Another name joins only if it says as much ("Mother 3" alone would be the
            # Japanese game's), unless the title is a Pokémon one: those need the word anyway.
            if k and (k == main or title.startswith('Pokémon') or len(k) >= len(main)) \
                    and ' '.join(k) not in hacks and ' '.join(k) not in state['hacks'][key]['keys']:
                state['hacks'][key]['keys'].append(' '.join(k))

    # Every imported label in place, this run's and earlier runs'.
    for slot_key, rel in state['crc'].items():
        platform, crc = slot_key.split('|')
        count['labels' if put(platform, crc, rel) else 'kept'] += 1
    for key, h in state['hacks'].items():
        platform, entry = h['platform'], ['support-texture', 'wor', h['rel']]
        for k in h['keys']:
            if k not in hacks:  # a hack label that came since wins
                hacks[k], hack_names[k], hack_platforms[k] = [entry], h['title'], platform
        for crc in h['crcs']:
            put(home(crc, platform), crc, h['rel'], f'{h["title"]} (hack)')
        if not h['crcs']:  # found by Cart Studio's Search all the same
            taken = set(idx[platform]) | set(nms[platform])
            reserved = h.get('reserved') or extra_key(platform, SOURCE['name'], key, taken)
            h['reserved'] = reserved
            idx[platform][reserved] = [entry]
            nms[platform][reserved] = f'{h["title"]} (hack)'
        count['hacks'] += 1

    for p in PLATFORMS:
        save(out / f'{p}.json', idx[p])
        save(out / f'{p}.names.json', nms[p])
        for name, value in (('derived', derived[p]), ('asked', asked[p])):
            if value or (out / '.state' / f'{p}.{name}.json').exists():
                save(out / '.state' / f'{p}.{name}.json', value)
    save(out / 'HACKS.json', hacks)
    save(out / 'HACKS.names.json', hack_names)
    save(out / 'HACKS.platforms.json', hack_platforms)
    about_path = out / 'HACKS.about.json'
    about = load(about_path) or {'sources': [], 'artists': {}}
    if state['crc'] or state['hacks']:
        about['sources'] = [s for s in about.get('sources', []) if s.get('name') != SOURCE['name']]
        about['sources'].append(SOURCE)
        about_path.write_text(json.dumps(about, ensure_ascii=False, indent=1), encoding='utf-8')
    state_path.parent.mkdir(parents=True, exist_ok=True)
    save(state_path, state)
    print(f'slot. original labels: {count["labels"]} on CRC32s ({count["kept"]} already had one), '
          f'{count["hacks"]} hacks by name, {count["failed"]} failed')
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--out', required=True)
    args = ap.parse_args()
    build(args.out)


if __name__ == '__main__':
    main()
