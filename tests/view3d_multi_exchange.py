"""Compare ordered pieces, names and STEP bounds with installed SolidCraft."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def reference(folder, x, point):
    commands = [
        ('solid.box', dict(length=40, width=20, height=10, body_name='Block')),
        ('sketch.create', dict(plane='XY')),
        ('sketch.line', dict(points=[[5, -3], [5, 26], [x, 26], [x, -3]])),
        ('sketch.finish', {}),
        ('solid.split_body', dict(body='Block', sketch=2, curves=['l1', 'l2', 'l3'], keep_name_at=point)),
    ]
    script = folder/'native.json'
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])), encoding='utf8')
    solidcraft(folder, script, 'reference')
    parts = json.loads((folder/'reference.json').read_text(encoding='utf-8-sig'))['bodies']
    assert len(parts) == 3 and parts[0]['name'] == 'Block'
    assert all(p['closed'] for p in parts)
    return parts


def verify(package, saved, folder):
    model = json.loads(saved.read_text(encoding='utf-8-sig'))
    assert model['format'] == 'solidarcad.sketch/19' and len(model['profiles']) == 3
    split = model['profiles'][0]['details'][0]['kind']['Model']
    assert split['args']['cuts'] == 2 and split['args']['plane'] == 'chain'
    source = folder/'trial.sldrcad'
    for i, (x, point) in enumerate([(17, split['args']['keep_name_at']), (21, [39, 10, 10]),
                                    (21, [1, 10, 5]), (21, [10, 5, 0]),
                                    (17, [5, 10, 5]), (17, [41, 10, 5]), (43, [1, 2, 3])]):
        model['sketches'][0]['book']['ops'][0][1]['points'] = [[5, -3], [5, 26], [x, 26], [x, -3]]
        split['args']['keep_name_at'] = point
        source.write_text(json.dumps(model, ensure_ascii=False), encoding='utf8')
        dest = folder/f'case-{i}'
        run = subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                             capture_output=True)
        paths = sorted(dest.glob('*.step'))
        if i >= 4:
            assert run.returncode != 0 and not paths, (x, point)
            print('Rejected', x, point)
            continue
        assert run.returncode == 0 and len(paths) == 3, run.stderr
        parts = reference(folder, x, point)
        volumes = []
        for path, ref in zip(paths, parts):
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            v = shape.Volume()
            assert abs(v-ref['volume_mm3']) < 1e-4, (path, v, ref)
            box = shape.BoundingBox()
            actual = [box.xmin, box.ymin, box.zmin, box.xmax, box.ymax, box.zmax]
            expected = ref['bbox']['min'] + ref['bbox']['max']
            assert max(abs(a-b) for a,b in zip(actual, expected)) < 1e-5
            back = solidcraft(folder, path, f'back-{i}-{path.stem}')
            assert len(back) == 1 and abs(back[0]-v) < 1e-4
            volumes.append(round(v, 4))
        assert abs(sum(volumes)-8000) < 1e-4
        print('SolidCraft, Preview 5, CadQuery', x, point, volumes)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as folder:
        verify(Path(sys.argv[1]), Path(sys.argv[2]), Path(folder))

