"""Validate R18 UI exports of view3d-motion in an isolated project folder."""
import itertools
from pathlib import Path
import math
import struct
import sys
import xml.etree.ElementTree as ET
import zipfile


def stl(path):
    data = path.read_bytes()
    n, = struct.unpack_from("<I", data, 80)
    assert len(data) == 84 + n * 50 and n, path
    return [[struct.unpack_from("<fff", data, off + k)
             for k in (12, 24, 36)] for off in range(84, len(data), 50)]


def three_mf(path):
    with zipfile.ZipFile(path) as archive:
        assert archive.testzip() is None
        doc = ET.fromstring(archive.read("3D/3dmodel.model"))
    assert doc.get("unit", "millimeter") == "millimeter"
    item, = doc.findall(".//{*}build/{*}item")
    obj, = doc.findall(".//{*}object")
    assert item.get("objectid") == obj.get("id")
    mat = list(map(float, item.get("transform", "1 0 0 0 1 0 0 0 1 0 0 0").split()))
    assert len(mat) == 12
    vertices = []
    for v in obj.iterfind(".//{*}vertex"):
        p = [float(v.get(k)) for k in "xyz"] + [1]
        vertices.append(tuple(sum(x * m for x, m in zip(p, mat[j::3])) for j in range(3)))
    return [[vertices[int(t.get(k))] for k in ("v1", "v2", "v3")]
            for t in obj.iterfind(".//{*}triangle")]


def volume(tris):
    return sum(a[i] * (b[j] * c[k] - b[k] * c[j])
               for a, b, c in tris for i, j, k in
               [(0, 1, 2), (1, 2, 0), (2, 0, 1)]) / 6


def verify_print(path):
    tris = stl(path) if path.suffix == ".stl" else three_mf(path)
    xyz = list(zip(*itertools.chain.from_iterable(tris)))
    assert abs(min(xyz[2])) < 1e-5, path
    dims = [max(ax) - min(ax) for ax in xyz]
    expected = {"B1": [10, 20, 40], "B2": [10, 10, 20]}[path.stem]
    assert all(abs(a - b) < 1e-5 for a, b in zip(sorted(dims), expected)), dims
    assert abs(volume(tris) - math.prod(expected)) < 1e-4, path
    print(path.parent.name, path.name, dims, volume(tris))
    return dims


def verify_robot(path):
    doc = ET.parse(path).getroot()
    assert doc.tag == "robot"
    assert all(j.get("type") == "fixed" for j in doc.iterfind("joint"))
    meshes = [m.get("filename") for m in doc.iterfind(".//mesh")]
    visual, = doc.iterfind(".//visual/geometry/mesh")
    tris = stl(path.parent / visual.get("filename"))
    assert math.isclose(volume(tris), 1e-5, rel_tol=1e-6)
    assert max(v[0] for t in tris for v in t) > 0.05999
    assert meshes
    for name in set(meshes):
        mesh = path.parent / name
        assert mesh.resolve().parent == path.parent.resolve() and mesh.stat().st_size
    shapes = [g.tag for g in doc.iterfind(".//collision/geometry/*")]
    print(path.parent.name, shapes, meshes)
    return shapes


def main(root):
    prints = sorted(root.glob("Print-*/*.stl"))
    packages = sorted(root.glob("Print-*/*.3mf"))
    robots = sorted(root.glob("Robot-*/assembly.urdf"))
    assert len(prints) == len(packages) == len(robots) == 3
    for a, b, height in zip(prints, packages, [10, 20, 40]):
        assert a.stem == b.stem
        dims = verify_print(a)
        assert abs(dims[2] - height) < 1e-5
        assert all(abs(x - y) < 1e-5 for x, y in zip(dims, verify_print(b)))
    shapes = [verify_robot(p) for p in robots]
    assert [sorted(s) for s in shapes] == [["box", "mesh"], ["cylinder", "mesh"], ["mesh", "sphere"]]


if __name__ == "__main__":
    main(Path(sys.argv[1]))

