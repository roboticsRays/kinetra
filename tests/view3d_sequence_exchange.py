"""Verify every assembly cursor of the interleaved two-component fixture."""
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def check_native_history():
    # The CLI validates these requests. Playback itself needs a running UI.
    commands = []
    replies = []
    for dock in ('bottom', 'left', 'under_browser', 'browser'):
        for collapsed in (False, True):
            params = dict(width=320, dock=dock, collapsed=collapsed)
            commands.append(dict(command='view.history_layout', params=params))
            replies.append(params)
    for action in (None, 'play', 'play', 'stop', 'stop', 'toggle'):
        commands.append(dict(command='timeline.play', params=dict(action=action) if action else {}))
        replies.append(dict(action=action or 'toggle'))
    run = subprocess.run(['solidcraft-cli', 'run', '-', '--results', '--quiet'],
                         input=json.dumps(dict(commands=commands)), encoding='utf8',
                         capture_output=True, check=True)
    assert json.loads(run.stdout) == replies
    print('Native history settings and playback', len(commands))


def verify(package, directory):
    check_native_history()
    doc = json.loads((package/'view3d-sequence.sldrcad').read_text(encoding="utf-8-sig"))
    assert doc['format'] == 'solidarcad.sketch/16'
    order = doc['views']['sequence']
    assert order == [[2, 1], [1, 1], [2, 2], [1, 2]]
    # A display section must never shorten the exported solids.
    doc['views']['cuts'] = {'Пластины 5': [2, 0.5, False]}
    source = directory/'pair.sldrcad'
    # Build exactly the same prefix natively, independent of Preview's STEP.
    steps = [dict(command='solid.box', params=dict(**p['base']['args'], body_name='B'+str(p['model_id'])))
             for p in doc['profiles']]
    for body, slot in order:
        args = doc['profiles'][body-1]['details'][slot-1]['kind']['Model']['args']
        steps.append(dict(command='solid.hole', params=args))
    for pos, factors in enumerate([(0, 0), (0, 90), (160, 90), (160, 250), (250, 250)]):
        script = directory / 'prefix.json'
        script.write_text(json.dumps(dict(commands=steps[:2+pos])), encoding='utf8')
        solidcraft(directory, script, 'native')
        bodies = json.loads((directory/'native.json').read_text('utf-8-sig'))['bodies']
        assert len(bodies) == 2
        bodies.sort(key=lambda b: b['bbox']['min'][0])
        for p in doc['profiles']:
            p['resume_at'] = next((k for body, k in order[pos:] if body == p['model_id']), None)
        source.write_text(json.dumps(doc), encoding='utf8')
        dest = directory/f'pair-{pos}'
        subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                       check=True, stdout=subprocess.DEVNULL)
        paths = sorted(dest.glob('*.step'))
        assert len(paths) == 2
        for n, (path, factor) in enumerate(zip(paths, factors)):
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            assert abs(shape.BoundingBox().xmin - (-45 + n*50)) < 1e-4
            assert abs(shape.BoundingBox().zlen - 10) < 1e-5
            for body, slot in order:
                if body != n+1:
                    continue
                hole = doc['profiles'][n]['details'][slot-1]['kind']['Model']['args']
                x, y, _ = hole['position']
                radius = hole['diameter']/2
                made = [body, slot] in order[:pos]
                solid = shape.Solids()[0]
                for z in [0.1, 5, 9.9]:
                    assert solid.isInside((x, y, z)) == (not made)
                    assert solid.isInside((x+radius-0.001, y, z)) == (not made)
                    assert solid.isInside((x+radius+0.001, y, z))
            expected = 8000 - factor*math.pi
            assert abs(shape.Volume() - expected) < 1e-4
            assert abs(bodies[n]['volume_mm3'] - shape.Volume()) < 1e-4
            ref = solidcraft(directory, path, f'part-{pos}-{n}')
            assert len(ref) == 1 and abs(ref[0] - expected) < 1e-4
            print(pos, n+1, shape.Volume())
    for name, bad in [('repeat', order + order[:1]), ('wrong', order[:2] + [[2, 9], [1, 2]]),
                      ('inverted', order[::-1]), ('truncated', order[:-1])]:
        doc['views']['sequence'] = bad
        source.write_text(json.dumps(doc), encoding='utf8')
        dest = directory/name
        res = subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                             capture_output=True)
        assert res.returncode and not list(dest.glob('*.step')), name
        print(name, 'rejected')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]).resolve(strict=True), Path(work))
