"""Inspect the exported examples/pattern.sldrcad using Open CASCADE."""
import math
import sys
from pathlib import Path
from OCP.STEPControl import STEPControl_Reader
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS
from OCP.GeomAbs import GeomAbs_Cylinder
from OCP.BRepBndLib import BRepBndLib
from OCP.Bnd import Bnd_Box


def shapes(body, kind):
    it = TopExp_Explorer(body, kind)
    while it.More():
        yield it.Current()
        it.Next()


def bounds(shape):
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box, False, False)
    a, b = box.CornerMin(), box.CornerMax()
    return a.X(), a.Y(), a.Z(), b.X(), b.Y(), b.Z()


def close(a, b):
    if not math.isclose(a, b, abs_tol=0.001, rel_tol=0):
        raise ValueError((a, b))


reader = STEPControl_Reader()
reader.ReadFile(str(Path(sys.argv[1])))
if reader.TransferRoots() != 1:
    raise ValueError("STEP transfer")
solid, = shapes(reader.OneShape(), TopAbs_SOLID)
if not BRepCheck_Analyzer(solid).IsValid():
    raise ValueError("Invalid solid")
for a, b in zip(bounds(solid), (-50, -32, 0, 50, 32, 10), strict=True):
    close(a, b)
props = GProp_GProps()
BRepGProp.VolumeProperties_s(solid, props)
expected = 64000 - 360 * (4 - math.pi) - 2 * 11 * 32 * 5 - 6 * math.pi * 9 * 10
close(props.Mass(), expected)
faces = list(shapes(solid, TopAbs_FACE))
for x in (-42, 31):
    floor = (x, -16, 5, x+11, 16, 5)
    if not any(all(abs(a-b)<0.001 for a,b in zip(bounds(face),floor)) for face in faces):
        raise ValueError(f"Missing mirrored pocket at {x}")
for j in range(6):
    x = 18 * math.cos(j * math.pi / 3)
    y = 18 * math.sin(j * math.pi / 3)
    for face in faces:
        surf = BRepAdaptor_Surface(TopoDS.Face(face))
        if surf.GetType() == GeomAbs_Cylinder:
            c = surf.Cylinder()
            if math.hypot(c.Location().X()-x, c.Location().Y()-y) < 0.001:
                close(c.Radius(), 3)
                close(bounds(face)[2], 0)
                close(bounds(face)[5], 10)
                break
    else:
        raise ValueError(f"Missing hole {j}")
print(f"OK: one solid, 100 x 64 x 10, two pockets, six bores, volume={props.Mass():.8f}")

