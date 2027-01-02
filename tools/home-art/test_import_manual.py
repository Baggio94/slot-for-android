import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location('manual', Path(__file__).with_name('import_manual.py'))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)


class TestManual(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.out = Path(self.tmp.name)
        self.count = len(json.loads(m.MANIFEST.read_text()))
        for p in m.PLATFORMS:
            m.write_map(self.out / f'{p}.json', {'00000001': [['wheel','wor','files/aa/other.png']]})
            m.write_map(self.out / f'{p}.names.json', {'00000001': 'Existing'})

    def test_add_idempotence_and_restore_names(self):
        count = len(m.read_map(self.out / 'GBC.json'))
        self.assertEqual(count, 1)
        self.assertEqual(m.merge(self.out)['added'], self.count)
        self.assertEqual(m.merge(self.out)['unchanged'], self.count)
        self.assertEqual(len(list((self.out/'files').rglob('*.png'))),
                         len({r['sha1'] for r in json.loads(m.MANIFEST.read_text())}))
        p = self.out/'GBC.names.json'
        data = m.read_map(p); del data['A1378C6B']; m.write_map(p, data)
        m.merge(self.out)
        self.assertEqual(m.read_map(p)['A1378C6B'], 'ModRetro Tetris')
        self.assertEqual(m.read_map(p)['00000001'], 'Existing')

    def test_conflict_preserved(self):
        p = self.out/'GBC.json'; data = m.read_map(p)
        old = [['support-texture','us','files/aa/other.png']]
        data['A1378C6B'] = old; m.write_map(p,data)
        self.assertEqual(m.merge(self.out)['conflicts'], 1)
        self.assertEqual(m.read_map(p)['A1378C6B'], old)
        self.assertFalse((self.out/'files').exists())

    def test_derived_replaced(self):
        p = self.out/'GBC.json'; data = m.read_map(p)
        data['A1378C6B'] = [['support-texture','us','files/aa/borrowed.png']]; m.write_map(p,data)
        state = self.out/'.state/GBC.derived.json'
        m.write_map(state, {'A1378C6B':'00000001'})
        self.assertEqual(m.merge(self.out)['added'], self.count)
        self.assertNotIn('A1378C6B',m.read_map(state))

    def test_a_strip_is_kept_beside_the_square_label(self):
        p = self.out/'GBC.json'; data = m.read_map(p)
        square = [['support-texture','us','files/aa/square.png'], ['wheel','wor','files/aa/logo.png']]
        data['39C432A4'] = square; data['13C70DE9'] = square; m.write_map(p, data)
        state = self.out/'.state/GBC.derived.json'
        m.write_map(state, {'13C70DE9': '39C432A4'})
        for _ in range(2):
            self.assertEqual(m.merge(self.out)['conflicts'], 0)
            for crc in ('39C432A4', '13C70DE9'):
                entries = m.read_map(p)[crc]
                self.assertEqual(entries[:2], square)
                self.assertEqual([e[0] for e in entries[2:]], ['support-strip'])
        # Its square label is still another dump's, asked for again as before.
        self.assertIn('13C70DE9', m.read_map(state))

    def test_dry_run(self):
        self.assertEqual(m.merge(self.out,dry_run=True)['added'], self.count)
        self.assertFalse((self.out/'files').exists())

    def test_missing_indexes_refused(self):
        (self.out/'GB.json').unlink()
        with self.assertRaises(FileNotFoundError): m.merge(self.out)

    def test_other_platform_conflict(self):
        p=self.out/'GB.json'; data=m.read_map(p); data['A1378C6B']=[]; m.write_map(p,data)
        self.assertEqual(m.merge(self.out)['conflicts'],1)
        self.assertNotIn('A1378C6B',m.read_map(self.out/'GBC.json'))

if __name__ == '__main__': unittest.main()
