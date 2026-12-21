"""Cross-check eight active/parked feature and folder moves against SolidCraft.

Use REORDER_EXAMPLE to write fixtures from the two reorder_assembly Rust tests,
then supply their directory via tests/run_view3d.py RELEASE --reorder DIRECTORY.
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
    events = [{"Base": 1}, {"Sketch": 2}, {"Operation": [1, 1]},
              {"Sketch": 5}, {"Operation": [1, 2]}]
    for name, cmd, params, ids, active in [
        ("one", "reorder", dict(feature=4, position=1, active=True), [1, 4, 2, 3, 5], 4),
        ("two", "reorder_many", dict(features=[4, 2], position=0, active=True), [2, 4, 1, 3, 5], 4),
        ("same", "reorder_many", dict(features=[5, 4], position=3, active=True), [1, 2, 3, 4, 5], 5),
        ("hold", "reorder", dict(feature=3, position=2, active=False), [1, 2, 3, 4, 5], 2),
        ("fixed", "reorder", dict(feature=4, position=1), [1, 4, 2, 3, 5], 3),
        ("extract", "move_many", dict(features=[4], position=0, active=True), [4, 1, 2, 3, 5], 4),
        ("nested", "move_many", dict(groups=[7], features=[5], position=3, active=True), [1, 2, 3, 4, 5], 5),
        ("to-parent", "move_many", dict(features=[4], group=6, position=2, active=True), [1, 2, 4, 3, 5], 4),
    ]:
        path = source / f"view3d-reorder-{name}.sldrcad"
        build = json.loads(path.read_bytes())["views"]["build"]
        queries = [("rollback", dict(position=3))]
        folders = cmd == "move_many"
        if folders:
            queries.extend([("group", dict(name="Cuts", features=[2, 3, 4, 5])),
                            ("group", dict(name="Cut #2", features=[4, 5], parent=6))])
        queries.append((cmd, params))
        if folders:
            queries.extend([("inspect", dict(group=6)), ("inspect", dict(group=7))])
        script = directory / "script.json"
        result = directory / "results.json"
        commands = prefix + [dict(command="timeline." + k, params=p) for k, p in queries]
        script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
        subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results", "--json-out",
                        str(result)], check=True)
        replies = json.loads(result.read_text("utf-8-sig"))
        move = replies[-3 if folders else -1]
        assert move["position"] == params["position"]
        if cmd == "reorder":
            assert move["feature"] == params["feature"]
        else:
            assert move["features"] == ([4, 5] if name == "nested" else sorted(params["features"]))
        if folders:
            for k, ref in enumerate(replies[-2:], start=1):
                group = build["folders"][str(k)]
                assert [i for i in ids if events[i-1] in group["entries"]] == ref["features"]
                assert group.get("parent") == (ref["parent"] - 5 if ref["parent"] else None)
        assert [events.index(e)+1 for e in build["order"] if e in events] == ids
        assert [events.index(e)+1 for e in build["order"][:build.get("at")] if e in events] == ids[:active]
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
        print("Reorder", name, ids[:active], sorted(measured))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work), Path(sys.argv[2]))
