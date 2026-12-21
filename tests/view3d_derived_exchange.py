"""Compare Preview 5 multi-body features with installed SolidCraft and CadQuery.
Pass the folder of saved UI examples to check regenerated STEP as well.
"""
import csv
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


CASES = {
    'cells': ('Сборка', 'boundary_fill', dict(tools=['A', 'B'], cells=[[1, 1, 1]])),
    'motion': ('Зазор', 'bounding_solid', dict(bodies=['A', 'B'], margin=0)),
    'fingers': ('Пластины', 'finger_joint', dict(bodies=['A', 'B'], count=3,
                                                 clearance=0.1, edge_offset=0, inverted=False)),
    'tabs': ('Шипы', 'tab_slot', dict(tab_plates=['A'], slot_plates=['B'],
                                     count=2, clearance=0.1, tab_width=6)),
    'beads': ('Массив', 'pattern.path', dict(bodies=['A'], path_sketch='Path',
                                             path=['l1'], count=3, spacing=5,
                                             orientation='identical', flip=False)),
}


def verify(work, package, case, edited):
    title, key, args = CASES[case]
    fixture = json.loads((package / f'view3d-{case}.sldrcad').read_text('utf8'))
    commands = []
    def add(command, **params):
        commands.append(dict(command=command, params=params))
    for label, p in zip('AB', fixture['profiles']):
        add('solid.box', **p['base']['args'], operation='new', body_name=label)
    if case == 'beads':
        add('sketch.create', name='Path', plane='XY')
        for cmd, params in fixture['sketches'][0]['book']['ops']:
            add('sketch.' + cmd, **params)
        add('sketch.finish')
    add('solid.' + key, **args)
    script = work / f'{case}.json'
    script.write_text(json.dumps(dict(commands=commands)), encoding='utf8')
    ref = solidcraft(work, script, case + '-ref')
    print(case, 'SolidCraft', ref, flush=True)
    file = edited / (title + '.sldrcad') if edited else package / f'view3d-{case}-result.sldrcad'
    if not edited and not file.exists():
        return
    content = file.read_bytes()
    model = json.loads(content)
    assert model['format'] == 'solidarcad.sketch/25', file
    outputs = [i for i, part in enumerate(model['profiles']) if part['base']['key'] == key]
    assert len(outputs) == (2 if case in ('tabs', 'fingers', 'beads') else 1), outputs
    dest = work / ('out-' + case)
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(file), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    assert file.read_bytes() == content
    paths = sorted(dest.glob('*.step'))
    assert len(paths) == len(ref), (case, paths, ref)
    with (dest/'components.csv').open(encoding='utf-8-sig', newline='') as stream:
        _, *rows = csv.reader(stream, delimiter=';')
    assert [row[-1] for row in rows] == [path.name for path in paths]
    assert [int(row[0]) for row in rows] == list(range(1, len(paths)+1))
    volumes = []
    for i, path in enumerate(paths):
        shape = cq.importers.importStep(str(path)).val()
        assert shape.isValid() and len(shape.Solids()) == 1
        v, = solidcraft(work, path, case + path.stem)
        # The finger relief extends up to 1e-6 mm past the planar stock.
        # OCCT sewing shifts the integrated volume slightly at those seams.
        # Keep the independent native-to-native comparison below at 1e-4.
        delta = abs(v - shape.Volume())
        if case == 'fingers':
            print(path.name, 'OCCT delta mm3', delta)
            assert delta < 3e-4 and delta / v < 2e-8
        else:
            assert delta < 1e-4
        if case == 'beads':
            assert abs(shape.BoundingBox().ymin - i*5) < 1e-5
        assert abs(float(rows[i][-2].replace(',', '.')) - v) < 1e-4
        volumes.append(v)
    print(case, 'Preview 5 STEP', sorted(volumes), flush=True)
    assert len(volumes) == len(ref) and all(abs(x-y) < 1e-4 for x,y in zip(sorted(volumes), ref))


if __name__ == '__main__':
    package = Path(sys.argv[1]).resolve()
    edited = Path(sys.argv[2]).resolve() if len(sys.argv)>2 else None
    with tempfile.TemporaryDirectory() as work:
        for case in CASES:
            verify(Path(work), package, case, edited)

