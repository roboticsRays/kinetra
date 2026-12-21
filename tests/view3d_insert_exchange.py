"""Check six files written by new_body_joins_only_the_deepest_folder_spanning_its_insertion_slot.

Set INSERT_EXAMPLE to an existing directory before running that Rust test.
Then use tests/run_view3d.py RELEASE --insert DIRECTORY.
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
    initial = json.loads((package / "view3d-cascade-before.sldrcad").read_bytes())
    reference(directory, initial, "baseline")
    prefix = json.loads((directory / "native.json").read_bytes())["commands"]
    events = [{"Base": 1}, {"Sketch": 2}, {"Operation": [1, 1]},
              {"Sketch": 5}, {"Operation": [1, 2]}]
    for pos in range(6):
        path = source / f"view3d-insert-{pos}.sldrcad"
        doc = json.loads(path.read_bytes())
        build = doc["views"]["build"]
        args = next(p["base"]["args"] for p in doc["profiles"] if p["model_id"] == 7)
        queries = [
            ("timeline.rollback", dict(position=pos)),
            ("timeline.group", dict(name="Cuts", features=[2, 3, 4, 5])),
            ("timeline.group", dict(name="Cut #2", features=[4, 5], parent=6)),
            ("solid.box", dict(args, body_name="New")),
            ("timeline.inspect", dict(group=6)),
            ("timeline.inspect", dict(group=7)),
        ]
        script = directory / f"insert-{pos}.json"
        result = directory / "results.json"
        commands = prefix + [dict(command=cmd, params=p) for cmd, p in queries]
        script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
        subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results", "--json-out",
                        str(result)], check=True)
        groups = json.loads(result.read_text("utf-8-sig"))[-2:]
        expected = sorted(solidcraft(directory, script, f"native-{pos}"))
        order = [*range(1, pos+1), 8, *range(pos+1, 6)]
        ids = {8: {"Base": 7}, **dict(enumerate(events, start=1))}
        logical = [e for e in build["order"] if e in ids.values()]
        assert logical == [ids[i] for i in order]
        visible = [e for e in build["order"][:build.get("at")] if e in ids.values()]
        assert visible == logical[:pos+1], visible
        for k, group in enumerate(groups, start=1):
            folder = build["folders"][str(k)]
            assert folder["name"] == group["name"]
            assert [i for i in order if ids[i] in folder["entries"]] == group["features"]
        dest = directory / f"step-{pos}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", path, dest], check=True)
        measured = []
        for f in dest.glob("*.step"):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            measured.append(shape.Volume())
        assert len(measured) == len(expected) and measured
        assert all(abs(a - b) < 1e-4 for a, b in zip(sorted(measured), expected))
        print("Insert", pos, [g["features"] for g in groups], sorted(measured))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work), Path(sys.argv[2]))
