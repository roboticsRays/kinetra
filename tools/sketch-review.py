"""Compare separate SolidCraft CLI examples, without modifying manual results.

Run from the repository root with a fresh SOLIDARCAD_CASE_DIR collected by
the release desktop tests. Pass its path as the only argument.
"""
import json
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1])
directory = root / 'cmd'
def read(path):
    return json.loads(path.read_text(encoding="utf-8"))

def case(key, args, *ops):
    return dict(book={"ops":ops}, key=key, args=args, variables=[])

line = ['line', dict(points=[[2, 1], [9, 1]])]
circle = ['circle.center', dict(center=[13, 8], radius=3)]
xyz = ['options',dict(sketch_3d=True)]
p = [[2,3,1],[9,9,4],[12,14,9],[26,22,10]]
add = [
    case("arc3d",dict(start=p[0],through=p[1],end=p[2]),xyz),
    case("spline3d",dict(points=p),xyz),
    case("brush_3d",dict(points=p,diameter=2,color=[33,100,170]),xyz),
    case("constraint.midpoint",dict(a="tip",b="l1"),line,["point",dict(id="tip",point=[3,5])]),
    case("constraint.concentric",dict(a="c1",b="c2"),circle,["circle.center",dict(center=[16,12],radius=6)]),
    case("constraint.tangent",dict(a="l1",b="c1"),line,circle),
    case("copy",dict(entities=["l1"]),line),
    case("cut",dict(entities=["l1"]),line),
    case("chain",dict(curve="l1"),["line",dict(points=[[2,3],[20,5],[14,12]])]),
    case("snap",dict(at=[2.1,1.1],radius=1),line),
    case("drawing_bounds",dict(text='<svg width="50mm" height="30mm" viewBox="0 0 50 30"><path d="M3 4 L30 8"/></svg>',format="svg")),
    case("auto_project",dict(value=True)),
    *[case(k,{},line,circle) for k in ("inspect","loose_ends","solve","glyphs","export_dxf","export_svg")]
]
ref = read(directory / "link_visibility.json")
ref.update(key="references",args={})
add.append(ref)
examples = {f"cmd/{x['key']}":x for x in add}
for path in root.glob('*/*.json'):
    if path.parent.name in ('cmd','2','3'):
        examples.setdefault(path.relative_to(root).with_suffix('').as_posix(),read(path))

def run_cli(t):
    b = t['book']
    cs = []
    def step(k,v):
        cs.append(dict(command=k if k.startswith(('solid.', 'parameters.')) else 'sketch.'+k,params=v))
    if b.get('reference'):
        # Match the source block from audit/cases/spatial.rs
        z = 5 if t["key"] == 'project_to_surface' else -5
        step("solid.box", dict(name="Base",length=40,width=20,height=10,center=[20,10,z+5]))
        cs.append(dict(command="body.rename",params=dict(bodies=["Body1"],name="Base")))
    if b.get('source_ops'):
        node = b.get('source_mount')
        plane = ['XY','XZ','YZ'][b.get('source_plane',0)]
        if node:
            plane = dict(origin=node[3],x_dir=node[0],y_dir=node[1])
        step('create',dict(plane=plane,name='Source'))
        for k,v in b['source_ops']:
            step(k,v)
        step('finish',{})
    if t['key'] == 'paste':
        step('create',dict(plane='XY',name='Clipboard'))
        step('line',dict(points=t['clipboard'][0]['points']))
        step('copy',dict(entities=['l1']))
        step('finish',{})
    step('create',dict(plane="XY",name='Sketch'))
    for k,v in b['ops']:
        step(k,v)
    step(t['key'],t['args'])
    step('inspect',{})
    output = run_commands(cs)
    return dict(reply=output[-2], sketch=output[-1])

def run_commands(cs):
    result = subprocess.run(['solidcraft-cli','run','-','--quiet','--results'],input=json.dumps({'commands':cs}).encode(),capture_output=True,timeout=25)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors='replace')[-350:])
    return json.loads(result.stdout)

lifecycle={'create','cancel','edit','redefine','finish','finish_auto_constrain','create3d'}
all_names = set(read(Path("tests/solidcraft-sketch-commands.json")))
got={'sketch.'+k[4:] for k in examples if k.startswith("cmd/")}
assert all_names - got == {'sketch.'+k for k in lifecycle}, (all_names-got,got-all_names)
assert len(examples)==222
cases = []
for k in sorted(examples):
    v = examples[k]
    v["test"]=k
    cases.append(v)
(root/'inputs.json').write_text(json.dumps(cases,ensure_ascii=False),encoding='utf-8')
refs = {}
errors = {}
for v in cases:
    try:
        name = v["test"]
        result = run_cli(v)
        sketch = result["sketch"]
        if sketch["status"] != "solved" or sketch["failing"]:
            raise ValueError(f"Unsolved: {sketch['failing']}")
        group, kind = name.split("/", 1)
        if group in ("2", "3"):
            constraints = sketch["constraints" if group == "2" else "wire_constraints"]
            if not any(c["type"] == kind for c in constraints):
                raise ValueError(f"Missing constraint {kind}")
        refs[name] = result
    except (ValueError, subprocess.TimeoutExpired) as e:
        errors[name] = str(e)
        print(name, errors[name][:260], flush=True)
(root/'errors.json').write_text(json.dumps(errors,ensure_ascii=False,indent=2),encoding='utf-8')
(root/'solidcraft.json').write_text(json.dumps(refs,ensure_ascii=False),encoding='utf-8')
print(len(refs), 'SolidCraft references')
steps = [('create',dict(plane='XY',name='Datum')),line,('finish',{}),
         ('edit',dict(sketch='Datum')),circle,('cancel',{}),
         ('redefine',dict(sketch='Datum',plane='XZ')),('edit',dict(sketch='Datum')),
         ('inspect',{}),('finish_auto_constrain',{}),('create3d',dict(name='Route')),
         ('line3d',dict(points=p[:2])),('inspect',{}),('finish',{})]
session = run_commands([dict(command='sketch.'+k,params=args) for k,args in steps])
assert len(session[8]['curves'])==1 and len(session[-2]['wires'])==1
(root/'session.json').write_text(json.dumps(session,ensure_ascii=False),encoding='utf-8')
print('Checked session commands:', len(lifecycle))
known_differences = {
    '3/perpendicular_to_plane', '3/point_on_curve',
    '3/tangent_curve', '3/tangent_to_plane',
}
if set(errors) - known_differences:
    raise SystemExit('Unexpected differences in SolidCraft results. See errors.json')
