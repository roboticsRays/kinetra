"""Replay nested folders in installed SolidCraft and inspect the released examples."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cascade_exchange import reference
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    base = json.loads((package / "view3d-cascade-before.sldrcad").read_bytes())
    reference(directory, base, "baseline")
    prefix = json.loads((directory / "native.json").read_bytes())["commands"]
    stages = [{"Base": 1}, {"Sketch": 2}, {"Operation": [1, 1]},
              {"Sketch": 5}, {"Operation": [1, 2]}]
    script = directory / "timeline.json"
    out = directory / "reference.json"

    def run(queries):
        cmds = prefix + [dict(command="timeline." + k, params=v) for k, v in queries]
        script.write_text(json.dumps(dict(commands=cmds)), encoding="utf8")
        subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results", "--json-out",
                        str(out)], check=True)
        return json.loads(out.read_text("utf-8-sig"))[-len(queries):]

    ops = [("rollback", dict(position=3)),
           ("group", dict(name="Cuts", features=[2, 3, 4, 5])),
           ("group", dict(name="Second", features=[4, 5], parent=6)),
           ("rename_group", dict(group=7, name="Cut #2"))]
    for suffix, extra, count in [
        ("", [], 2),
        ("-moved", [("move_to_group", dict(group=6, features=[4]))], 2),
        ("-lifted", [("ungroup", dict(group=7))], 1),
    ]:
        ops.extend(extra)
        expected = run(ops + [("inspect", dict(group=k + 6)) for k in range(count)])[-count:]
        path = package / f"view3d-folders{suffix}.sldrcad"
        content = json.loads(path.read_bytes())
        assert content["format"] == "solidarcad.sketch/30"
        groups = content["views"]["build"]["folders"]
        assert len(groups) == count
        for k, row in enumerate(expected):
            folder = groups[str(k + 1)]
            assert folder["name"] == row["name"]
            assert folder.get("parent") == (row["parent"] - 5 if row["parent"] else None)
            assert sorted(stages.index(e) + 1 for e in folder["entries"]) == row["features"]
        dest = directory / ("step" + suffix)
        subprocess.run([package / "SolidarCAD.exe", "--export-components", path, dest], check=True)
        volumes = []
        for f in dest.glob("*.step"):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            v = shape.Volume()
            volumes.append(round(v, 4))
            back = solidcraft(directory, f, f"read{suffix}-{f.stem}")
            assert len(back) == 1 and abs(back[0] - v) < 1e-4
        assert sorted(volumes) == [1000, 2400, 4600], volumes
        print("Folders", suffix, expected, volumes)
    deleted = run(ops + [("delete", dict(groups=[6]))])[-1]
    assert deleted["deleted"] == [2, 3, 4, 5] and deleted["groups"] == [6]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
