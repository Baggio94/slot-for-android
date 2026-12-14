import io
import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

import import_oldset as oldset


def webp(colour):
    buf = io.BytesIO()
    Image.new('RGB', (64, 40), colour).save(buf, 'WEBP')
    return buf.getvalue()


OLD = {
    '11111111': {'support-texture': 'GB/support-texture/11111111.png'},   # in no dat
    '22222222': {'support-texture': 'GBC/support-texture/22222222.png'},  # only a logo here
    '33333333': {'support-texture': 'GB/support-texture/33333333.png'},   # scanned here
    '44444444': {'support-texture': 'GB/support-texture/44444444.png'},   # GBC here
    'AAAAAAAA': {'support-texture': 'NDS/support-texture/AAAAAAAA.png'},  # not ours
    'pokemon-radical-red': {'name': 'Pokemon Radical Red', 'crcs': ['55555555'],
                            'support-texture': 'GBA/support-texture/pokemon-radical-red.png'},
    'pokemon-ash-gray': {'name': 'Pokemon Ash Gray', 'aka': ['Pokemon Ash Grey'],
                         'crcs': ['66666666'],
                         'support-texture': 'GBA/support-texture/pokemon-ash-gray.png'},
    'mother-3-english': {'name': 'Mother 3 English', 'aka': ['Mother 3'],
                         'support-texture': 'GBA/support-texture/mother-3-english.png'},
}


class ImportOldSet(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.out = Path(self.tmp.name)
        (self.out / '.state').mkdir()
        scan = ['support-texture', 'us', 'files/aa/scan.png']
        self.write('GB.json', {'33333333': [scan]})
        self.write('GB.names.json', {'33333333': 'Scanned (USA)'})
        self.write('GBC.json', {'22222222': [['wheel', 'eu', 'files/bb/logo.png']], '44444444': []})
        self.write('GBC.names.json', {'22222222': 'Asterix (France)', '44444444': 'Colour (USA)'})
        self.write('GBA.json', {})
        self.write('GBA.names.json', {})
        self.write('.state/GBC.derived.json', {'22222222': 'CAFEBABE'})
        self.write('HACKS.json', {'radical red': [['support-texture', 'wor', 'files/cc/rr.png']]})
        self.write('HACKS.names.json', {'radical red': 'Pokémon Radical Red'})
        self.write('HACKS.platforms.json', {'radical red': 'GBA'})
        self.asked = []

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name, value):
        (self.out / name).write_text(json.dumps(value), encoding='utf-8')

    def read(self, name):
        return json.loads((self.out / name).read_text(encoding='utf-8'))

    def get(self, url):
        self.asked.append(url)
        if not url.endswith('.webp'):
            raise AssertionError(f'asked {url}: the old set serves WebP')
        return webp((len(self.asked) * 40 % 256, 90, 120))

    def test_labels_go_only_where_there_is_none(self):
        count = oldset.build(self.out, OLD, self.get)
        gb, gbc = self.read('GB.json'), self.read('GBC.json')
        self.assertEqual(gb['11111111'][0][:2], ['support-texture', 'wor'])
        self.assertEqual(gb['33333333'][0][2], 'files/aa/scan.png', 'a scan is never replaced')
        self.assertEqual(gbc['22222222'][0][0], 'support-texture')
        self.assertEqual(gbc['22222222'][1][0], 'wheel', 'the logo stays behind the label')
        self.assertNotIn('22222222', self.read('.state/GBC.derived.json'))
        self.assertIn('44444444', gbc, 'a CRC32 goes to the system that lists it')
        self.assertNotIn('44444444', gb)
        self.assertNotIn('AAAAAAAA', gb)
        for entries in (gb['11111111'], gbc['22222222']):
            self.assertTrue((self.out / entries[0][2]).exists())
            with Image.open(self.out / entries[0][2]) as im:
                self.assertEqual((im.format, im.mode), ('PNG', 'RGB'))
        self.assertEqual(count['labels'], 3)

    def test_a_hack_joins_by_name_unless_a_hack_label_has_it(self):
        oldset.build(self.out, OLD, self.get)
        hacks, names = self.read('HACKS.json'), self.read('HACKS.names.json')
        self.assertEqual(hacks['radical red'][0][2], 'files/cc/rr.png')
        self.assertNotIn('55555555', self.read('GBA.json'))
        self.assertEqual(names['ash gray'], 'Pokémon Ash Gray')
        self.assertEqual(hacks['ash grey'], hacks['ash gray'])
        self.assertEqual(self.read('HACKS.platforms.json')['ash gray'], 'GBA')
        self.assertEqual(self.read('GBA.json')['66666666'], hacks['ash gray'])
        self.assertEqual(self.read('GBA.names.json')['66666666'], 'Pokémon Ash Gray (hack)')
        self.assertIn('mother 3 english', hacks)
        self.assertNotIn('mother 3', hacks, "the Japanese game's own name is not the hack's")
        reserved = [k for k, v in self.read('GBA.names.json').items() if v == 'Mother 3 English (hack)']
        self.assertEqual(len(reserved), 1, 'a hack with no CRC32 is found by Search')
        self.assertIn('slot. original', [s['name'] for s in self.read('HACKS.about.json')['sources']])

    def test_later_runs_ask_nothing_and_keep_it_all(self):
        oldset.build(self.out, OLD, self.get)
        first = {n: self.read(n) for n in ('GB.json', 'GBC.json', 'GBA.json', 'HACKS.json')}
        # import_hacks.py writes HACKS.json anew before this step on every run.
        self.write('HACKS.json', {'radical red': [['support-texture', 'wor', 'files/cc/rr.png']]})

        def nothing(url):
            raise OSError('unreachable')
        oldset.build(self.out, OLD, nothing)
        oldset.build(self.out, None, nothing)  # the old set gone
        for name, value in first.items():
            self.assertEqual(self.read(name), value, name)

    def test_a_scan_that_came_since_wins(self):
        oldset.build(self.out, OLD, self.get)
        gb = self.read('GB.json')
        gb['11111111'] = [['support-texture', 'eu', 'files/dd/new.png']]
        self.write('GB.json', gb)
        oldset.build(self.out, OLD, self.get)
        self.assertEqual(self.read('GB.json')['11111111'][0][2], 'files/dd/new.png')


if __name__ == '__main__':
    unittest.main()
