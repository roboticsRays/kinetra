"""Compare both states of a two-sketch cascade with installed SolidCraft and CadQuery."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def reference(folder, source, tag):
    commands = [('solid.box', dict(length=40, width=20, height=10, body_name='Block'))]
    for index, (sketch, detail) in enumerate(zip(source['sketches'], source['profiles'][0]['details'])):
        args = detail['kind']['Model']['args']
        commands.extend([
            ('sketch.create', dict(plane='XY')),
            ('sketch.line', sketch['book']['ops'][0][1]),
            ('sketch.finish', {}),
            ('solid.split_body', dict(body='Block', sketch=2 + 2 * index, curves=args['curves'],
                                      keep_name_at=args['keep_name_at'])),
        ])
    path = folder / 'native.json'
    path.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])), encoding='utf8')
    solidcraft(folder, path, tag)
    parts = json.loads((folder / (tag + '.json')).read_text(encoding='utf-8-sig'))['bodies']
    assert len(parts) == 4 and all(body['closed'] for body in parts)
    return sorted(parts, key=lambda p: p['bbox']['min'][0])


def verify(package, directory):
    for name, x in [('before', 17), ('after', 44)]:
        path = package / f'view3d-cascade-{name}.sldrcad'
        source = json.loads(path.read_bytes())
        assert source['sketches'][0]['book']['ops'][0][1]['points'][2][0] == x
        assert len(set(p['component']['name'] for p in source['profiles'])) == 4
        expected = reference(directory, source, name)
        dest = directory / name
        subprocess.run([package / 'SolidarCAD.exe', '--export-components', path, dest], check=True)
        measured = []
        for f in dest.glob('*.step'):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            v = shape.Volume()
            box = shape.BoundingBox()
            measured.append(([box.xmin, box.ymin, box.zmin, box.xmax, box.ymax, box.zmax], v))
            back = solidcraft(directory, f, f'{name}-{f.stem}')
            assert len(back) == 1 and abs(back[0] - v) < 1e-4
        assert len(measured) == 4
        for (box, v), ref in zip(sorted(measured), expected):
            assert abs(v - ref['volume_mm3']) < 1e-4
            bounds = ref['bbox']['min'] + ref['bbox']['max']
            assert all(abs(a - b) < 1e-5 for a, b in zip(box, bounds))
        assert abs(sum(v for _, v in measured) - 8000) < 1e-4
        print('Cascade', name, [(round(b[0], 4), round(b[3], 4), round(v, 4))
                                for b, v in sorted(measured)])

        # A stale output count on disk must not start an edit or delete a body.
        source['sketches'][0]['book']['ops'][0][1]['points'][2][0] = 61 - x
        source['sketches'][0]['book']['ops'][0][1]['points'][3][0] = 61 - x
        bad = directory / f'invalid-{name}.sldrcad'
        bad.write_text(json.dumps(source), encoding='utf8')
        result = directory / f'bad-{name}'
        proc = subprocess.run([package / 'SolidarCAD.exe', '--export-components', bad, result],
                              capture_output=True)
        assert proc.returncode != 0 and not list(result.glob('*.step'))
        assert 'Изменилось число частей' in proc.stderr.decode('utf8'), proc.stderr


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
