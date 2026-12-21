"""Cross-check named body and face selections on the nested fixture."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq


def compare(package, directory):
    sample = json.loads((package / "view3d-nested.sldrcad").read_bytes())
    commands = [("solid." + p["base"]["key"], dict(body_name=f"B{p['model_id']}", **p["base"]["args"]))
                for p in sample["profiles"]]
    commands.extend([
        ("select.set", dict(items=[dict(type="body", name=b) for b in ["B1", "B2"]])),
        ("named_selection.save", dict(name=" 50 ")), ("selection.get", {}),
        ("select.invert", {}), ("named_selection.update", dict(selection="50")),
        ("named_selection.rename", dict(selection="50", name="51")),
        ("select.clear", {}), ("named_selection.apply", dict(selection="51")), ("selection.get", {}),
        ("named_selection.save", {}),
        ("named_selection.save", dict(name="З", items=[dict(type="face", body="B1", point=[12, 9, 10])])),
        ("named_selection.save", dict(name="А", items=[dict(type="face", body="B3", point=[25, 10, 45])])),
        ("named_selection.list", {}), ("select.clear", {}),
        ("named_selection.apply", dict(selection="З")), ("selection.get", {}),
        ("named_selection.apply", dict(selection="А")), ("selection.get", {}),
        ("named_selection.delete", dict(selection="51")), ("named_selection.list", {}),
        ("selection.get", {}),
    ])
    src = directory / "command.json"
    out = directory / "reply.json"
    src.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])), encoding='utf8')
    subprocess.run(["solidcraft-cli", "run", str(src), "--quiet", "--results", "--json-out", str(out)], check=True)
    results = json.loads(out.read_text("utf-8-sig"))
    assert results[4]["selection"] == "50"
    assert [b["name"] for b in results[5]["items"]] == ["B1", "B2"]
    assert results[6]["selected"] == 1 and results[7]["count"] == 1
    assert results[10]["skipped"] == 0 and results[11]["items"][0]["name"] == "B3"
    entries = results[15]["selections"]
    assert [s["name"] for s in entries] == ["51", results[12]["selection"], "З", "А"]
    assert entries[1]["generated"] and results[21]["deleted"] == "51"
    assert results[22]["selections"] == entries[1:]
    assert results[23] == results[20]
    assert results[17]["skipped"] == results[19]["skipped"] == 0
    lid, = results[18]["items"]
    wall, = results[20]["items"]
    assert lid["planar"] and lid["body"] == "B1" and lid["point"] == [12, 9, 10]
    assert not wall["planar"] and wall["body"] == "B3" and wall["diameter"] == 10
    assert math.isclose(wall["area_mm2"], math.pi * 200)
    # Verify both the old map and the new ordered list in the packaged reader.
    for version, sets in [(27, {"50": [1, 2]}),
                          (33, [{"name":"50", "ids":[1, 2]}, {"name":"51", "ids":[3]},
                                {"name":"Lost", "ids":[], "lost":1}])]:
        sample["format"] = f"solidarcad.sketch/{version}"
        sample["views"]["sets"] = sets
        current = directory / f"groups-{version}.sldrcad"
        current.write_text(json.dumps(sample), encoding="utf8")
        dest = directory / f"step-{version}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", current, dest], check=True)
        shapes = [cq.importers.importStep(str(f)).val() for f in sorted(dest.glob("*.step"))]
        assert len(shapes) == 3 and all(shape.isValid() for shape in shapes)
        assert any(math.isclose(face.Area(), lid["area_mm2"]) for face in shapes[0].Faces())
        assert any(math.isclose(face.Area(), wall["area_mm2"]) for face in shapes[2].Faces())

    # A bad set must fail during file validation, before writing any geometry.
    bad = [
        [{"name": "Duplicate", "ids": [1]}, {"name": "Duplicate", "ids": [2]}],
        [{"name": "Bad", "ids": [0]}],
        [{"name": "Empty", "ids": []}],
        [{"name": "Too long" * 17, "ids": [1]}],
        [{"name": "Twice", "ids": [1, 1]}],
        [{"name": "Overflow", "ids": [2], "lost": 2**64 - 1}],
    ]
    for i, invalid in enumerate(bad):
        sample["views"]["sets"] = invalid
        damaged = directory / f"bad-{i}.sldrcad"
        damaged.write_text(json.dumps(sample), encoding="utf8")
        dest = directory / f"refused-{i}"
        run = subprocess.run([package / "SolidarCAD.exe", "--export-components", damaged, dest],
                             capture_output=True)
        assert run.returncode != 0 and not list(dest.glob("*.step")), i
    print("Named sets, save 2, invert 1, update, rename, delete, plane/cylinder and legacy read OK")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        compare(Path(sys.argv[1]), Path(work))
