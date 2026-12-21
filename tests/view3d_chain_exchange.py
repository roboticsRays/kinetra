"""Compare sketch-driven cuts, both results and rejected edits with SolidCraft and CadQuery."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(directory, shift, package, edited):
    expected = [1500 + shift * 200, 6500 - shift * 200]
    points = [[5 + shift, -2], [5 + shift, 10], [15 + shift, 20], [15 + shift, 25]]
    commands = [
        ('solid.box', dict(length=40, width=20, height=10, body_name='Block')),
        ('sketch.create', dict(plane='XY')),
        ('sketch.line', dict(points=points)),
        ('sketch.finish', {}),
        ('solid.split_body', dict(body='Block', sketch=2, curves=['l1', 'l2', 'l3'])),
    ]
    script = directory / 'fixture.json'
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])), encoding='utf8')
    ref = solidcraft(directory, script, 'reference')
    assert len(ref) == 2 and all(abs(x-y) < 1e-4 for x,y in zip(expected, ref)), ref
    print('SolidCraft', shift, ref)
    if not edited:
        return
    design = json.loads(edited.read_text(encoding='utf-8-sig'))
    assert design['format'] == 'solidarcad.sketch/17'
    assert len(design['profiles']) == 2
    source = directory / 'trial.sldrcad'
    design['sketches'][0]['book']['ops'][0][1]['points'] = points
    source.write_text(json.dumps(design), encoding='utf8')
    dest = directory / f'parts-{shift}'
    exe = str(package/'SolidarCAD.exe')
    subprocess.run([exe, '--export-components', str(source), str(dest)], check=True, stdout=subprocess.DEVNULL)
    actual = []
    for path in sorted(dest.glob('*.step')):
        shape = cq.importers.importStep(str(path)).val()
        assert shape.isValid() and len(shape.Solids()) == 1
        value = shape.Volume()
        ref = solidcraft(directory, path, f'reimport-{shift}-{path.stem}')
        assert len(ref) == 1 and abs(ref[0]-value) < 1e-4
        actual.append(value)
    print('Preview 5', shift, actual)
    assert len(actual) == 2 and all(abs(x-y) < 1e-4 for x,y in zip(expected, sorted(actual))), actual
    if shift == 0:
        design['sketches'][0]['book']['ops'][0][1]['points'] = points[:2]
        source.write_text(json.dumps(design), encoding='utf8')
        dest = directory/'invalid'
        process = subprocess.run([exe,'--export-components', str(source), str(dest)], capture_output=True)
        assert process.returncode != 0 and not list(dest.glob('*.step'))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as name:
        for shift in [0, 3]:
            verify(Path(name), shift, Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv)>2 else None)

