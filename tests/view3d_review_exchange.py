"""Review toggles and CAD geometry after loading old and face-anchored notes."""
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq


def compare(package, directory):
    src = directory / "commands.json"
    out = directory / "results.json"
    states = [dict(visible=True), {}, dict(visible=False)]
    src.write_text(json.dumps(dict(commands=[dict(command="view.review", params=p) for p in states])), encoding="utf8")
    subprocess.run(["solidcraft-cli", "run", str(src), "--quiet", "--results", "--json-out", str(out)], check=True)
    assert json.loads(out.read_text("utf-8-sig")) == states

    model = json.loads((package / "view3d-nested.sldrcad").read_bytes())
    legacy = [3, [20., 10., 55.], "Торец"]
    shape = dict(Round=dict(centre=[20., 10., 0.], axis=[0., 0., 1.], radius=5.))
    face = dict(point=[25., 10., 45.], normal=[1., 0., 0.], shape=shape)
    pin = dict(body=3, anchor=dict(Face=face), status="Open", text="Стенка")
    for number, notes in [(27, [legacy]), (34, [legacy, pin])]:
        model["format"] = f"solidarcad.sketch/{number}"
        model["views"]["notes"] = notes
        current = directory / f"notes-{number}.sldrcad"
        current.write_text(json.dumps(model), encoding="utf8")
        dest = directory / f"step-{number}"
        subprocess.run([package / "SolidarCAD.exe", "--export-components", current, dest], check=True)
        shapes = [cq.importers.importStep(str(f)).val() for f in sorted(dest.glob("*.step"))]
        assert len(shapes) == 3 and all(shape.isValid() for shape in shapes)
        assert math.isclose(shapes[2].Volume(), math.pi * 500)
        assert len(shapes[2].Faces()) == 3

    invalid = [[dict(pin, body=0)], [dict(pin, text=" ")], [dict(pin, text="Й" * 501)],
               [dict(pin, status="invalid")], [dict(pin, anchor=dict(Face=dict(face, normal=[0., 0., 0.])))],
               [legacy] * 201]
    for i, bad in enumerate(invalid):
        model["views"]["notes"] = bad
        current = directory / f"bad-note-{i}.sldrcad"
        current.write_text(json.dumps(model), encoding="utf8")
        dest = directory / f"refused-{i}"
        run = subprocess.run([package / "SolidarCAD.exe", "--export-components", current, dest], capture_output=True)
        assert run.returncode != 0 and not list(dest.glob("*.step")), i
    print("Review: 3 SolidCraft CLI toggles, legacy and anchored notes, 6 valid STEP files, 6 rejected inputs")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        compare(Path(sys.argv[1]), Path(work))
