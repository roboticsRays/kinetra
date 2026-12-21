"""Cross-check timeline deletion on a two-sketch, two-split model."""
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
    for keys, expected in [([2], [2, 3]), ([4], [4, 5]), ([2, 4], [2, 3, 4, 5]), ([3], [3])]:
        name = ''.join(map(str, expected))
        request = {'features': keys} if len(keys) > 1 else {'feature': keys[0]}
        for pos in [0, 3, 5]:
            commands = script + [dict(command='timeline.rollback', params=dict(position=pos)),
                                 dict(command='timeline.delete', params=request)]
            source.write_text(json.dumps(dict(commands=commands)), encoding='utf8')
            subprocess.run(["solidcraft-cli", "run", str(source), "--quiet", "--results", "--json-out",
                            str(result)], check=True)
            data = json.loads(result.read_text('utf-8-sig'))[-1]
            assert data['deleted'] == expected and not data.get('failing'), (pos, data)
        volumes = solidcraft(directory, source, 'volumes')
        path = package / f'view3d-delete-{name}.sldrcad'
        saved = json.loads(path.read_bytes())
        assert len(saved['sketches']) == 2 - len(set(expected) & {2, 4})
        assert len(saved['profiles']) == len(volumes)
        assert [x['id'] for x in saved['profiles'][0].get('details', [])] == [
            1 + j for j, k in enumerate([3, 5]) if k not in expected]
        dest = directory / name
        subprocess.run([package / 'SolidarCAD.exe', '--export-components', path, dest], check=True)
        measured = []
        for f in dest.glob('*.step'):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            v = shape.Volume()
            back = solidcraft(directory, f, f'{name}-{f.stem}')
            assert len(back) == 1 and abs(back[0] - v) < 1e-4
            measured.append(v)
        assert len(measured) == len(volumes) and abs(sum(measured) - 8000) < 1e-4
        assert all(abs(a - b) < 1e-4 for a, b in zip(sorted(measured), volumes))
        print('Deletion', keys, expected, sorted(measured))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
