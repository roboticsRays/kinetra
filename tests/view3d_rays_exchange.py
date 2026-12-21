"""Cross-check world rays, plane bounds and Look At against installed SolidCraft."""
import json
import math
import sys
import tempfile
from pathlib import Path

import cadquery as cq
import subprocess
def native(ops,ok=True):
    script=dict(commands=[dict(command=k,params=p) for k,p in ops])
    proc=subprocess.run(["solidcraft-cli","run","-","--results","--quiet"],input=json.dumps(script),capture_output=True,encoding="utf-8")
    if not ok:
        assert proc.returncode,proc.stdout
        return
    assert proc.returncode==0,proc.stderr
    return json.loads(proc.stdout)

def verify_navigation():
    camera = dict(target=[0, 0, 0], distance=200, yaw=0, pitch=0, roll=0)
    # Same reference cases as native_turns_match_cli_and_preserve_local_axes.
    cases = [
        (dict(action="right", degrees=45), (-math.pi/4, 0, 0)),
        (dict(action="clockwise"), (0, 0, math.pi/2)),
        (dict(direction=[1, -1, 1]), (-math.pi/4, math.asin(1/math.sqrt(3)), 0)),
    ]
    replies = native([("view.navigate", dict(camera=camera, **p)) for p, _ in cases])
    assert len(replies) == len(cases)
    for result, (_, expected) in zip(replies, cases):
        actual = tuple(result["camera"][k] for k in ("yaw", "pitch", "roll"))
        assert all(abs(a - b) < 1e-8 for a, b in zip(actual, expected)), actual
    for direction in ([0, 0, 0], [1, 2, 3]):
        native([("view.navigate", dict(camera=camera, direction=direction))], ok=False)
    print("SolidCraft navigation angles and invalid directions verified")


def verify(package):
    verify_navigation()
    # Exact rays have no pixel radius. A location just inside a face should
    # not inherit its neighbour's edge or vertex in the native API.
    boundary = [(0, 0), (0, 10), (-0.001, 10), (0.001, 10), (40, 20)]
    hits = native([
        ("solid.box", dict(body_name="B", length=40, width=20, height=10)),
        ("view.pick", dict(rays=[dict(origin=[x, y, 30], dir=[0, 0, -1])
                                 for x, y in boundary])),
    ])[-1]["hits"]
    assert hits[2] is None
    assert hits[0]["vertex"]["index"] != hits[4]["vertex"]["index"]
    assert isinstance(hits[1]["edge"]["index"], int)
    assert "edge" not in hits[3] and "vertex" not in hits[3]
    for (x, y), hit in zip(boundary, hits):
        if x >= 0:
            assert hit["point"] == [x, y, 10] and hit["depth"] == 20
    print("SolidCraft: corner, rim and +/- 0.001 mm verified")
    source = package / "view3d-rays.sldrcad"
    doc = json.loads(source.read_text("utf-8-sig"))
    bases = [("solid."+b["base"]["key"], dict(**b["base"]["args"],body_name=f"B{b['model_id']}"))
             for b in doc["profiles"]]
    rays = [dict(origin=[x,10,50],dir=[0,0,-2]) for x in (10,41)]
    tangent = [dict(origin=[x,-10,45],dir=[0,1,0]) for x in (24.999,25,25.001)]
    replies = native(bases+[
        ("view.pick",dict(rays=rays,all=True)),
        ("view.pick",dict(rays=rays,bodies=["B1"])),
        ("view.pick",dict(rays=rays,bodies=[])),
        ("view.pick",dict(rays=tangent,all=True)),
        ("select.set",dict(items=[dict(type="face",body="B2",point=[10,10,30])])),
        ("view.normal_to",{}), ("view.normal_to",{}),
        ("construct.plane.at_angle",dict(base="XY",axis="X",angle=45,name="Tilt")),
        ("view.plane_size",dict(plane="Tilt",extent=[-32,-9,55,27])),
        ("view.plane_size",dict(plane="Tilt",extent=None)),
    ])[len(bases):]
    first, miss = replies[0]["hits"]
    assert not miss and [h["body"] for h in first]==["B2","B1"]
    assert [h["depth"] for h in first]==[20,40]
    assert replies[1]["hits"][0]["body"]=="B1" and replies[1]["hits"][1] is None
    assert replies[2]["hits"]==[None,None]
    inside, rim, outside = replies[3]["hits"]
    assert len(inside)==len(rim)==1 and not outside
    assert math.isclose(inside[0]["depth"],20-math.sqrt(25-4.999**2),abs_tol=1e-8)
    assert math.isclose(rim[0]["depth"],20) and rim[0]["body"]=="B3"
    front, back = [r["camera"] for r in replies[5:7]]
    for key in ("target","fov","distance"):
        assert front[key]==back[key]
    assert front["target"]==[10,10,30] and front["pitch"]>1.57 and back["pitch"]<-1.57
    assert replies[-2]["extent"]==[-32,-9,55,27] and replies[-1]["extent"] is None
    for bad in ([], rays*513, [dict(origin=[0,0,0],dir=[0,0,0])]):
        native(bases+[("view.pick",dict(rays=bad))],ok=False)
    native(bases+[("view.pick",dict(rays=rays,bodies=["Unknown"]))],ok=False)
    # SolidCraft 0.63 resolves the original face. Engines with section
    # picking return the cap instead. Keep the two contracts distinct.
    section = native([
        ("solid.box", dict(body_name="Block", length=40, width=20, height=10)),
        ("inspect.section", dict(plane=dict(origin=[0,0,5], normal=[0,0,1]))),
        ("view.pick", dict(rays=[rays[0]])),
    ])[-1]["hits"][0]
    if section.get("section_cap"):
        assert section["face"] is None and section["depth"] == 45 and section["point"][2] == 5
    else:
        assert section["face"] is not None and section["depth"] == 40 and section["point"][2] == 10
    print("Rays: native section result", section["point"], "cap", bool(section.get("section_cap")))
    with tempfile.TemporaryDirectory() as d:
        dest=Path(d)/"parts"
        subprocess.run([str(package/"SolidarCAD.exe"),"--export-components",str(source),str(dest)],
                       check=True,stdout=subprocess.DEVNULL)
        shapes=[cq.importers.importStep(str(p)).val() for p in sorted(dest.glob("*.step"))]
        assert len(shapes)==3 and all(s.isValid() for s in shapes)
        for shape,z,v in zip(shapes,[0,20,35],[8000,8000,500*math.pi]):
            assert math.isclose(shape.Volume(),v,abs_tol=1e-5)
            assert math.isclose(shape.BoundingBox().zmin,z,abs_tol=1e-5)
        for hit,shape in zip(first,shapes[1::-1]):
            assert math.isclose(shape.BoundingBox().zmax,hit["point"][2],abs_tol=1e-5)
        assert math.isclose(shapes[2].BoundingBox().xmax,rim[0]["point"][0],abs_tol=1e-5)
    print("Rays: native hits and STEP surfaces", [h["body"] for h in first], rim[0]["point"])


if __name__=="__main__":
    verify(Path(sys.argv[1]).resolve())

