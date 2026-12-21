"""SolidCraft dependency checks beyond a rolled marker, and a real R36 save."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cascade_exchange import reference
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    model = json.loads((package / 'view3d-cascade-before.sldrcad').read_bytes())
    reference(directory, model, "native-result")
    script = json.loads((directory / 'native.json').read_bytes())['commands']
    source = directory / 'probe.json'
    result = directory / 'report.json'
    for pos in [5, 2, 0]:
        query = [dict(command='timeline.dependents', params={'feature': k}) for k in range(1, 6)]
        rollback = dict(command='timeline.rollback', params=dict(position=pos))
        source.write_text(json.dumps(dict(commands=script + [rollback] + query)), encoding='utf8')
        subprocess.run(["solidcraft-cli", "run", str(source), "--quiet", "--results", "--json-out",
                        str(result)], check=True)
        data = json.loads(result.read_text('utf-8-sig'))[-5:]
        assert [r['would_fail'] for r in data] == [['Split1', 'Split2'], [], [], [], []]
        assert [r['deleted_with_it'] for r in data] == [[], ['Split1'], [], ['Split2'], []]
        print('SolidCraft dependency groups', pos, data)

    saved = package / 'view3d-datum-marker.sldrcad'
    model = json.loads(saved.read_bytes())
    marker = model['views']['build']
    assert marker['at'] == 2 and marker['order'][0] == dict(Datum=0)
    dest = directory / 'held'
    proc = subprocess.run([package / 'SolidarCAD.exe', '--export-components', saved, dest],
                          capture_output=True)
    assert proc.returncode != 0 and not list(dest.glob('*.step'))
    assert 'Добавьте тело' in proc.stderr.decode('utf8')
    marker['at'] = None
    model['views']['paused_order'] = []
    end = directory / 'end.sldrcad'
    end.write_text(json.dumps(model), encoding='utf8')
    dest = directory / 'active'
    subprocess.run([package / 'SolidarCAD.exe', '--export-components', end, dest], check=True)
    path, = list(dest.glob('*.step'))
    shape = cq.importers.importStep(str(path)).val()
    assert shape.isValid() and len(shape.Solids()) == 1
    assert abs(shape.Volume() - 25600) < 1e-4
    volumes = solidcraft(directory, path, 'restored')
    assert len(volumes) == 1 and abs(volumes[0] - 25600) < 1e-4
    print('Restored datum marker', volumes)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
