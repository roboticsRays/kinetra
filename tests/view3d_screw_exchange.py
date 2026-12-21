"""Check the screw law against the centroid of a lever in independently reimported STEP."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "screw.sldrcad"
assert sample.name in (release / "Screw.cmd").read_text(encoding="utf-8")
assert sample.read_bytes() == (Path(__file__).resolve().parents[1] / "examples" / sample.name).read_bytes()
project = json.loads(sample.read_text(encoding="utf-8"))
assert project["format"] == "solidarcad.sketch/39"
mate, = project["profiles"][1]["component"]["mates"]
assert mate["kind"] == "Screw"
assert mate["info"]["limits"] == {"min": -12, "max": 18}
assert mate["info"]["screw"] == {"pitch": 8, "left": False}
rotation = mate["info"]["rotation"]
assert rotation["limits"] == {"min": -720, "max": 720}
assert (mate["value"], rotation["angle"]) == (1, 45)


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
    for n, (pitch, left, travel, actual_mm, actual_degrees) in enumerate([
        (8, False, 0, 0, 0), (8, False, 8, 8, 360), (8, False, 10, 10, 450),
        (8, False, -2, -2, -90), (8, False, 40, 16, 720), (8, False, -40, -12, -540),
        (2.5, True, 0.625, 0.625, -90), (2.5, True, -3.75, -3.75, 540),
        (2.5, True, 8, 5, -720),
    ]):
        mate["info"]["screw"] = {"pitch": pitch, "left": left}
        mate["value"] = travel
        # The solver must recover the angle from the drive, even with a stale cached angle.
        source = root / f"test-{n}.sldrcad"
        source.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
        support, shaft = export(source, root / f"export-{n}")
        assert math.dist(support.Center().toTuple(), original[0].Center().toTuple()) < 1e-5
        assert math.isclose(shaft.Volume(), original[1].Volume(), rel_tol=1e-7)
        theta = math.radians(actual_degrees - 45)
        cos, sin = math.cos(theta), math.sin(theta)
        expected = (x0 + actual_mm - 1, cos * y0 - sin * z0, sin * y0 + cos * z0)
        assert math.dist(expected, shaft.Center().toTuple()) < 1e-4, (expected, shaft.Center())
        assert support.intersect(shaft).Volume() < 1e-6
    print("Screw joint verified in STEP for both hands, whole and fractional turns and linked stops.")
