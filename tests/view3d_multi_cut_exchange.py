"""Independently verify the result saved by the native checkbox interaction."""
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
sample = release / "stack-pull.sldrcad"
assert sample.read_bytes() == (root / "examples" / sample.name).read_bytes()
assert (release / "MultiCut.cmd").read_bytes() == (root / "packaging" / "MultiCut.cmd").read_bytes()


def verify(source, folder, openings):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, folder],
                   check=True, timeout=120)
    steps = list(folder.glob("part-*.step"))
    assert len(steps) == 3, steps
    levels = set()
    for path in steps:
        plate = cq.importers.importStep(str(path)).val()
        assert plate.isValid() and len(plate.Solids()) == 1
        z = round(plate.BoundingBox().zmin)
        levels.add(z)
        assert abs(plate.BoundingBox().zmax - z - 2) < 1e-5
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(plate.wrapped, props, 1e-10, True, False)
        expected = 240 - (2 * math.pi * 2.2 ** 2 if z in openings else 0)
        assert abs(props.Mass() - expected) < 1e-6, (z, props.Mass(), expected)
        solid, = plate.Solids()
        assert solid.isInside((0, 0, z + 1)) == (z not in openings)
        assert solid.isInside((2.21, 0, z + 1))
    assert levels == {0, 4, 8}


with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    verify(sample, work / "original", set())
    if len(sys.argv) > 2:
        edited = Path(sys.argv[2]) / "multi-cut.sldrcad"
        project = json.loads(edited.read_bytes())
        upper, middle, lower = project["profiles"]
        assert not middle.get("features")
        a, = upper["features"]
        b, = lower["features"]
        assert a["cut"] and b["cut"] and a["pull"]["cut_group"] == b["pull"]["cut_group"]
        verify(edited, work / "checked", {0, 8})
        print("Verified two coaxial holes and the intact middle plate in STEP.")
    else:
        print("Verified the three-plate sample in STEP.")
