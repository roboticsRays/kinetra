"""Recompute the live datum and inspect output from the ordinary Preview 5 EXE."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    fixture = package / "view3d-support.sldrcad"
    for test in (12, -7, 0, "missing", "unknown", "bad-color", "wrong-type"):
        doc = json.loads(fixture.read_text(encoding="utf-8-sig"))
        views = doc["views"]
        node = views["nodes"][0]
        if test == "missing":
            views["nodes"].clear()
        elif test == "unknown":
            views["supports"] = {"45": "Опора"}
        elif test == "bad-color":
            views["finishes"]["3"]["body"]["name"] = ""
        elif test == "wrong-type":
            node.update(key="construct.point.vertex",
                        args={"point": {"body": "B3", "vertex": [40, 20, 4]}})
        else:
            node["args"]["offset"] = test
        source = directory / "model.sldrcad"
        source.write_text(json.dumps(doc), encoding="utf8")
        dest = directory / str(test)
        trial = subprocess.run([package / "SolidarCAD.exe", "--export-components", source, dest],
                               capture_output=True)
        files = list(dest.glob("*.step"))
        if isinstance(test, str):
            assert trial.returncode != 0 and not files, test
            print("Rejected", test)
            continue
        trial.check_returncode()
        assert len(files) == 1
        body = cq.importers.importStep(str(files[0])).val()
        assert body.isValid() and len(body.Solids()) == 1
        bounds = body.BoundingBox()
        assert abs(bounds.zmin - test + 4) < 1e-5 and abs(bounds.zmax - test - 4) < 1e-5
        assert abs(body.Volume() - 25600) < 1e-4
        ref = solidcraft(directory, files[0], "reference")
        assert len(ref) == 1 and abs(ref[0] - body.Volume()) < 1e-4
        print("Plane", test, "bounds", bounds.zmin, bounds.zmax, "volume", ref[0])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as name:
        verify(Path(sys.argv[1]), Path(name))
