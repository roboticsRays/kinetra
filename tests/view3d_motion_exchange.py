"""Check the two-box motion fixture against installed SolidCraft and the STEP reader."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

def verify(folder, package):
    design = package / "view3d-motion.sldrcad"
    original = design.read_bytes()
    source = json.loads(original)
    commands = []
    def add(command, **params):
        commands.append(dict(command=command, params=params))

    # SolidCraft grounds its first component. Insert the stop, then the slider.
    for part in reversed(source["profiles"]):
        n = str(part["model_id"])
        assert part["component"].get("fixed", False) == (n == "2")
        add("component.activate", component=0)
        add("component.create", name="Part" + n)
        add("solid.box", body_name="B"+n, **part["base"]["args"])
    add("inspect.free_occurrences")
    add("inspect.sweep_clearance", occurrence="Part1:1", direction=[1, 0, 0],
        **{"from": 0, "to": 20, "step": 1, "contact_tolerance": 0.001})
    script, output = folder / "motion.json", folder / "motion-ref.json"
    script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
    subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results",
                    "--json-out", str(output)], check=True)
    free, sweep = json.loads(output.read_text(encoding="utf-8-sig"))[-2:]
    assert free["summary"]["free"] == 1
    slider, = free["occurrences"]
    assert slider["dof"] == 6 and slider["name"] == "Part1:1"
    assert sweep["steps"] == 21
    pair, = sweep["pairs"]
    assert pair["overlap_intervals"] == [[11., 20.]] and pair["unchecked_steps"] == 0
    target = folder / "step"
    subprocess.run([str(package / "SolidarCAD.exe"), "--export-components", str(design),
                    str(target)], check=True)
    a, b = [cq.importers.importStep(str(p)).val() for p in sorted(target.glob("*.step"))]
    assert a.isValid() and b.isValid()
    gap = a.distance(b)
    assert abs(gap-10) < 1e-6 and abs(slider["nearest_neighbor"]["distance_mm"]-gap) < 1e-6
    assert 0 < pair["first_contact"]-gap <= 0.001
    inside = []
    for step in range(21):
        if a.translate((step, 0, 0)).intersect(b).Volume() > 1e-6:
            inside.append(step)
    assert inside == list(range(11, 21)), inside
    print("Gap", gap, "first contact", pair["first_contact"], "overlap", inside)
    assert design.read_bytes() == original

if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        verify(Path(folder), Path(sys.argv[1]).resolve())
