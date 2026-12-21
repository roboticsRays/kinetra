"""Preview 5 construction markers, native SolidCraft 0.63 timeline and STEP.
Accept the bundled legacy pair or a new saved mate created in the Preview UI.
"""
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, source, directory):
    doc = json.loads(source.read_text(encoding="utf-8-sig"))
    a, b = [p["component"] for p in doc["profiles"]]
    mate, = b["mates"]
    assert mate["kind"] == "Center" and mate["target"] == 0
    if doc["format"] == "solidarcad.sketch/26":
        # The legacy fixture has no recorded pose. Recreate its original placement.
        mate["before"] = copy.deepcopy(a["pose"])
        doc["format"] = "solidarcad.sketch/27"
    else:
        assert doc["format"] == "solidarcad.sketch/27"
        assert mate["before"] == a["pose"]

    def export(name, data):
        trial = directory / "trial.sldrcad"
        trial.write_text(json.dumps(data), encoding="utf8")
        dest = directory / name
        process = subprocess.run([str(package / "SolidarCAD.exe"), "--export-components",
                                  str(trial), str(dest)], capture_output=True)
        return process, sorted(dest.glob("*.step"))

    ref = directory / "reference.json"
    saved = package / "view3d-marker-result.sldrcad"
    held = json.loads(saved.read_bytes()) if saved.exists() else None
    if held:
        history = held["views"]["build"]
        assert history["at"] == 2 and history["rest"]["2"]["mates"][0][0] == 1
        assert history["rest"]["2"]["mates"][0][1]["before"] == a["pose"]
        assert not held["profiles"][1]["component"]["mates"]
        assert held["profiles"][1]["component"]["pose"] == a["pose"]
    commands = [dict(command="solid.box", params=dict(length=40, width=20, height=10, body_name=t))
                for t in ("Left", "Right")]
    for position in (0, 1, 2, 3):
        rollback = dict(command="timeline.rollback", params=dict(position=min(position, 2)))
        ref.write_text(json.dumps(dict(commands=commands + [rollback])), encoding="utf8")
        expected = solidcraft(directory, ref, f"solids-{position}")
        assert expected == [8000.] * min(position, 2)
        data = copy.deepcopy(doc)
        if position < 3:
            comp = data["profiles"][1]["component"]
            comp["mates"] = []
            comp["pose"] = mate["before"]
            data["views"]["build"] = dict(
                at=position, order=[{"Base": 1}, {"Base": 2}, {"Mate": [2, 0]}],
                rest={"2": dict(pose=b["pose"], mates=[[1, mate]])})
            if position < 2:
                data["views"]["paused_order"] = [1, 2]
        proc, paths = export(f"stage-{position}", data)
        assert len(paths) == len(expected), (paths, proc.stderr)
        if paths:
            proc.check_returncode()
        else:
            assert position == 0 and proc.returncode != 0
            assert "Добавьте тело" in proc.stderr.decode("utf8"), proc.stderr
        for i, path in enumerate(paths):
            shape = cq.importers.importStep(str(path)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            assert abs(shape.Volume() - expected[i]) < 1e-5
            box = shape.BoundingBox()
            xmin, zmin = (-45, 0) if i == 0 else ((5, 0) if position == 2 else (-45, 10))
            assert abs(box.xmin - xmin) < 1e-5 and abs(box.zmin - zmin) < 1e-5
            assert abs(box.xmax - xmin - 40) < 1e-5 and abs(box.zmax - zmin - 10) < 1e-5
            values = solidcraft(directory, path, f"import-{position}-{i}")
            assert len(values) == 1 and abs(values[0] - expected[i]) < 1e-5
        print("Build position", position, "STEP volumes", expected)
        if position == 2:
            if held:
                # Exercise the actual persisted UI marker, independent of the synthetic cases.
                destination = directory / "saved-ui"
                subprocess.run([str(package / "SolidarCAD.exe"), "--export-components",
                                str(saved), str(destination)], check=True)
                files = sorted(destination.glob("*.step"))
                assert len(files) == 2
                for i, file in enumerate(files):
                    shape = cq.importers.importStep(str(file)).val()
                    assert shape.isValid() and abs(shape.Volume() - 8000) < 1e-5
                    assert abs(shape.BoundingBox().xmin - (-45, 5)[i]) < 1e-5
                    assert abs(shape.BoundingBox().zmin) < 1e-5
                print("Verified saved UI position 2")
            data["views"]["build"]["rest"]["2"]["mates"][0][0] = 77
            proc, paths = export("broken-reference", data)
            assert proc.returncode != 0 and not paths
            assert "опора отложенного сопряжения" in proc.stderr.decode("utf8"), proc.stderr


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]), Path(work))
