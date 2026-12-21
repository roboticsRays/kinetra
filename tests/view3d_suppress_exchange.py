"""Compare suppression/toggle at the end and behind the timeline marker.

Run suppress_history and tree_removal_of_parked_split with SUPPRESS_EXAMPLE pointing at an existing directory.
Then pass this directory to tests/run_view3d.py with --suppress.
"""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cascade_exchange import reference
from view3d_cutter_exchange import solidcraft


def verify(package, directory, source):
    reference(directory, json.loads((package / "view3d-cascade-before.sldrcad").read_bytes()), "initial")
    prefix = json.loads((directory / "native.json").read_bytes())["commands"]
    for name, pos, count, off in [
        ("future", 3, 1, [False, True]),
        ("last", 5, 1, [False, True]),
        ("mixed", 5, 2, [True, True]),
        ("on", 5, 3, [False, False]),
    ]:
        path = source / f"view3d-suppress-{name}.sldrcad"
        payload = json.loads(path.read_bytes())
        base = next(p for p in payload["profiles"] if p["model_id"] == 1)
        assert [d.get("disabled", False) for d in base["details"]] == off
        script = directory / "script.json"
        result = directory / "results.json"
        commands = prefix + [dict(command="timeline.rollback", params=dict(position=pos))]
        for params in [dict(feature=5), dict(features=[5, 3]), dict(features=[3, 5])][:count]:
            commands.append(dict(command="timeline.suppress", params=params))
        script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
        subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results", "--json-out",
                        str(result)], check=True)
        replies = json.loads(result.read_text("utf-8-sig"))
        assert [q["suppressed"] for q in replies[-count:]] == [True, True, False][:count]
        expected = solidcraft(directory, script, name)
        dest = directory / f"step-{name}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", path, dest], check=True)
        measured = []
        for f in dest.glob("*.step"):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            measured.append(shape.Volume())
        assert len(measured) == len(expected) and measured
        assert all(abs(a - b) < 1e-4 for a, b in zip(sorted(measured), expected))
        assert abs(sum(measured) - 8000) < 1e-4
        print("Suppression", name, pos, off, sorted(measured))

    # Delete one of two parked splits at 3/5. Compare the material that
    # remains both before and after restoring the surviving split.
    for row, other in [(2, 5), (4, 3)]:
        commands = prefix + [
            dict(command="timeline.rollback", params=dict(position=3)),
            dict(command="timeline.suppress", params=dict(features=[3, 5], suppressed=True)),
            dict(command="timeline.delete", params=dict(feature=row + 1)),
        ]
        for state in ("removed", "resumed"):
            if state == "resumed":
                commands.extend([
                    dict(command="timeline.roll_to_end", params={}),
                    dict(command="timeline.suppress", params=dict(feature=other, suppressed=False)),
                ])
            tag = f"{state}-{row}"
            path = source / f"{tag}.sldrcad"
            base = next(p for p in json.loads(path.read_bytes())["profiles"] if p["model_id"] == 1)
            detail, = base["details"]
            assert detail.get("disabled", False) == (state == "removed")
            script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
            expected = solidcraft(directory, script, tag)
            dest = directory / f"step-{tag}"
            subprocess.run([package / "SolidarCAD.exe", "--export-components", path, dest], check=True)
            shapes = [cq.importers.importStep(str(f)).val() for f in dest.glob("*.step")]
            assert all(shape.isValid() and len(shape.Solids()) == 1 for shape in shapes)
            measured = sorted(shape.Volume() for shape in shapes)
            assert len(measured) == len(expected) == (1 if state == "removed" else 3)
            assert all(abs(a - b) < 1e-4 for a, b in zip(measured, expected)), (tag, measured, expected)
            assert abs(sum(measured) - 8000) < 1e-4
            print("Suppressed split deletion", tag, measured)

    # Keep the as-solved position while the joint is disabled. Change the
    # height of the parent box and let the solver catch up on reactivation.
    saved = source / "view3d-suppress-mates-3.sldrcad"
    doc = json.loads(saved.read_bytes())
    assert doc["format"] == "solidarcad.sketch/31"
    left, right = doc["profiles"]
    left["base"]["args"]["height"] = 17
    joint, = right["component"]["mates"]
    assert joint["disabled"] is True
    parked = json.loads((source / "view3d-suppress-mates-0.sldrcad").read_bytes())
    assert parked["format"] == doc["format"]
    assert parked["views"]["build"]["rest"]["2"]["mates"][0][1] == joint
    for disabled, expected_z in ((True, 10), (False, 17)):
        joint["disabled"] = disabled
        trial = directory / "joint.sldrcad"
        trial.write_text(json.dumps(doc), encoding="utf8")
        dest = directory / f"joint-{disabled}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", trial, dest], check=True)
        paths = sorted(dest.glob("*.step"))
        assert len(paths) == 2
        for index, (path, z, height) in enumerate(zip(paths, (0, expected_z), (17, 10))):
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            box = shape.BoundingBox()
            assert abs(box.zmin - z) < 1e-5 and abs(box.zmax - z - height) < 1e-5
            values = solidcraft(directory, path, f"joint-{disabled}-{index}")
            assert len(values) == 1 and abs(values[0] - 800 * height) < 1e-5
        print("Joint disabled", disabled, "child z", expected_z)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work), Path(sys.argv[2]))
