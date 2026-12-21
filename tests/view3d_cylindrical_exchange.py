"""Verify travel and rotation independently using exported shaft geometry."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "cylindrical.sldrcad"
assert sample.name in (release / "Cylinder.cmd").read_text(encoding="utf-8")
assert sample.read_bytes() == (Path(__file__).resolve().parents[1] / "examples" / sample.name).read_bytes()
project = json.loads(sample.read_text(encoding="utf-8"))
assert project["format"] == "solidarcad.sketch/38"
mate, = project["profiles"][1]["component"]["mates"]
assert mate["kind"] == "Cylindrical"
assert mate["info"]["limits"] == {"min": -24, "max": 12}
rotation = mate["info"]["rotation"]
assert rotation["limits"] == {"min": -45, "max": 45}
assert (mate["value"], rotation["angle"]) == (3.5, 24)


def export(source, dest):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, dest],
                   check=True, timeout=120)
    parts = [cq.importers.importStep(str(dest / f"part-{i:03}.step")).val() for i in [1, 2]]
    assert all(p.isValid() and len(p.Solids()) == 1 for p in parts)
    return parts


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    original = export(sample, root / "initial")
    # The offset lever makes the centroid sensitive to rotation about X.
    x0, y0, z0 = original[1].Center().toTuple()
    assert math.hypot(y0, z0) > 1
    for n, (travel, angle, actual_mm, actual_degrees) in enumerate([
        (0, 0, 0, 0), (10, 24, 10, 24), (3.5, -12, 3.5, -12),
        # R62 drive example from (3.5 mm, 24°): one axis at a time,
        # halfway through the synchronous move and at the final position.
        (-7, 24, -7, 24), (3.5, -36, 3.5, -36),
        (-1.75, -6, -1.75, -6), (-7, -36, -7, -36),
        (80, -110, 12, -45), (-80, 110, -24, 45),
    ]):
        mate["value"] = travel
        rotation["angle"] = angle
        source = root / f"test-{n}.sldrcad"
        source.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
        support, shaft = export(source, root / f"export-{n}")
        assert math.dist(support.Center().toTuple(), original[0].Center().toTuple()) < 1e-5
        assert math.isclose(shaft.Volume(), original[1].Volume(), rel_tol=1e-7)
        theta = math.radians(actual_degrees - 24)
        cos, sin = math.cos(theta), math.sin(theta)
        expected = (x0 + actual_mm - 3.5, cos * y0 - sin * z0, sin * y0 + cos * z0)
        assert math.dist(expected, shaft.Center().toTuple()) < 1e-4, (expected, shaft.Center())
        assert support.intersect(shaft).Volume() < 1e-6
    print("Cylindrical joint verified in STEP including independent travel and angle stops.")
