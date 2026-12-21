"""Verify the plane, travel stops and moving rotation center from the exported solids."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "planar.sldrcad"
assert sample.name in (release / "Planar.cmd").read_text(encoding="utf-8")
assert sample.read_bytes() == (Path(__file__).resolve().parents[1] / "examples" / sample.name).read_bytes()
project = json.loads(sample.read_text(encoding="utf-8"))
assert project["format"] == "solidarcad.sketch/41"
mate, = project["profiles"][1]["component"]["mates"]
assert mate["kind"] == "Planar"
info = mate["info"]
plane = info["plane"]
assert info["mount"]["point"] == [0, 0, 30]
assert [mate["value"], plane["v"], plane["turn"]["angle"]] == [10, -8, 30]
assert [info["limits"], plane["v_limits"], plane["turn"]["limits"]] == [
    {"min": -30, "max": 28}, {"min": -20, "max": 18}, {"min": -75, "max": 70}
]


def export(source, dest):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, dest],
                   check=True, timeout=120)
    parts = [cq.importers.importStep(str(dest / f"part-{i:03}.step")).val() for i in [1, 2]]
    assert all(p.isValid() and len(p.Solids()) == 1 for p in parts)
    return parts


def circle_centers(shape, radius):
    return [edge.arcCenter().toTuple() for edge in shape.Edges()
            if edge.geomType() == "CIRCLE" and abs(edge.radius() - radius) < 1e-5]


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    initial_base, initial_table = export(sample, root / "initial")
    for i, (command, expected) in enumerate([
        ((0, 0, 0), (0, 0, 0)), ((19, 0, 0), (19, 0, 0)),
        ((0, -11, 0), (0, -11, 0)), ((0, 0, 61), (0, 0, 61)),
        ((9.5, -12, -43), (9.5, -12, -43)),
        ((31, 100, 89), (28, 18, 70)), ((-80, -24, -120), (-30, -20, -75)),
    ]):
        mate["value"], plane["v"], plane["turn"]["angle"] = command
        path = root / f"position-{i}.sldrcad"
        path.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
        base, table = export(path, root / f"export-{i}")
        assert math.dist(base.Center().toTuple(), initial_base.Center().toTuple()) < 1e-5
        assert math.isclose(table.Volume(), initial_table.Volume(), rel_tol=1e-7)
        assert abs(table.BoundingBox().zmin - base.BoundingBox().zmax) < 1e-5
        # The hub tracks both slides. The off-axis hole also tracks the angle.
        u, v, angle = expected
        a = math.radians(angle)
        for radius, x, y in [(13, u, v), (7, u + 26 * math.cos(a), v + 26 * math.sin(a))]:
            centers = circle_centers(table, radius)
            assert centers and all(math.dist(c[:2], (x, y)) < 1e-4 for c in centers), (i, centers)

    # Incline the plane around X. A V displacement must gain a Z component.
    mate["value"], plane["v"], plane["turn"]["angle"] = -8, 15, 0
    info["mount"]["normal"] = [0, -0.6, 0.8]
    plane["u"] = [1, 0, 0]
    path = root / "tilted.sldrcad"
    path.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
    _, table = export(path, root / "tilted")
    hub = max(circle_centers(table, 13), key=lambda p: p[2])
    assert math.dist(hub, (-8, 12, 39)) < 1e-4, hub
    print("Planar joint verified in STEP including U/V, rotation, six stops and inclined plane.")
