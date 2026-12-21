"""Exercise sketch sections, native regeneration, and two independent STEP readers."""
import json
from math import pi
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(work, package, mode, height):
    commands = []
    design = json.loads((package/'view3d-sections.sldrcad').read_text(encoding="utf-8-sig"))
    design['sketches'][1]['mount'][3][2] = height
    design['sketches'][2]['book']['ops'][0][1]['points'][1][1] = height
    path = dict(path_sketch='S3', path=['l1'])
    features = {
        'pipe': ([3], dict(path, diameter=6), 9),
        'hollow': ([3], dict(path, diameter=6, wall=1), 5),
        'sweep': ([1, 3], dict(path, sketch='S1'), 16),
        'loft': ([1, 2], dict(sections=[dict(sketch='S1'), dict(sketch='S2')]), 28/3),
    }
    ids, args, area = features[mode]
    key = 'pipe' if mode == 'hollow' else mode
    for i in ids:
        s = design['sketches'][i-1]
        a, b, c, origin = s.get('mount', [[1,0,0],[0,1,0],[0,0,1],[0,0,0]])
        if s['plane'] == 1:
            b, c = [0,0,1], [0,-1,0]
        plane = dict(x_dir=a, y_dir=b, origin=origin)
        commands.append(('sketch.create', dict(name=f'S{i}', plane=plane)))
        commands.extend(('sketch.'+k, v) for k,v in s['book']['ops'])
        commands.append(('sketch.finish', {}))
    commands.append(('solid.'+key, args))
    path = work / 'ref.json'
    path.write_text(json.dumps(dict(commands=[dict(command=k,params=v) for k,v in commands])), encoding='utf8')
    ref, = solidcraft(work, path, 'ref-out')
    expected = pi * area * height
    assert abs(ref-expected) < 1e-4, (mode, height, ref, expected)
    print('SolidCraft', mode, height, ref, flush=True)
    params = {k:v for k,v in args.items() if k not in ('path','sketch','sections','path_sketch')}
    if 'path' in args:
        params['curves'] = args['path']
    # Start with the actual GUI save, including its original cached 20 mm sketches.
    # For 35 mm, change only the source sketches. The document must refresh the cache.
    saved = Path(__file__).resolve().parents[1]/'examples'/f'view3d-{key}-result.sldrcad'
    saved_design = json.loads(saved.read_text(encoding="utf-8-sig"))
    assert saved_design['format']=='solidarcad.sketch/23'
    profile, = saved_design['profiles']
    op = profile['base']
    assert op['key']==key and [s['id'] for s in op['sections']]==ids
    if mode=='pipe':
        del op['args']['wall']
    assert all(op['args'][k]==v for k,v in params.items())
    if height!=20:
        saved_design['sketches'][1]['mount'][3][2] = height
        saved_design['sketches'][2]['book']['ops'][0][1]['points'][1][1] = height
    source = work / 'trial.sldrcad'
    source.write_text(json.dumps(saved_design), encoding='utf8')
    dest = work / f'{mode}-{height}'
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    step, = dest.glob('*.step')
    shape = cq.importers.importStep(str(step)).val()
    assert shape.isValid() and len(shape.Solids())==1
    assert abs(shape.BoundingBox().zlen-height) < 1e-4
    got, = solidcraft(work, step, 'step-out')
    # Adaptive integration is needed for rational spline sections. Check convergence.
    volume = shape.Volume(tol=1e-10)
    assert abs(volume-shape.Volume(tol=1e-8)) < 1e-4
    assert abs(got-ref)<1e-4 and abs(volume-ref)<1e-4, (got, volume, ref)
    print('STEP', got, volume, 'default integration', shape.Volume(), flush=True)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        for mode in ('pipe','hollow','sweep','loft'):
            for height in (20, 35):
                verify(Path(work), Path(sys.argv[1]).resolve(strict=True), mode, height)
