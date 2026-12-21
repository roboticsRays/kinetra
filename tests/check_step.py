from OCP.STEPControl import STEPControl_Reader
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp
from OCP.TopAbs import TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'apps/desktop'))
Path('tmp').mkdir(exist_ok=True)
from geometry import Plate
from step_writer import step

for p in (Plate(),Plate(width=100),Plate(121,41,7,9,13)):
    path = Path('tmp/test.step')
    path.write_text(step(p),encoding="ascii")
    reader = STEPControl_Reader()
    reader.ReadFile(str(path))
    assert reader.TransferRoots()==1
    shape = reader.OneShape()
    check = BRepCheck_Analyzer(shape)
    solids=TopExp_Explorer(shape, TopAbs_SOLID)
    assert solids.More()
    solids.Next()
    assert not solids.More()
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape,props)
    print(check.IsValid(),p.volume,props.Mass())
    assert check.IsValid() and abs(props.Mass()-p.volume)<.001

