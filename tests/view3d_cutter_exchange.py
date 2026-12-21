"""Compare a real saved split from the UI against SolidCraft and two STEP readers."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq


def solidcraft(directory, source, tag):
    report = directory / (tag + '.json')
    subprocess.run(['solidcraft-cli', 'run', str(source), '--validation', 'each_feature',
                    '--quiet', '--json-out', str(report)], check=True)
    data = json.loads(report.read_text(encoding="utf-8-sig"))
    return sorted(item["volume_mm3"] for item in data["bodies"])


def verify(directory, radius, package, edited):
    expected = sorted([10*math.pi*radius**2, 20*math.pi*radius**2, 8000-10*math.pi*radius**2])
    sample = directory / 'fixture.json'
    commands = [
        ('solid.box', dict(length=40, width=20, height=10, body_name='Block')),
        ('solid.cylinder', dict(radius=radius, height=20, base=[20, 10, -5], body_name='Tool')),
        ('solid.split_body', dict(body='Block', tool=dict(body='Tool', point=[20+radius, 10, 5]))),
    ]
    script = dict(commands=[dict(command=k, params=v) for k, v in commands])
    sample.write_text(json.dumps(script), encoding='utf8')
    ref = solidcraft(directory, sample, 'reference')
    assert len(ref) == 3 and all(abs(x-y) < 1e-4 for x,y in zip(expected, ref)), ref
    print('SolidCraft R', radius, ref)
    if not edited:
        return
    design = json.loads(edited.read_text(encoding='utf-8-sig'))
    assert design['format'] == 'solidarcad.sketch/15'
    tools = [p for p in design['profiles'] if p['base']['key']=='cylinder']
    assert len(tools)==1 and len(design['profiles'])==3
    tools[0]['base']['args']['radius'] = radius
    source = directory / 'trial.sldrcad'
    source.write_text(json.dumps(design), encoding='utf8')
    dest = directory / f'parts-{radius}'
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    got = []
    for path in sorted(dest.glob('*.step')):
        shape = cq.importers.importStep(str(path)).val()
        assert shape.isValid() and len(shape.Solids())==1
        check = solidcraft(directory, path, path.stem)
        assert len(check)==1 and abs(check[0]-shape.Volume())<1e-4
        got.append(shape.Volume())
    assert len(got)==3 and all(abs(a-b)<1e-4 for a,b in zip(sorted(got),ref)), got
    print('Preview 5, STEP via SolidCraft and CadQuery', sorted(got))


if __name__ == '__main__':
    package = Path(sys.argv[1]).resolve()
    edited = Path(sys.argv[2]).resolve(strict=True) if len(sys.argv)>2 else None
    with tempfile.TemporaryDirectory() as work:
        for radius in [4,5]:
            verify(Path(work), radius, package, edited)
