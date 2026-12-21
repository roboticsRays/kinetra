"""Check the XYZ rotations and stationary pivot by re-importing the exported solids."""
from pathlib import Path
import json
import math
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "spherical.sldrcad"
assert sample.name in (release / "Spherical.cmd").read_text(encoding="utf-8")
assert sample.read_bytes() == (Path(__file__).resolve().parents[1] / "examples" / sample.name).read_bytes()
project = json.loads(sample.read_text(encoding="utf-8"))
assert project["format"] == "solidarcad.sketch/40"
mate, = project["profiles"][1]["component"]["mates"]
assert mate["kind"] == "Spherical"
info = mate["info"]
ball = info["ball"]
assert [mate["value"], ball["y"]["angle"], ball["z"]["angle"]] == [15, -20, -30]
assert [info["limits"], ball["y"]["limits"], ball["z"]["limits"]] == [
    {"min": -30, "max": 25}, {"min": -20, "max": 30}, {"min": -90, "max": 70}
]
pivot = [0, 0, 36]
assert info["mount"]["point"] == pivot


def rotate(point, angles):
    v = [x - y for x, y in zip(point, pivot)]
    for axis, degrees in enumerate(angles):
        a = math.radians(degrees)
        u, w = (axis + 1) % 3, (axis + 2) % 3
        v[u], v[w] = (math.cos(a) * v[u] - math.sin(a) * v[w],
                      math.sin(a) * v[u] + math.cos(a) * v[w])
    return [x + y for x, y in zip(v, pivot)]


def export(source, dest):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, dest],
                   check=True, timeout=120)
    parts = [cq.importers.importStep(str(dest / f"part-{i:03}.step")).val() for i in [1, 2]]
    assert all(p.isValid() and len(p.Solids()) == 1 for p in parts)
    return parts


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    for n, (angles, expected) in enumerate([
        ((0, 0, 0), (0, 0, 0)), ((25, 0, 0), (25, 0, 0)),
        ((0, -20, 0), (0, -20, 0)), ((0, 0, 60), (0, 0, 60)),
        ((65, 50, 140), (25, 30, 70)), ((-50, -60, -120), (-30, -20, -90)),
        ((-25, 13, 30), (-25, 13, 30)), ((15, -20, -30), (15, -20, -30)),
    ]):
        mate["value"], ball["y"]["angle"], ball["z"]["angle"] = angles
        source = root / f"case-{n}.sldrcad"
        source.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
        base, lever = export(sample if n == 7 else source, root / f"export-{n}")
        if n == 0:
            fixed = base.Center().toTuple()
            initial = lever.Center().toTuple()
            volume = lever.Volume()
            assert math.hypot(*initial[:2]) > 1
        assert math.dist(base.Center().toTuple(), fixed) < 1e-5
        assert math.isclose(lever.Volume(), volume, rel_tol=1e-6)
        assert math.dist(rotate(initial, expected), lever.Center().toTuple()) < 1e-4, (angles, lever.Center())
        # Independently locate the ball center on the exported analytic surface.
        spheres = [f for f in lever.Faces() if f.geomType() == "SPHERE"]
        assert spheres
        for face in spheres:
            origin = face._geomAdaptor().Sphere().Location().Coord()
            assert math.dist(origin, pivot) < 1e-5
    print("Spherical joint verified in STEP including pivot, XYZ order and all six stops.")
