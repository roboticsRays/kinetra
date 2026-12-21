"""Check the number of exported solids, volumes and connectivity after native joins."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import cadquery as cq

root = Path(__file__).resolve().parents[1]
release = Path(sys.argv[1]).resolve(strict=True)
sample = release / "stack-join.sldrcad"
assert sample.read_bytes() == (root / "examples" / sample.name).read_bytes()
assert (release / "MultiJoin.cmd").read_bytes() == (root / "packaging" / "MultiJoin.cmd").read_bytes()


def solids(source, folder, expected):
    subprocess.run([release / "SolidarCAD.exe", "--export-components", source, folder],
                   check=True, timeout=120)
    parts = []
    for path in folder.glob("part-*.step"):
        shape = cq.importers.importStep(str(path)).val()
        assert shape.isValid() and len(shape.Solids()) == 1
        parts.append(shape.Solids()[0])
    parts.sort(key=lambda s: s.Volume())
    volumes = [s.Volume() for s in parts]
    assert len(volumes) == len(expected), volumes
    assert all(abs(v - e) < 1e-5 for v, e in zip(volumes, expected)), volumes
    return parts


with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    solids(sample, work / "original", [240, 240, 240])
    if len(sys.argv) > 2:
        captures = Path(sys.argv[2])
        for name, count in [("multi-join", 2), ("multi-join-all", 3)]:
            source = captures / f"{name}.sldrcad"
            project = json.loads(source.read_bytes())
            assert project["format"] == "solidarcad.sketch/43"
            assert not project.get("hidden")
            lower = project["profiles"][2]
            feature, = lower["features"]
            assert not feature["cut"]
            ids = {x["id"] for x in feature["pull"]["joined"]}
            assert ids == {p["model_id"] for p in project["profiles"][:count-1]}
            # 12 x 10 x 2 plates and a 4 x 4 x 10 rib. The rib shares a face
            # with the bottom plate, and 2 x 4 x 2 of volume with each other plate.
            total = count * 240 + 160 - (count - 1) * 16
            bodies = solids(source, work / name, [240, total] if count == 2 else [total])
            joined = bodies[-1]
            for z in [-1, 9]:
                assert joined.isInside((0, 0, z))
            assert joined.isInside((0, 0, 4)) == (count == 3)
            for z in [1, 4, 7, 9]:
                assert joined.isInside((7, -2, z))
            if count == 2:
                assert bodies[0].isInside((0, 0, 4))
            else:
                # Translate and rotate the owner. The plates and the rib
                # must remain a single connected solid in its local frame.
                lower["component"]["pose"] = {
                    "r": [[0, 1, 0], [-1, 0, 0], [0, 0, 1]], "t": [50, 10, 0]
                }
                moved = work / "moved.sldrcad"
                moved.write_text(json.dumps(project), encoding="utf-8")
                part, = solids(moved, work / "moved", [848])
                for z in [-1, 4, 9]:
                    assert part.isInside((50, 10, z))
                assert part.isInside((52, 17, 7))
        print("Verified a single fused solid and an independently retained middle plate in STEP.")
    else:
        print("Verified the three plates before adding the rib.")
