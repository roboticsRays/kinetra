"""Independent inspection of existing SolidCore exports, no geometry generation."""
import math
import sys
from pathlib import Path
from OCP.STEPControl import STEPControl_Reader
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepBndLib import BRepBndLib
from OCP.Bnd import Bnd_Box
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS
from OCP.GeomAbs import GeomAbs_Cylinder


def entities(shape, kind):
    it = TopExp_Explorer(shape, kind)
    while it.More():
        yield it.Current()
        it.Next()


def bounds(shape):
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box, False, False)
    lo, hi = box.CornerMin(), box.CornerMax()
    return lo.X(), lo.Y(), lo.Z(), hi.X(), hi.Y(), hi.Z()


def check(actual, expected):
    if not math.isclose(actual, expected, abs_tol=0.001, rel_tol=0):
        raise ValueError((actual, expected))


def verify(path, width):
    reader = STEPControl_Reader()
    reader.ReadFile(str(path))
    if reader.TransferRoots() != 1:
        raise ValueError(path)
    shape = reader.OneShape()
    if not BRepCheck_Analyzer(shape).IsValid():
        raise ValueError("invalid shape")
    solid, = entities(shape, TopAbs_SOLID)
    for a, b in zip(bounds(solid), (0, 0, 0, width, 50, 4), strict=True):
        check(a, b)
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, props)
    check(props.Mass(), (width * 50 - 18 * math.pi) * 4)
    axes = set()
    for face in entities(solid, TopAbs_FACE):
        surface = BRepAdaptor_Surface(TopoDS.Face(face))
        if surface.GetType() == GeomAbs_Cylinder:
            cylinder = surface.Cylinder()
            check(cylinder.Radius(), 3)
            check(abs(cylinder.Axis().Direction().Z()), 1)
            check(cylinder.Location().Y(), 25)
            check(bounds(face)[2], 0)
            check(bounds(face)[5], 4)
            axes.add(round(cylinder.Location().X(), 7))
    left, right = sorted(axes)
    check(left, 10)
    check(right, width - 10)
    print(f"{path}: valid solid, {width}x50x4 mm, 2 x D6, pitch={right-left}, volume={props.Mass():.9f}")


for w in (80, 100):
    verify(Path(sys.argv[1]) / f"plate-{w}.step", w)
