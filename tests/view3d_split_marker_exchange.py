"""Compare a free sketch and a two-output split before and after each marker."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft
from view3d_multi_exchange import reference


def verify(package, directory):
    model = json.loads((package / 'view3d-multi-result.sldrcad').read_bytes())
    profile, left, right = model['profiles']
    assert [profile['model_id'], left['model_id'], right['model_id']] == [1, 3, 4]
    assert model['sketches'][0]['model_id'] == 2
    step, = profile['details']
    assert step['id'] == 1
    reference(directory, 17, step['kind']['Model']['args']['keep_name_at'])
    script = json.loads((directory / 'native.json').read_bytes())
    source = directory / 'stage.sldrcad'
    order = [dict(Base=1), dict(Sketch=2), dict(Base=3), dict(Base=4), dict(Operation=[1, 1])]
    model['format'] = 'solidarcad.sketch/28'
    for pos, index in enumerate([0, 1, 2, None]):
        ref = directory / 'reference-stage.json'
        rollback = dict(command='timeline.rollback', params=dict(position=pos))
        ref.write_text(json.dumps(dict(commands=script['commands'] + [rollback])), encoding='utf8')
        expected = solidcraft(directory, ref, f'native-{pos}')
        assert len(expected) == [0, 1, 1, 3][pos], expected
        profile['resume_at'] = 1 if pos < 3 else None
        model['views']['build'] = dict(order=order, at=index)
        model['views']['paused_order'] = [1, 3, 4] if pos < 3 else []
        source.write_text(json.dumps(model), encoding='utf8')
        dest = directory / f'parts-{pos}'
        proc = subprocess.run([str(package / 'SolidarCAD.exe'), '--export-components',
                               str(source), str(dest)], capture_output=True)
        paths = sorted(dest.glob('*.step'))
        assert len(paths) == len(expected), (paths, proc.stderr)
        if pos == 0:
            assert proc.returncode != 0 and 'Добавьте тело' in proc.stderr.decode('utf8')
        else:
            proc.check_returncode()
        volumes = []
        for path in paths:
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            volumes.append(shape.Volume())
            back = solidcraft(directory, path, f'back-{pos}-{path.stem}')
            assert len(back) == 1 and abs(back[0] - shape.Volume()) < 1e-4
        assert all(abs(a - b) < 1e-4 for a, b in zip(sorted(volumes), expected))
        print('Split marker', pos, 'SolidCraft / Preview STEP', expected, sorted(volumes))

    # Missing event for a sketch must not be interpreted as a v27 file.
    model['views']['build']['order'].pop(1)
    source.write_text(json.dumps(model), encoding='utf8')
    dest = directory / 'invalid'
    proc = subprocess.run([str(package / 'SolidarCAD.exe'), '--export-components',
                           str(source), str(dest)], capture_output=True)
    assert proc.returncode != 0 and not list(dest.glob('*.step'))
    assert 'Этапы сборки' in proc.stderr.decode('utf8'), proc.stderr


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
