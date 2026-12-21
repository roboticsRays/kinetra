"""Check the component package produced by the Windows or Linux executable."""
import csv
import math
import sys
import tempfile
from pathlib import Path
from shutil import copyfile
from OCP.STEPControl import STEPControl_Reader
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.BRepBndLib import BRepBndLib
from OCP.Bnd import Bnd_Box

def close(a, b):
    if not math.isclose(a, b, rel_tol=0, abs_tol=0.001):
        raise ValueError((a, b))

folder = Path(sys.argv[1])
with (folder / 'components.csv').open(encoding='utf-8-sig', newline='') as f:
    rows = list(csv.DictReader(f, delimiter=';'))
if len(rows) != 7:
    raise ValueError(len(rows))
with tempfile.TemporaryDirectory() as work:
    for i, row in enumerate(rows):
        if row["Обозначение"] != ('УЗ.002' if i else 'УЗ.001'):
            raise ValueError(row)
        path = Path(work) / f'part-{i}.step'
        copyfile(folder / row['STEP'], path)
        reader = STEPControl_Reader()
        reader.ReadFile(str(path))
        if reader.TransferRoots() != 1:
            raise ValueError(path)
        sol = TopExp_Explorer(reader.OneShape(), TopAbs_SOLID)
        if not sol.More():
            raise ValueError("No solid")
        solid = sol.Current()
        sol.Next()
        if sol.More() or not BRepCheck_Analyzer(solid).IsValid():
            raise ValueError("Invalid solid")
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(solid, props)
        close(props.Mass(), float(row["Объём мм³"].replace(',', '.')))
        if i:
            close(props.Mass(), math.pi * 2.9**2 * 16)
            a = (i - 1) * math.pi / 3
            x, y = 18 * math.cos(a), 18 * math.sin(a)
            box = Bnd_Box()
            BRepBndLib.AddOptimal_s(solid, box, False, False)
            lo, hi = box.CornerMin(), box.CornerMax()
            limits = (lo.X(), lo.Y(), lo.Z(), hi.X(), hi.Y(), hi.Z())
            for actual, expected in zip(limits, (x-2.9,y-2.9,0,x+2.9,y+2.9,16), strict=True):
                close(actual, expected)
        else:
            close(props.Mass(), 58474.51332235)
print("OK: 7 valid solids, component identifiers, volumes and pin positions match")
