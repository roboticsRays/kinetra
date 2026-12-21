"""Exercise the standard Preview 5 exporter on a rolled /13 document."""
from pathlib import Path
import json
import math
import subprocess
import sys
import tempfile

import cadquery as cq


def check(path, expected, height):
    shape = cq.importers.importStep(str(path)).val()
    assert shape.isValid() and len(shape.Solids()) == 1
    assert abs(shape.Volume() - expected) < 1e-4
    assert abs(shape.BoundingBox().zlen - height) < 1e-4
    report = path.with_suffix('.json')
    subprocess.run(['solidcraft-cli', 'run', '--in', str(path), '--validation', 'each_feature',
                    '--quiet', '--json-out', str(report)], check=True)
    bodies = json.loads(report.read_text(encoding='utf-8-sig'))['bodies']
    assert len(bodies) == 1 and abs(bodies[0]['volume_mm3'] - expected) < 1.e-4
    print(path.parent.name, 'valid in both readers', shape.Volume(), 'mm^3')


package = Path(sys.argv[1]).resolve(strict=True)
doc = json.loads((package/'view3d.sldrcad').read_text(encoding='utf-8-sig'))
doc['format'] = 'solidarcad.sketch/13'
doc['views']['cuts'] = {'middle': [0, 0.5, True]}
doc['views']['nodes'] = [{'key': 'construct.plane.offset', 'name': 'Shelf',
                          'args': {'base': 'XY', 'offset': 35}}]
part = doc['profiles'][0]
for step in part['details'][:2]:
    step['kind']['Model']['anchor'] = dict(predecessor=None if step['id'] == 1 else 1,
                                             normal=[0, 0, 1], level=12, outer=True)
with tempfile.TemporaryDirectory() as work:
    source = Path(work)/'history.sldrcad'
    for name, cursor, z, volume, height in [
        ('foundation', 1, 12, 48000, 12),
        ('drilled', 3, 12, 48000 - 600*math.pi, 12),
        ('resized', 3, 19, 76000 - 950*math.pi, 19),
        ('finished', None, 12, 48000 + 1164*math.pi, 28),
    ]:
        part['base']['args']['height'] = z
        part['resume_at'] = cursor
        source.write_text(json.dumps(doc), encoding='utf8')
        dest = Path(work)/name
        subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                       check=True, stdout=subprocess.DEVNULL)
        check(dest/'part-001.step', volume, height)

    if '--split' in sys.argv:
        # Keep the negative-side component of a cut through the centre of
        # the plate. The other component may have been detached and removed.
        sample = json.loads(json.dumps(doc))
        sample['format'] = 'solidarcad.sketch/14'
        item = sample['profiles'][0]
        params = dict(plane='custom', normal=[1, 0, 1], offset=6 / math.sqrt(2))
        item['details'] = [dict(id=1, after=0, kind={'Model': dict(key='split_body', args=params)})]
        source.write_text(json.dumps(sample), encoding='utf8')
        dest = Path(work)/'oblique'
        subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                       check=True, stdout=subprocess.DEVNULL)
        check(dest/'part-001.step', 24000, 12)
        for name, change in [('no-normal', dict(normal=[0, 0, 0])),
                             ('fractional', dict(cuts=2.2, pitch=1)),
                             ('zero-step', dict(cuts=2, pitch=0)),
                             ('too-many', dict(cuts=100, pitch=1))]:
            bad = json.loads(json.dumps(sample))
            bad['profiles'][0]['details'][0]['kind']['Model']['args'].update(change)
            source.write_text(json.dumps(bad), encoding='utf8')
            dest = Path(work)/name
            run = subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                                 capture_output=True)
            assert run.returncode != 0 and not list(dest.glob('*.step')), name
            print(name, 'rejected before export')

    # Broken references and ambiguous positions must fail before any file is published.
    for name in ['missing-step', 'lost-plane', 'invalid-cut', 'lost-predecessor',
                 'long-name', 'degenerate-axis', 'split-misses-body']:
        trial = json.loads(json.dumps(doc))
        spec = trial['profiles'][0]
        if name == 'missing-step':
            spec['resume_at'] = 9999
        if name == 'lost-plane':
            spec['base']['args']['length'] = 5
        if name == 'invalid-cut':
            trial['views']['cuts']['middle'][0] = 3
        if name == 'lost-predecessor':
            spec['details'][1]['kind']['Model']['anchor']['predecessor'] = 4
        if name == 'long-name':
            spec['stage_labels'] = {'1': ['a'*81, '']}
        if name == 'degenerate-axis':
            trial['views']['nodes'] = [dict(key='construct.axis.two_points', name='Degenerate',
                                             args={'a': {'point': [0,0,0]}, 'b': {'point': [0,0,0]}})]
        if name == 'split-misses-body':
            spec['details'] = [dict(id=1, after=0, kind={'Model': {
                'key': 'split_body', 'args': {'plane': 'XY', 'offset': 200}}})]
        source.write_text(json.dumps(trial), encoding='utf8')
        dest = Path(work)/name
        run = subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                             capture_output=True)
        assert run.returncode != 0 and not list(dest.glob('*.step')), name
        print(name, 'rejected before export')
