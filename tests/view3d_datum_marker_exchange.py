"""Exercise files with a stored sketch marker and suspended datum definitions."""
from pathlib import Path
import copy
import json
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    def export(doc, tag, error=None):
        source = directory / "input.sldrcad"
        source.write_text(json.dumps(doc), encoding="utf8")
        dest = directory / tag
        proc = subprocess.run([package / "SolidarCAD.exe", "--export-components", source, dest],
                              capture_output=True)
        paths = list(dest.glob("*.step"))
        if error is not None:
            assert proc.returncode != 0 and not paths, tag
            assert error in proc.stderr.decode("utf8"), (tag, proc.stderr)
            return
        proc.check_returncode()
        assert len(paths) == 1
        shape = cq.importers.importStep(str(paths[0])).val()
        assert shape.isValid() and len(shape.Solids()) == 1
        ref = solidcraft(directory, paths[0], tag)
        assert len(ref) == 1 and abs(ref[0] - shape.Volume()) < 1e-4
        print(tag, shape.Volume())
        return shape

    saved = json.loads((package / 'view3d-split-marker.sldrcad').read_bytes())
    assert saved['format'] == 'solidarcad.sketch/28'
    assert saved['views']['build']['at'] == 1
    assert abs(export(saved, 'saved-r35').Volume() - 8000) < 1e-4
    src = json.loads((package / 'view3d-support.sldrcad').read_bytes())
    for i in range(5):
        d = copy.deepcopy(src)
        d['format'] = 'solidarcad.sketch/29'
        v = d['views']
        v['build'] = dict(order=[dict(Datum=0), dict(Sketch=1), dict(Sketch=2), dict(Base=3)],
                          at=i if i < 4 else None)
        if i < 4:
            v['paused_order'] = [3]
        if i == 0:
            v['parked_nodes'] = v.pop('nodes')
            bad = copy.deepcopy(d)
            bad['views']['parked_nodes'][0]['key'] = 'file.open'
            export(bad, 'reject-command', 'Проверьте параметры')
            bad = copy.deepcopy(d)
            bad['views']['nodes'] = bad['views'].pop('parked_nodes')
            export(bad, 'reject-early-plane', 'Порядок построений')
        result = export(d, f'datum-{i}', 'Добавьте тело' if i < 4 else None)
        if result is not None:
            assert abs(result.Volume() - 25600) < 1e-4
            box = result.BoundingBox()
            assert abs(box.zmin - 8) < 1e-5 and abs(box.zmax - 16) < 1e-5

    # v28 did not include datum events. Its saved plane was always active.
    d['format'] = 'solidarcad.sketch/28'
    v['build']['order'].pop(0)
    assert abs(export(d, 'v28-upgrade').Volume() - 25600) < 1e-4
    v['build']['at'] = 1
    v['paused_order'] = [3]
    export(d, 'v28-after-sketch', 'Добавьте тело')


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
