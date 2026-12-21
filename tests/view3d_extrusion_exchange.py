"""Check the packaged plate and a single-arrow edit against independently read STEP solids."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps

root = Path(__file__).resolve().parents[1]
release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "plate-pull.sldrcad"
assert sample.read_bytes() == (root / "examples" / sample.name).read_bytes()
assert (release / "AutoExtrude.cmd").read_bytes() == (root / "packaging" / "AutoExtrude.cmd").read_bytes()
assert (release / "extrude-3d.md").read_bytes() == (root / "docs" / "extrude-3d.md").read_bytes()


def export(source, output):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, output],
                   check=True, timeout=120)
    step, = output.glob("part-*.step")
    shape = cq.importers.importStep(str(step)).val()
    assert shape.isValid() and len(shape.Solids()) == 1
    return shape


def verify(shape, height):
    # The sketch is a Ø10 circle centred on a 40 x 40 x 10 plate.
    volume = 16000 + 25 * math.pi * max(-10, height)
    # Imported intersections can be rational splines. Use adaptive integration
    # and check each rim geometrically, independent of its STEP curve type.
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape.wrapped, props, 1e-10, True, False)
    assert math.isclose(props.Mass(), volume, abs_tol=1e-6)
    assert math.isclose(shape.BoundingBox().zmax, 10 + max(0, height), abs_tol=1e-5)
    rims = {}
    for edge in shape.Edges():
        points = [edge.positionAt(t / 8).toTuple() for t in range(9)]
        z = points[0][2]
        if all(abs(w - z) < 1e-6 and abs(math.hypot(x, y) - 5) < 1e-6 for x, y, w in points):
            z = round(z, 6)
            rims[z] = rims.get(z, 0) + edge.Length()
    expected = {10, round(max(0, 10 + height), 6)} if height else set()
    assert set(rims) == expected, (height, rims)
    assert all(abs(length - 10 * math.pi) < 1e-6 for length in rims.values())


with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    verify(export(sample, work / "plate"), 0)
    if len(sys.argv) > 2:
        captures = Path(sys.argv[2])
        assert json.loads((captures / "pull-start.sldrcad").read_bytes()) == json.loads(sample.read_bytes())
        edited = captures / "pull-cut.sldrcad"
        project = json.loads(edited.read_bytes())
        plate, = project["profiles"]
        feature, = plate["features"]
        pull = feature["pull"]
        assert pull["direction"] == "One" and pull["reverse"] and feature["cut"]
        assert 0 < pull["distance"][0] < 10
        verify(export(edited, work / "dragged"), -pull["distance"][0])
        for number, h in enumerate([4.5, -12, -0.5]):
            feature["cut"] = pull["reverse"] = h < 0
            feature["depth"] = pull["distance"][0] = abs(h)
            p = work / f"case-{number}.sldrcad"
            p.write_text(json.dumps(project), encoding="utf-8")
            verify(export(p, work / str(number)), h)
        print("Verified single-arrow edit, boss, blind pocket and through cut in STEP.")
    else:
        print("Verified the extrusion sample in STEP.")
