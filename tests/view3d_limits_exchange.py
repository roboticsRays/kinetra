"""Verify the two joint stops using geometry exported by the packaged application."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
examples = Path(__file__).resolve().parents[1] / "examples"


def check_pair(root, filename, launcher, lower, upper):
    sample = release / filename
    assert sample.read_bytes() == (examples / filename).read_bytes()
    assert filename in (release / launcher).read_text(encoding="utf-8")
    project = json.loads(sample.read_text(encoding="utf-8"))
    assert project["format"] == "solidarcad.sketch/37"
    mate = project["profiles"][1]["component"]["mates"][0]
    assert mate["info"]["limits"] == {"min": lower, "max": upper}
    assert mate["value"] == upper
    original = None
    for n, (command, expected) in enumerate([(upper, upper), (-500, lower), (500, upper), (12.5, 12.5)]):
        source = sample
        if n:
            mate["value"] = command
            source = root / filename
            source.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
        dest = root / f"{sample.stem}-{n}"
        subprocess.run([release / "SolidarCAD.exe", "--export-components", source, dest],
                       check=True, timeout=120)
        parts = [cq.importers.importStep(str(dest / f"part-{i:03}.step")).val() for i in (1, 2)]
        assert all(p.isValid() and len(p.Solids()) == 1 for p in parts)
        fixed, moving = parts
        if original is None:
            original = parts
        assert math.dist(fixed.Center().toTuple(), original[0].Center().toTuple()) < 1e-5
        assert abs(original[1].Volume() - moving.Volume()) < 1e-5
        assert fixed.intersect(moving).Volume() < 1e-6
        if mate["kind"] == "Prismatic":
            box = moving.BoundingBox()
            assert abs(box.xmin - (-56 + expected)) < 1e-4
            assert abs(box.xmax - (10 + expected)) < 1e-4
        else:
            assert mate["kind"] == "Revolute"
            edge = max(moving.Edges(), key=lambda e: e.Length())
            vector = edge.endPoint() - edge.startPoint()
            # The long edge is parallel to X at zero. Its STEP orientation is arbitrary.
            angle = math.degrees(math.atan2(vector.y, vector.x))
            assert abs(math.remainder(angle - expected, 180)) < 1e-4, (angle, expected)


with tempfile.TemporaryDirectory() as temp:
    check_pair(Path(temp), "limited-guide.sldrcad", "LimitedSlide.cmd", -25.5, 35)
    check_pair(Path(temp), "limited-ring.sldrcad", "LimitedRotation.cmd", -30, 45)
    print("Verified both joint limits and intermediate positions in STEP.")
