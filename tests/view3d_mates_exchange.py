"""Check saved UI centre mates with changed source geometry and stale face IDs.

Usage: python tests/view3d_mates_exchange.py PACKAGE ASSEMBLY
The input is a two-box assembly with the two upper faces mated by centre.
Only temporary copies are modified.
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, source, directory):
    doc = json.loads(source.read_text(encoding="utf-8-sig"))
    assert doc["format"] == "solidarcad.sketch/26"
    left, right = doc["profiles"]
    mate, = right["component"]["mates"]
    assert mate["kind"] == "Center" and mate["target"] == 0
    assert len(mate["supports"]) == 2
    assert all("Plane" in s for s in mate["supports"])
    trial = directory / "fixture.sldrcad"

    def export(name):
        trial.write_text(json.dumps(doc), encoding="utf8")
        dest = directory / name
        process = subprocess.run([str(package / "SolidarCAD.exe"), "--export-components",
                                  str(trial), str(dest)], capture_output=True)
        return process, sorted(dest.glob("*.step"))

    for height in (10, 17, 4):
        if height != 10:
            left["base"]["args"]["height"] = height
            mate["a"], mate["b"] = 2345, 6543
            # A stale saved pose must not conceal a failed recomputation.
            right["component"]["pose"]["t"] = [12, 4, -50]
        process, paths = export(f"height-{height}")
        process.check_returncode()
        assert len(paths) == 2
        for index, path in enumerate(paths):
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            box = shape.BoundingBox()
            expected = (0, height) if index == 0 else (height, height + 10)
            measured = (box.xmin, box.xmax, box.ymin, box.ymax, box.zmin, box.zmax)
            assert all(abs(a - b) < 1e-5 for a, b in
                       zip(measured, (-45, -5, -10, 10, *expected))), measured
            volume = 800 * (expected[1] - expected[0])
            assert abs(shape.Volume() - volume) < 1e-5
            values = solidcraft(directory, path, f"solid-{height}-{index}")
            assert len(values) == 1 and abs(values[0] - volume) < 1e-5
        print("Rebuilt both plane supports at", height, "mm")
    left["base"]["args"]["corner"][0] += 100
    process, paths = export("lost-patch")
    assert process.returncode != 0 and not paths, (process.returncode, paths)
    print("Lost support rejected without partial STEP output")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]), Path(work))
