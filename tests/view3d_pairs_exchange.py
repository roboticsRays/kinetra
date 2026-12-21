"""Rebuild the two kinematic pairs in the packaged app and inspect their STEP solids."""
import csv
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "kinematic-pairs.sldrcad"
assert sample.read_bytes() == (Path(__file__).resolve().parents[1] / "examples" / sample.name).read_bytes()
assert sample.name in (release / "Pairs.cmd").read_text(encoding="utf-8")
project = json.loads(sample.read_text(encoding="utf-8"))
assert project["format"] == "solidarcad.sketch/35"
arm, slide = [p["component"]["mates"][0] for p in project["profiles"][1:]]
assert (arm["kind"], slide["kind"]) == ("Revolute", "Prismatic")


def export(source, target):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, target],
                   check=True, timeout=120)
    with (target / "components.csv").open(encoding="utf-8-sig") as file:
        rows = list(csv.reader(file, delimiter=";"))[1:]
    assert [r[2] for r in rows] == ["Плита", "Рычаг", "Ползун"]
    parts = [cq.importers.importStep(str(target / row[-1])).val() for row in rows]
    assert all(p.isValid() and len(p.Solids()) == 1 for p in parts)
    return parts


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    initial = export(sample, root / "initial")
    # One quarter turn about the off-centre pin and two mm in the guide.
    # Use the saved local axes so reversed cylinder trims work as well.
    arm["value"] += 90 * arm["supports"][1]["Cylinder"]["axis"][2]
    slide["value"] += 2 * slide["supports"][1]["Cylinder"]["axis"][2]
    source = root / "driven.sldrcad"
    source.write_text(json.dumps(project, ensure_ascii=False), encoding="utf-8")
    moved = export(source, root / "driven")
    for before, after in zip(initial, moved):
        assert math.isclose(before.Volume(), after.Volume(), abs_tol=1e-5)
    base, lever, piston = [p.Center().toTuple() for p in initial]
    x, y, z = lever
    expected = [base, (18 - y, x - 18, z), (piston[0], piston[1], piston[2] + 2)]
    assert abs(x - 18) > 1
    for point, part in zip(expected, moved):
        assert math.dist(point, part.Center().toTuple()) < 1e-5
    print("Verified revolute and prismatic drives, STEP placement and volumes.")
