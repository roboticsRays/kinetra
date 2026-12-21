"""Re-open saved Preview 5 history edits, validate STEP in both readers."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(work, package, path, array):
    contents = path.read_bytes()
    model = json.loads(contents)
    profiles = model['profiles']
    ids = [p['model_id'] for p in profiles]
    n = len(ids)
    assert len(set(ids)) == n
    commands = []
    def add(key, **params):
        commands.append(dict(command=key, params=params))
    if array:
        assert n == 4 and ids[:3] == [1, 3, 4]
        add('solid.box', length=2, width=2, height=2, body_name='Block')
        add('sketch.create', name='Path', plane='XY')
        for cmd, args in model['sketches'][0]['book']['ops']:
            add('sketch.' + cmd, **args)
        add('sketch.finish')
        add('solid.pattern.path', bodies=['Block'], path_sketch='Path', path=['l1'],
            count=4, spacing=5, orientation='identical', flip=False)
        for i, p in enumerate(profiles[1:]):
            op = p['base']
            assert op['key'] == 'pattern.path'
            assert op['args']['count'] == n and op['args']['flip'] is False
            src = op['derived']
            assert src['total'] == n - 1 and src['piece'] == i
            assert src['owner'] == (ids[1] if i else 0)
    else:
        assert n == 5
        add('solid.box', length=40, width=20, height=10, body_name='Block')
        for z in [8, 6, 4, 2]:
            add('solid.split_body', body='Block', plane=dict(origin=[0,0,z], normal=[0,0,1]),
                keep_name_at=[5,5,1])
        detail, = profiles[0]['details']
        for i, p in enumerate(profiles[1:], 1):
            op = p['base']
            assert op['key'] == 'split_result' and op['tool']['id'] == ids[0]
            args = op['args']
            assert args['source_step'] == detail['id'] and args['piece'] == i
            assert args['cuts'] == 4 and args['pitch'] == args['offset'] == 2

    tag = 'array' if array else 'planes'
    script = work / (tag + '.json')
    script.write_text(json.dumps(dict(commands=commands)), encoding='utf8')
    ref = solidcraft(work, script, tag + '-reference')
    assert len(ref) == n
    dest = work / tag
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(path), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    assert path.read_bytes() == contents
    paths = sorted(dest.glob('*.step'))
    assert len(paths) == n
    for i, part in enumerate(paths):
        body = cq.importers.importStep(str(part)).val()
        assert body.isValid() and len(body.Solids()) == 1
        box = body.BoundingBox()
        bounds = [box.xmin, box.ymin, box.zmin, box.xlen, box.ylen, box.zlen]
        target = [0, i*5, 0, 2, 2, 2] if array else [0, 0, i*2, 40, 20, 2]
        assert all(abs(a-b) < 1e-5 for a,b in zip(bounds, target)), bounds
        vol, = solidcraft(work, part, f'{tag}-{i}')
        assert abs(vol-ref[i]) < 1e-5 and abs(body.Volume()-vol) < 1e-5
    print(tag, ids, 'native vs STEP', ref, flush=True)


def verify_chain(package, folder, work):
    path = folder / 'Цепь.sldrcad'
    content = path.read_bytes()
    model = json.loads(content)
    ids = [p['model_id'] for p in model['profiles']]
    assert ids[0] == 1 and len(ids) == len(set(ids)) and min(ids[1:]) >= 3
    # Stable body identifiers and tree order are independent of native piece
    # order after a surviving fragment is re-numbered by the CAD kernel.
    order = [0] + [p['base']['args']['piece'] for p in model['profiles'][1:]]
    assert sorted(order) == list(range(len(ids)))
    detail, = model['profiles'][0]['details']
    args = detail['kind']['Model']['args']
    curves = args['curves']
    assert curves in (['l1'], ['l1', 'l2', 'l3'])
    assert len(ids) == args['cuts'] + 1
    for p in model['profiles'][1:]:
        assert p['base']['args']['source_step'] == detail['id']
        assert p['base']['tool']['id'] == ids[0]
    commands = [
        ('solid.box', dict(length=40, width=20, height=10, body_name='Block')),
        ('sketch.create', dict(plane='XY')),
        *[('sketch.' + cmd, params) for cmd, params in model['sketches'][0]['book']['ops']],
        ('sketch.finish', {}),
        ('solid.split_body', dict(body='Block', sketch=2, curves=curves,
                                  keep_name_at=args['keep_name_at'])),
    ]
    script = work / 'chain.json'
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v)
                                                 for k, v in commands])), encoding='utf8')
    solidcraft(work, script, 'chain-reference')
    bodies = json.loads((work/'chain-reference.json').read_text('utf-8-sig'))['bodies']
    dest = work / 'chain'
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(path), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    assert path.read_bytes() == content
    paths = sorted(dest.glob('*.step'))
    assert len(paths) == len(ids) == len(bodies)
    for i, part in enumerate(paths):
        ref = bodies[order[i]]
        shape = cq.importers.importStep(str(part)).val()
        assert shape.isValid() and len(shape.Solids()) == 1
        box = shape.BoundingBox()
        bounds = [box.xmin, box.ymin, box.zmin, box.xmax, box.ymax, box.zmax]
        target = ref['bbox']['min'] + ref['bbox']['max']
        assert all(abs(a-b) < 1e-5 for a,b in zip(bounds, target))
        vol, = solidcraft(work, part, f'chain-read-{i}')
        assert abs(vol-ref['volume_mm3']) < 1e-5 and abs(shape.Volume()-vol) < 1e-5
    print('chain', ids, curves, [bodies[k]['volume_mm3'] for k in order])


if __name__ == '__main__':
    package, folder = (Path(s).resolve(strict=True) for s in sys.argv[1:3])
    with tempfile.TemporaryDirectory() as work:
        for array, name in [(True, 'Массив'), (False, 'Сечения')]:
            verify(Path(work), package, folder/(name+'.sldrcad'), array)

        if (folder/'Цепь.sldrcad').is_file():
            verify_chain(package, folder, Path(work))
