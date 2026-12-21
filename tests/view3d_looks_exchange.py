"""Compare the R52 body/face appearance fixture with the installed SolidCraft CLI."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq


def compare(package, directory):
    model = json.loads((package / "view3d-nested.sldrcad").read_bytes())
    commands = [("solid." + p["base"]["key"], dict(body_name=f"B{p['model_id']}", **p["base"]["args"]))
                for p in model["profiles"]]
    commands.extend([
        ("appearance.assign", dict(bodies=["B2"], color="#E3290C")),
        ("appearance.assign", dict(body="B3", faces=[[25, 10, 45]], color="#E3290C")),
        ("select.same_look", dict(body="B2")), ("selection.get", {}),
        ("select.same_look", dict(body="B3", face=0)), ("selection.get", {}),
        ("select.same_look", dict(body="B1")), ("selection.get", {}),
        ("appearance.assign", dict(body="B3", faces=[[20, 10, 35], [20, 10, 55]], color="#E3290C")),
        ("select.same_look", dict(body="B1")), ("selection.get", {}),
    ])
    src = directory / "commands.json"
    out = directory / "results.json"
    src.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k, v in commands])), encoding="utf8")
    subprocess.run(["solidcraft-cli", "run", str(src), "--quiet", "--results", "--json-out", str(out)], check=True)
    data = json.loads(out.read_text("utf-8-sig"))
    # Same fixture and assertions as the Rust test for the live editor.
    for i, ids in [(6, ["B2", "B3"]), (8, ["B2", "B3"]), (10, ["B1", "B3"]), (13, ["B1"])]:
        assert data[i - 1]["selected"] == len(ids)
        assert [x["name"] for x in data[i]["items"]] == ids
    color = data[3]["appearance"]
    assert color == data[4]["appearance"] == data[11]["appearance"]
    look = dict(name=color["name"], rgba=[*bytes.fromhex(color["color"][1:]), round(color["opacity"] * 255)])
    marks = []
    model["views"]["finishes"] = {"2": dict(body=look), "3": dict(faces=marks)}
    for stage, assign in enumerate((4, 11)):
        for f in data[assign]["faces"]:
            marks.append(dict(index=len(marks), local=f["point"], surface=1 if stage == 0 else 0, look=look))
        current = directory / f"painted-{stage}.sldrcad"
        current.write_text(json.dumps(model), encoding="utf8")
        dest = directory / f"step-{stage}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", current, dest], check=True)
        shapes = [cq.importers.importStep(str(f)).val() for f in sorted(dest.glob("*.step"))]
        assert len(shapes) == 3 and all(shape.isValid() for shape in shapes)
        assert len(shapes[2].Faces()) == 3
        assert math.isclose(shapes[2].Volume(), data[6]["items"][1]["volume_mm3"])
        assert math.isclose(shapes[1].Volume(), data[6]["items"][0]["volume_mm3"])
    print("Same look: matching face/body, partially covered base, fully covered base, 6 valid STEP files")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        compare(Path(sys.argv[1]), Path(work))
