"""Immutable sketches with one optional, signed extrusion per profile."""
import json
import math
import struct
from dataclasses import dataclass, asdict

PLANES = {'XY': '+Z', 'XZ': '−Y', 'YZ': '+X'}
EPS = 1e-8


def world(plane, uv, z):
    u,v = uv
    return {'XY': (u,v,z), 'XZ': (u,-z,v), 'YZ': (z,u,v)}[plane]


def pairs(points):
    return zip(points, points[1:]+points[:1])


def orient(a,b,c):
    return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])


def intersects(a,b,c,d):
    for k in (0,1):
        if max(a[k],b[k]) < min(c[k],d[k])-EPS or max(c[k],d[k]) < min(a[k],b[k])-EPS:
            return False
    def opposite(x,y):
        return min(x,y)<=EPS and max(x,y)>=-EPS
    return opposite(orient(a,b,c),orient(a,b,d)) and opposite(orient(c,d,a),orient(c,d,b))


def signed_area(points):
    return sum(a[0]*b[1]-b[0]*a[1] for a,b in pairs(points))/2


def triangulate(points):
    # Clip only convex ears whose closed triangle contains no other vertex.
    ids = list(range(len(points)))
    while len(ids)>3:
        for i,b in enumerate(ids):
            a,c = ids[i-1],ids[(i+1)%len(ids)]
            if orient(points[a],points[b],points[c])<=EPS:
                continue
            if any(all(orient(points[j],points[k],points[q])>=-EPS
                       for j,k in ((a,b),(b,c),(c,a)))
                   for q in ids if q not in (a,b,c)):
                continue
            yield a,b,c
            ids.pop(i)
            break
        else:
            raise ValueError('Не удалось разбить контур. Проверьте вершины.')
    yield tuple(ids)


def valid_number(x):
    return type(x) in (int,float) and -10000<=x<=10000


@dataclass(frozen=True)
class Feature:
    plane: str
    points: tuple
    depth: float = 0
    offset: float = 0

    def __post_init__(self):
        if self.plane not in PLANES or not all(map(valid_number,(self.depth,self.offset))):
            raise ValueError('Проверьте плоскость и размеры в пределах ±10 000 мм.')
        if self.depth and abs(self.depth)<.01:
            raise ValueError('Минимальная глубина 0,01 мм.')
        pts=self.points
        if not 3<=len(pts)<=256:
            raise ValueError('Нужно от 3 до 256 вершин.')
        if not all(len(v)==2 and all(map(valid_number,v)) for v in pts):
            raise ValueError('Недопустимые координаты.')
        for i,(a,b) in enumerate(pairs(pts)):
            if math.dist(a,b)<.001:
                raise ValueError('Слишком короткий отрезок или повтор вершины.')
            if abs(orient(pts[i-1],a,b))<=EPS:
                raise ValueError('Удалите лишнюю вершину на прямой.')
            for j,(c,d) in enumerate(pairs(pts)):
                if j>i+1 and (i,j)!=(0,len(pts)-1) and intersects(a,b,c,d):
                    raise ValueError('Контур пересекает сам себя.')
        if self.area<.0001:
            raise ValueError('Недостаточная площадь профиля.')

    @property
    def area(self):
        return abs(signed_area(self.points))

    @property
    def volume(self):
        return self.area*abs(self.depth)

    def loops(self):
        pts=self.points if signed_area(self.points)>0 else self.points[::-1]
        return tuple(tuple(world(self.plane,p,z) for p in pts)
                     for z in sorted((self.offset,self.offset+self.depth)))

    def faces(self):
        if not self.depth:
            return
        lo,hi=self.loops()
        yield lo[::-1]
        yield hi
        for (a,b),(c,d) in zip(pairs(lo),pairs(hi)):
            yield a,b,d,c

    def triangles(self):
        if not self.depth:
            return
        lo,hi=self.loops()
        pts=self.points if signed_area(self.points)>0 else self.points[::-1]
        for a,b,c in triangulate(pts):
            yield lo[c],lo[b],lo[a]
            yield hi[a],hi[b],hi[c]
        for (a,b),(c,d) in zip(pairs(lo),pairs(hi)):
            yield a,b,d
            yield a,d,c


def normal(a,b,c):
    u,v=[[y-x for x,y in zip(a,p)] for p in (b,c)]
    n=[u[i-2]*v[i-1]-u[i-1]*v[i-2] for i in range(3)]
    length=math.hypot(*n)
    return tuple(x/length for x in n)


def stl(features):
    data=bytearray(84)
    for f in features:
        for a,b,c in f.triangles():
            data.extend(struct.pack('<12fH',*normal(a,b,c),*a,*b,*c,0))
    if len(data)==84:
        raise ValueError('Сначала выдавите эскиз.')
    struct.pack_into('<I',data,80,(len(data)-84)//50)
    return data


def dump(features):
    return json.dumps({'format':'solidarcad.workspace/1','features':[asdict(f) for f in features]},indent=2)


def load(text):
    obj=json.loads(text)
    if not isinstance(obj,dict) or obj.get('format')!='solidarcad.workspace/1':
        raise ValueError('Неизвестный формат модели.')
    items=obj.get('features')
    if not isinstance(items,list) or len(items)>100:
        raise ValueError('Допустимо до 100 эскизов.')
    return tuple(Feature(i['plane'],tuple(map(tuple,i['points'])),i['depth'],i['offset']) for i in items)

