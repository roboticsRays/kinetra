"""Independently verify the UI-built flanged bushing through STEP."""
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
sample = release / "turn.sldrcad"
assert sample.read_bytes() == (root / "examples" / sample.name).read_bytes()
assert (release / "Revolve.cmd").read_bytes() == (root / "packaging" / "Revolve.cmd").read_bytes()


def frustum(h, r, s):
    return h * (r*r + r*s + s*s) / 3


# Sum axial sections independently of the sketch solver and subtract the stepped bore.
outer = 2 * frustum(1, 24, 25) + 5*25**2 + frustum(3, 15, 12) + 15*12**2 + frustum(2, 12, 10)
full = math.pi * (outer - 19*5**2 - 8*7**2)


def export(source, folder):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, folder],
                   check=True, timeout=120)
    step, = folder.glob("part-*.step")
    shape = cq.importers.importStep(str(step)).val()
    assert shape.isValid() and len(shape.Solids()) == 1
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape.wrapped, props, 1e-10, True, False)
    return shape, props


def verify(source, folder, degrees):
    shape, props = export(source, folder)
    assert math.isclose(props.Mass(), full * abs(degrees) / 360, rel_tol=1e-7), (degrees, props.Mass(), full)
    assert math.isclose(shape.BoundingBox().zlen, 27, abs_tol=1e-5)
    center = props.CentreOfMass()
    if degrees == 360:
        assert math.hypot(center.X(), center.Y()) < 1e-5
    elif degrees == 270:
        assert center.X() < 0 and center.Y() > 0
    else:
        assert center.X() > 0 and center.Y() < 0


if len(sys.argv) > 2:
    source = Path(sys.argv[2]) / "revolution.sldrcad"
    project = json.loads(source.read_bytes())
    profile, = project["profiles"]
    turn = profile["pull"]["revolution"]
    assert project["format"] == "solidarcad.sketch/44"
    assert turn["angle"] == 270 and turn["axis"]["line"] == "l1"
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        verify(source, work / "sector", 270)
        for degrees in (360, -90):
            turn["angle"] = degrees
            changed = work / f"{degrees}.sldrcad"
            changed.write_text(json.dumps(project), encoding="utf-8")
            verify(changed, work / str(degrees), degrees)
        # A circular section revolved about an oblique construction line.
        # Major radius 12, section radius 3, axis at 45° to the sketch vertical.
        axis = [[10, -10], [-10, 10]]
        turn["axis"]["ends"] = axis
        turn["angle"] = -75
        for item in (profile, project["sketches"][0]):
            item["book"] = {"ops": [
                ["line", {"construction": True, "points": axis, "connect": False}],
                ["circle.center", {"center": [6 * math.sqrt(2)] * 2, "radius": 3}],
            ], "region": 0}
        changed = work / "oblique.sldrcad"
        changed.write_text(json.dumps(project), encoding="utf-8")
        _, props = export(changed, work / "oblique")
        assert math.isclose(props.Mass(), 2 * math.pi**2 * 12 * 9 * 75 / 360, rel_tol=1e-7)
    print("Revolution STEP verified at 270°, 360° and −90° and a −75° torus sector on an oblique axis.")
