"""Inspect the exported examples/face-demo.sldrcad using Open CASCADE."""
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
for a, b in zip(bounds(solid), (-40, -25, 0, 40, 25, 15), strict=True):
    close(a, b)
props = GProp_GProps()
BRepGProp.VolumeProperties_s(solid, props)
with_pocket = "--pocket" in sys.argv[2:]
close(props.Mass(), 40000 + 365 * math.pi - (2250 if with_pocket else 0))
if with_pocket:
    floor = (-30, -15, 5, -15, 15, 5)
    if not any(all(abs(a-b)<0.001 for a,b in zip(bounds(face),floor))
               for face in shapes(solid, TopAbs_FACE)):
        raise ValueError("Missing pocket floor")
cylinders = set()
for face in shapes(solid, TopAbs_FACE):
    surf = BRepAdaptor_Surface(TopoDS.Face(face))
    if surf.GetType() == GeomAbs_Cylinder:
        cyl = surf.Cylinder()
        close(cyl.Location().X(), 0)
        close(cyl.Location().Y(), 0)
        close(abs(cyl.Axis().Direction().Z()), 1)
        radius = round(cyl.Radius(), 5)
        cylinders.add(radius)
        close(bounds(face)[2], 0 if radius == 3 else 10)
        close(bounds(face)[5], 15)
if cylinders != {3, 10}:
    raise ValueError(cylinders)
print(f"OK: one solid, 80x50x15, boss D20, bore D6, volume={props.Mass():.8f}")

