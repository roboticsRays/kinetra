"""Two coplanar patches on a remote cutting tool, native split and STEP round trip."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, directory, source, dx=0):
    original = json.loads((package / 'view3d-patches.sldrcad').read_text('utf8'))
    blank, cutter = original['profiles']
    wall = dict(cutter['base']['args'], body_name='Tool')
    wall['corner'][0] += dx
    division = cutter['details'][0]['kind']['Model']['args']
    division['faces'][0][0] += dx
    commands = [
        ('solid.box', dict(blank['base']['args'], body_name='Block')),
        ('solid.box', wall),
        ('solid.split_face', dict(division, body='Tool')),
        ('solid.split_body', dict(body='Block', tool=dict(body='Tool', point=[10+dx, 2, 23]))),
    ]
    script = directory / 'coplanar.json'
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k,v in commands])), 'utf8')
    ref = solidcraft(directory, script, 'reference')
    expected = sorted([2000+200*dx, 6000-200*dx, 6000])
    assert len(ref)==3 and all(abs(x-y)<1e-5 for x,y in zip(ref, expected)), ref
    print('Coplanar split in SolidCraft', ref)
    if source is None:
        source = package / 'view3d-patches.sldrcad'
        expected = [6000, 8000]
    else:
        edited = json.loads(source.read_text('utf-8-sig'))
        assert len(edited['profiles']) == 3
        tool = next(p for p in edited['profiles'] if p['model_id']==2)
        tool['component'].setdefault('pose', {'r': [[1,0,0],[0,1,0],[0,0,1]]})['t'] = [dx, 0, 0]
        source = directory / 'moved.sldrcad'
        source.write_text(json.dumps(edited), 'utf8')
    dest = directory / f'parts-{dx}'
    subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                   check=True, stdout=subprocess.DEVNULL)
    got = []
    for path in sorted(dest.glob('*.step')):
        part = cq.importers.importStep(str(path)).val()
        assert part.isValid() and len(part.Solids())==1
        check = solidcraft(directory, path, path.stem)
        assert len(check)==1 and abs(check[0]-part.Volume())<1e-4
        got.append(part.Volume())
    assert len(got)==len(expected) and all(abs(x-y)<1e-4 for x,y in zip(sorted(got), expected)), got
    print('Coplanar Preview 5 STEP via SolidCraft and CadQuery', sorted(got))


if __name__ == '__main__':
    package = Path(sys.argv[1]).resolve()
    saved = Path(sys.argv[2]).resolve(strict=True) if len(sys.argv)>2 else None
    with tempfile.TemporaryDirectory() as work:
        verify(package, Path(work), saved)
        if saved:
            verify(package, Path(work), saved, 1)

