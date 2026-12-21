"""Validate the packaged 3D sample with independent geometry readers."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

source = Path(sys.argv[1]).resolve(strict=True)
expected = 48000 + 1164 * math.pi
shape = cq.importers.importStep(str(source)).val()
assert shape.isValid() and len(shape.Solids()) == 1
bounds = shape.BoundingBox()
assert all(abs(a - b) < 1e-4 for a, b in zip(
    [bounds.xlen, bounds.ylen, bounds.zlen], [80, 50, 28]))
assert abs(shape.Volume() - expected) < 1.e-4
for x in [-25, 0, 25]:
    assert not shape.Solids()[0].isInside((x, 0, 6))
assert shape.Solids()[0].isInside((11, 0, 20))
assert shape.Solids()[0].isInside((32, 0, 6))
print('CadQuery', cq.__version__, 'one valid solid, 3 bores, 80 x 50 x 28 mm, volume', shape.Volume())
with tempfile.TemporaryDirectory() as work:
    report = Path(work) / 'solidcraft.json'
    subprocess.run(['solidcraft-cli', 'run', '--in', str(source), '--validation', 'each_feature',
                    '--quiet', '--json-out', str(report)], check=True)
    data = json.loads(report.read_text(encoding='utf-8-sig'))
    assert len(data['bodies']) == 1
    v = data['bodies'][0]['volume_mm3']
    assert abs(v - expected) < 1.e-4
    print('SolidCraft CLI, one solid, volume', v)

