import json
import struct
import sys
import unittest
from collections import Counter
from pathlib import Path

root = Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'apps/desktop'))
from geometry import Plate
from step_writer import step


class ModelTest(unittest.TestCase):
    def test_reference(self):
        data=json.loads((root/'tests/fixtures/plate.json').read_text(encoding='utf-8-sig'))
        for case in data['cases']:
            p=Plate(width=case['width'])
            self.assertAlmostEqual(case['volume'],p.volume,delta=data['volumeTolerance'])
            self.assertEqual(p.distance,case['axisDistance'])
            self.assertEqual(p,Plate.load(p.dump()))

    def test_errors(self):
        for args in [dict(width=26),dict(diameter=20),dict(height=6),dict(width=float('nan')),dict(inset=-1)]:
            with self.assertRaises(ValueError):
                Plate(**args)
        with self.assertRaises(ValueError):
            Plate.load('{}')

    def test_mesh(self):
        for p in (Plate(),Plate(100,50,5,10,9),Plate(60,40,9,13,16)):
            mesh=p.stl()
            self.assertEqual(len(mesh),84+50*struct.unpack_from('<I',mesh,80)[0])
            edges=Counter()
            volume=0
            for record in struct.iter_unpack('<12fH',mesh[84:]):
                a,b,c=record[3:6],record[6:9],record[9:12]
                edges.update([(a,b),(b,c),(c,a)])
                volume+=sum(a[i]*(b[i-2]*c[i-1]-b[i-1]*c[i-2]) for i in range(3))/6
            self.assertTrue(all(n==1 and edges[b,a]==1 for (a,b),n in edges.items()))
            self.assertAlmostEqual(volume,p.volume,delta=.0002*p.volume)
            self.assertEqual(step(p).count('CYLINDRICAL_SURFACE'),2)

if __name__=='__main__':
    unittest.main()
