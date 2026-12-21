"""Exercise newly picked planar limits with stale face indices and changed heights.

Set STOP_EXAMPLE to an existing directory and run the anchored_stop Rust tests.
Use tests/run_view3d.py PACKAGE --stops DIRECTORY with those files.
"""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def reference(directory, name, height, offset):
    script = directory / "stop.json"
    commands = [
        ("solid.box", dict(corner=[0, 0, 0], length=10, width=10, height=height, body_name="Stock")),
        ("sketch.create", dict(plane="XY")),
        ("sketch.rectangle.two_point", dict(p0=[2, 2], p1=[6, 6], connect=False)),
        ("sketch.finish", {}),
        ("solid.extrude", dict(sketch=2, to=[4, 4, height], to_offset=offset,
                               operation="cut" if name == "cut" else "new_body")),
    ]
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])),
                      encoding="utf8")
    return solidcraft(directory, script, "result")


def verify(package, directory, source):
    for name in ("body", "cut"):
        for height, offset in ((10, 0), (18, -2), (6, -1)):
            path = source / f"stop-{name}-renumbered.sldrcad"
            doc = json.loads(path.read_bytes())
            assert doc["format"] == "solidarcad.sketch/32"
            stock = doc["profiles"][0]
            stock["pull"]["distance"][0] = height
            feature = stock["features"][0] if name == "cut" else doc["profiles"][1]
            link = feature["pull"]["limits"][0]
            assert link["face"] == 2**32-1 and link["anchor"]["outer"]
            feature["pull"]["beyond"][0] = offset
            expected = reference(directory, name, height, offset)
            trial = directory / "edited.sldrcad"
            trial.write_text(json.dumps(doc), encoding="utf8")
            dest = directory / f"{name}-{height}"
            subprocess.run([package / "SolidarCAD.exe", "--export-components", trial, dest], check=True)
            measured = []
            for f in dest.glob("*.step"):
                shape = cq.importers.importStep(str(f)).val()
                assert shape.isValid() and len(shape.Solids()) == 1
                measured.append(shape.Volume())
                values = solidcraft(directory, f, "reopen")
                assert len(values) == 1 and abs(values[0] - shape.Volume()) < 1e-5
            assert len(measured) == len(expected) and measured
            assert all(abs(a - b) < 1e-5 for a, b in zip(sorted(measured), expected))
            print("Stop", name, height, offset, sorted(measured))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work), Path(sys.argv[2]))
