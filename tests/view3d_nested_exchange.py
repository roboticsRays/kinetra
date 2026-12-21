"""Cross-check the nested selection fixture and independent roller with SolidCraft and CadQuery."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    model = package / "view3d-nested.sldrcad"
    doc = json.loads(model.read_bytes())
    lower, upper, roller = doc["profiles"]
    assert [p["model_id"] for p in doc["profiles"]] == [1, 2, 3]
    parent, = upper["component"]["mates"]
    assert parent["kind"] == "Parent" and parent["target"] == 0
    assert not roller["component"]["mates"]
    # select.filter is an echo in the CLI. Click expansion is checked by the
    # desktop test and the manual cases. Compare the resulting set operations.
    modes = ["face", "body", "component"]
    commands = [
        dict(command="solid." + p["base"]["key"],
             params=dict(body_name=f"B{p['model_id']}", **p["base"]["args"]))
        for p in doc["profiles"]
    ]
    commands.extend(dict(command="select.filter", params=dict(mode=x)) for x in modes)
    commands.extend([
        dict(command="select.mode", params=dict(mode="components")),
        dict(command="select.set", params=dict(items=[dict(type="body", name=b) for b in ["B1", "B2"]])),
        dict(command="select.invert", params={}),
        dict(command="selection.get", params={}),
        dict(command="select.all", params={}),
        dict(command="select.clear", params={}),
        dict(command="selection.get", params={}),
    ])
    script = directory / "script.json"
    result = directory / "result.json"
    script.write_text(json.dumps(dict(commands=commands)), encoding="utf8")
    subprocess.run(["solidcraft-cli", "run", str(script), "--quiet", "--results", "--json-out",
                    str(result)], check=True)
    data = json.loads(result.read_text("utf-8-sig"))
    assert [x["mode"] for x in data[3:7]] == modes + ["components"]
    assert [x["selected"] for x in data if "selected" in x] == [2, 1, 3, 0]
    item, = data[9]["items"]
    assert item["name"] == "B3" and abs(item["volume_mm3"] - math.pi * 500) < 1e-5
    assert data[-1]["items"] == []
    for dx in (0, 7):
        lower["component"]["pose"]["t"][0] = dx
        current = directory / f"moved-{dx}.sldrcad"
        current.write_text(json.dumps(doc), encoding="utf8")
        dest = directory / f"step-{dx}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", current, dest], check=True)
        files = sorted(dest.glob("*.step"))
        assert len(files) == 3
        for index, f in enumerate(files):
            shape = cq.importers.importStep(str(f)).val()
            assert shape.isValid() and len(shape.Solids()) == 1
            v = shape.Volume()
            assert abs(v - (8000 if index < 2 else item["volume_mm3"])) < 1e-4
            box = shape.BoundingBox()
            assert abs(box.xmin - (dx if index < 2 else 15)) < 1e-5
            assert abs(box.zmin - [0, 20, 35][index]) < 1e-5
            back = solidcraft(directory, f, f"nested-{dx}-{index}")
            assert len(back) == 1 and abs(back[0] - v) < 1e-4
        print("Nested supports", dx, "mm, independent roller, selection 2 1 3 0")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
