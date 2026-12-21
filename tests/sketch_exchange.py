"""Run the packaged Windows exporter and inspect its output with independent readers."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
os.environ.setdefault("XDG_CACHE_HOME", str(ROOT / "tmp" / "qa-cache"))

import cadquery as cq
import ezdxf
from ezdxf.lldxf.encoding import decode_dxf_unicode
from svgpathtools import svg2paths


def close(value, expected, tolerance=1e-4):
    assert math.isclose(value, expected, abs_tol=tolerance, rel_tol=1e-8), (
        value, expected
    )


def read_dxf(path):
    doc = ezdxf.readfile(path)
    audit = doc.audit()
    assert not audit.errors, [(str(e.message), str(e.entity)) for e in audit.errors]
    assert doc.units == 4, (path, doc.units)
    return list(doc.modelspace())


def check_step(path, volume, dims):
    model = cq.importers.importStep(str(path))
    solids = model.solids().vals()
    assert len(solids) == 1 and solids[0].isValid(), path
    box = solids[0].BoundingBox()
    for actual, expected in zip((box.xlen, box.ylen, box.zlen), dims, strict=True):
        close(actual, expected)
    # Curved trims require adaptive integration. Keep the comparison tolerance fixed.
    close(solids[0].Volume(tol=1e-10), volume)
    return solids[0]


def check_svg(path, width, height):
    root = ET.parse(path).getroot()
    for key, target in (("width", width), ("height", height)):
        assert root.attrib[key].endswith("mm")
        close(float(root.attrib[key][:-2]), target)
    paths, _ = svg2paths(str(path))
    loops = [loop for p in paths for loop in p.continuous_subpaths()]
    assert loops and all(loop.isclosed() for loop in loops), path
    return loops


def check_view(path, diameter):
    entities = read_dxf(path)
    drawing = entities[0].doc
    assert any(x.dxf.layer == "CENTER" for x in entities)
    assert drawing.layers.get("CENTER").dxf.linetype == "CENTER"
    assert drawing.linetypes.get("CENTER").pattern_tags.compile() == (6, 1, 1, 1)
    texts = [
        decode_dxf_unicode(x.dxf.text) for x in entities if x.dxftype() == "TEXT"
    ]
    assert any(f"Ø{diameter}" in t and "мм" in t for t in texts), texts


def check(build, output):
    exe = build / "SolidarCAD.exe"

    def run(*args):
        subprocess.run(
            [str(exe), *map(str, args)], cwd=output, check=True, timeout=180
        )

    def export(model, which, mode, ext):
        path = output / f"{model.stem}-{which.replace(':', '-')}-{mode}.{ext}"
        run("--sketch", model, which, mode, path)
        assert path.stat().st_size > 0
        return path

    fixture = build / "extrusion.sldrcad"
    if fixture.is_file():
        # A symmetric base, followed by two independent circular regions
        # selected in one operation. Read back the solid, not the exporter CSV.
        data = json.loads(fixture.read_text(encoding="utf-8-sig"))
        base = data["profiles"][0]
        run("--export-components", fixture, output / "symmetric")
        plate = check_step(output / "symmetric/part-001.step", 25600, (80, 40, 8))
        close(plate.BoundingBox().zmin, -4)
        book = data["sketches"][1]["book"].copy()
        book["choices"] = [
            {"outer": [f"c{i}"], "holes": [], "witness": [x, 0]}
            for i, x in enumerate((-25, 25), 1)
        ]
        base["features"] = [{
            "id": 1, "cut": True, "depth": 10, "tool": "Poly", "points": [],
            "frame": [[1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0]],
            "book": book,
            "pull": {**base["pull"], "source": 2, "distance": [10, 5]},
        }]
        model = output / "two-bores.sldrcad"
        model.write_text(json.dumps(data), encoding="utf-8")
        run("--export-components", model, output / "two-bores")
        part = check_step(output / "two-bores/part-001.step", 25600 - 576 * math.pi, (80, 40, 8))
        # STEP can encode the same bore as a cylinder or an extruded circle.
        # Verify the material on both sides of each radius, independent of tags.
        walls = [f for f in part.Faces() if f.geomType() != "PLANE"]
        close(sum(f.Area() for f in walls), 2 * math.pi * 12 * 8)
        for x in (-25, 25):
            for z in (-3.99, 0, 3.99):
                for angle in range(0, 360, 45):
                    a = math.radians(angle)
                    for radius in (5.99, 6.01):
                        point = (x + radius * math.cos(a), radius * math.sin(a), z)
                        assert part.isInside(point) == (radius > 6), point
        print("Symmetric plate and two through holes OK")

    for name in ("parameters", "history"):
        fixture = build / f"sketch-{name}.sldrcad"
        data = json.loads(fixture.read_text(encoding="utf-8-sig"))
        for w in (80, 100):
            width = next(v for v in data["variables"] if v["name"] == "W")
            width["expression"] = f"{w} mm"
            model = output / f"{name}-{w}.sldrcad"
            model.write_text(json.dumps(data), encoding="utf-8")
            folder = output / model.stem
            run("--export-components", model, folder)
            h = w / 2
            depth = 8 if name == "history" else w / 10
            volume = w * h * depth - (216 if name == "history" else 0)
            solid = check_step(folder / "part-001.step", volume, (w, h, depth))
            if name == "history":
                floors = [
                    f for f in solid.Faces()
                    if abs(f.Center().z - 6) < 1e-6 and abs(f.Area() - 36) < 1e-6
                ]
                assert len(floors) == 3

            outline = export(model, "body:1", "selected", "dxf")
            read_dxf(outline)
            plate = cq.importers.importDXF(str(outline))
            faces = plate.vals()
            assert len(faces) == 1 and faces[0].isValid()
            close(faces[0].Area(), w * h)
            close(plate.wires().toPending().extrude(depth).val().Volume(), w * h * depth)
            paths = check_svg(export(model, "body:1", "selected", "svg"), w, h)
            close(abs(paths[0].area()), w * h)

            curves = read_dxf(export(model, "sketch:1", "geometry", "dxf"))
            count = 2 if name == "history" else 1
            assert len(curves) == count and all(x.dxftype() == "CIRCLE" for x in curves)
            for x in curves:
                close(x.dxf.radius, w / 10)
            if name == "parameters":
                close(curves[0].dxf.center.x, 20)
                close(curves[0].dxf.center.y, 20)
                check_svg(export(model, "sketch:1", "geometry", "svg"), w / 5, w / 5)
                check_view(export(model, "sketch:1", "view", "dxf"), w // 5)
            print(f"{model.stem} STEP {volume} DXF {w*h} SVG {w}x{h} diameter {w//5} x {count}")

    for name in ("sketch-snaps", "sketch-locked"):
        path = export(build / f"{name}.sldrcad", "sketch:1", "geometry", "dxf")
        segments = read_dxf(path)
        assert len(segments) == 2 and all(e.dxftype() == "LINE" for e in segments)
        lengths = sorted(e.dxf.start.distance(e.dxf.end) for e in segments)
        close(lengths[0], 60)
        close(lengths[1], 100)

    plate = build / "sketcher.sldrcad"
    dxf = export(plate, "body:1", "geometry", "dxf")
    read_dxf(dxf)
    faces = cq.importers.importDXF(str(dxf)).vals()
    assert len(faces) == 1 and len(faces[0].innerWires()) == 3 and faces[0].isValid()
    # 100x60 with R8 corners, two Ø8 bores and one slot (24 between centres).
    area = 6000 - 64 * (4 - math.pi) - 32 * math.pi - 240 - 25 * math.pi
    close(faces[0].Area(), area)
    assert len(check_svg(export(plate, "body:1", "geometry", "svg"), 100, 60)) == 4
    run("--export-components", plate, output / "plate")
    check_step(output / "plate/part-001.step", area * 8, (100, 60, 8))
    print("Open segments and plate with 3 holes OK")

    sector = build / "sketch-sector.sldrcad"
    dxf = export(sector, "body:1", "selected", "dxf")
    read_dxf(dxf)
    face = cq.importers.importDXF(str(dxf)).val()
    close(face.Area(), 25 * math.pi, 0.001)
    check_svg(export(sector, "body:1", "selected", "svg"), 10, 10)
    run("--export-components", sector, output / "sector")
    check_step(output / "sector/part-001.step", 200 * math.pi, (10, 10, 8))

    # First point, end of vertical leg and end of spline in sketch-3d.
    for mode, axes in (("xy", (0, 1)), ("xz", (0, 2)), ("yz", (1, 2))):
        path = export(build / "sketch-3d.sldrcad", "sketch:1", mode, "dxf")
        lines = read_dxf(path)
        assert len(lines) > 2 and all(
            e.dxftype() == "LINE" and e.dxf.start.distance(e.dxf.end) > 1e-9
            for e in lines
        )
        for point, expected in (
            (lines[0].dxf.start, (-40, -20, 0)),
            (lines[1 if mode == "xz" else 0].dxf.end, (10, -20, 32)),
            (lines[-1].dxf.end, (55, 21, 0)),
        ):
            close(point.x, expected[axes[0]])
            close(point.y, expected[axes[1]])
    print("Sector and spatial projections OK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("build", type=Path)
    parser.add_argument("--output", type=Path, help="New directory for a second CAD reader")
    args = parser.parse_args()
    if args.output:
        output = args.output.resolve()
        output.mkdir(parents=True, exist_ok=False)
    else:
        (ROOT / "tmp").mkdir(exist_ok=True)
        output = Path(tempfile.mkdtemp(prefix="external-", dir=ROOT / "tmp"))
    print(f"CadQuery {cq.__version__}, ezdxf {ezdxf.__version__}, {output}")
    check(args.build.resolve(), output)
