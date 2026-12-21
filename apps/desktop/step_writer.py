"""STEP AP214, exact planes and paired half-cylinders for Plate."""
import math


def step(p=None, *, features=None):
    rows = []
    def add(expr):
        ref = '#'+str(len(rows)+1)
        rows.append(ref+'='+expr+';')
        return ref

    def numbers(v):
        return '('+','.join(format(x,'.14E') for x in v)+')'

    def point(v):
        return add("CARTESIAN_POINT('',"+numbers(v)+")")

    def direction(v):
        return add("DIRECTION('',"+numbers(v)+")")

    def axis(o,n,x=(1,0,0)):
        return add(f"AXIS2_PLACEMENT_3D('',{point(o)},{direction(n)},{direction(x)})")

    vertices,lines,faces = {},{},[]
    def vertex(v):
        if v not in vertices:
            vertices[v] = add(f"VERTEX_POINT('',{point(v)})")
        return vertices[v]

    def edge(a,b,curve):
        return add(f"EDGE_CURVE('',{vertex(a)},{vertex(b)},{curve},.T.)")

    def oriented(ref,forward=True):
        sense = '.T.' if forward else '.F.'
        return add(f"ORIENTED_EDGE('',*,*,{ref},{sense})")

    def line(a,b):
        if (b,a) in lines:
            return oriented(lines[b,a],False)
        if (a,b) not in lines:
            delta = [y-x for x,y in zip(a,b)]
            unit = [x/math.sqrt(sum(y*y for y in delta)) for x in delta]
            vec = add(f"VECTOR('',{direction(unit)},1.)")
            lines[a,b] = edge(a,b,add(f"LINE('',{point(a)},{vec})"))
        return oriented(lines[a,b])

    def loop(edges,outer=True):
        path = add("EDGE_LOOP('',("+','.join(edges)+"))")
        kind = 'FACE_OUTER_BOUND' if outer else 'FACE_BOUND'
        return add(f"{kind}('',{path},.T.)")

    def poly(pts):
        return loop([line(a,b) for a,b in zip(pts,pts[1:]+pts[:1])])

    def face(bounds,surface,sense='.T.'):
        faces.append(add("ADVANCED_FACE('',("+','.join(bounds)+f"),{surface},{sense})"))

    def plane(o,n,x=(1,0,0)):
        return add(f"PLANE('',{axis(o,n,x)})")

    solids = []
    zaxis = (0,0,1)
    if features is not None:
        from features import normal
        for feature in features:
            if not feature.depth:
                continue
            vertices.clear()
            lines.clear()
            faces.clear()
            for loop_pts in feature.faces():
                pts = list(loop_pts)
                # A concave cap can start at a reflex vertex.
                if len(faces)<2:
                    sign = -1 if not faces else 1
                    n = {'XY':(0,0,sign),'XZ':(0,-sign,0),'YZ':(sign,0,0)}[feature.plane]
                else:
                    n = normal(*pts[:3])
                delta = [b-a for a,b in zip(*pts[:2])]
                ref = [x/math.hypot(*delta) for x in delta]
                face([poly(pts)],plane(pts[0],n,ref))
            shell = add("CLOSED_SHELL('',("+','.join(faces)+"))")
            solids.append(add(f"MANIFOLD_SOLID_BREP('Body',{shell})"))
        if not solids:
            raise ValueError('Сначала выдавите эскиз.')
    else:
        w,h,t,r = p.width,p.height,p.thickness,p.diameter/2
        zaxis = (0,0,1)
        bottom = [(0,0,0),(w,0,0),(w,h,0),(0,h,0)]
        top = [(x,y,t) for x,y,_ in bottom]
        caps = [[poly(bottom[::-1])],[poly(top)]]
        for i,normal in enumerate([(0,-1,0),(1,0,0),(0,1,0),(-1,0,0)]):
            j = (i+1)%4
            face([poly([bottom[i],bottom[j],top[j],top[i]])],plane(bottom[i],normal,zaxis))
    
        for x,y in p.centers:
            arcs,ends = [],[]
            for k,z in enumerate([0,t]):
                circle = add(f"CIRCLE('',{axis((x,y,z),zaxis)},{r:.14E})")
                a,b = (x+r,y,z),(x-r,y,z)
                ends.append([a,b])
                pair = [edge(a,b,circle),edge(b,a,circle)]
                arcs.append(pair)
                caps[k].append(loop([oriented(e,k==0) for e in pair],False))
            cylinder = add(f"CYLINDRICAL_SURFACE('',{axis((x,y,0),zaxis)},{r:.14E})")
            for i in [0,1]:
                j = 1-i
                ring = [oriented(arcs[0][i],False),line(ends[0][i],ends[1][i]),
                        oriented(arcs[1][i]),line(ends[1][j],ends[0][j])]
                face([loop(ring)],cylinder,'.F.')
        face(caps[0],plane(bottom[0],(0,0,-1)))
        face(caps[1],plane(top[0],zaxis))
        shell = add("CLOSED_SHELL('',("+','.join(faces)+"))")
        solid = add(f"MANIFOLD_SOLID_BREP('Panel',{shell})")
        solids.append(solid)
    solid = ','.join(solids)
    length = add("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))")
    angle = add("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))")
    sr = add("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())")
    eps = add(f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),{length},'accuracy','')")
    ctx = add(f"(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({eps})) GLOBAL_UNIT_ASSIGNED_CONTEXT(({length},{angle},{sr})) REPRESENTATION_CONTEXT('','3D'))")
    rep = add(f"ADVANCED_BREP_SHAPE_REPRESENTATION('',({axis((0,0,0),zaxis)},{solid}),{ctx})")
    app = add("APPLICATION_CONTEXT('automotive design')")
    add(f"APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,{app})")
    pc = add(f"PRODUCT_CONTEXT('',{app},'mechanical')")
    product = add(f"PRODUCT('Plate','Plate','',({pc}))")
    fmt = add(f"PRODUCT_DEFINITION_FORMATION('','',{product})")
    dc = add(f"PRODUCT_DEFINITION_CONTEXT('part definition',{app},'design')")
    definition = add(f"PRODUCT_DEFINITION('design','',{fmt},{dc})")
    shape = add(f"PRODUCT_DEFINITION_SHAPE('','',{definition})")
    add(f"SHAPE_DEFINITION_REPRESENTATION({shape},{rep})")
    return """ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Plate'),'2;1');
FILE_NAME('Plate.step','2026-12-15T00:00:00',(''),(''),'Kinetra','Kinetra','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
""" + '\n'.join(rows) + '\nENDSEC;\nEND-ISO-10303-21;\n'


