"""Independent analytic plate and triangle export, all lengths in mm."""
import json
import math
import struct
from dataclasses import dataclass, asdict


@dataclass(frozen=True)
class Plate:
    width: float = 80
    height: float = 50
    thickness: float = 4
    diameter: float = 6
    inset: float = 10

    def __post_init__(self):
        if not all(type(v) in (float, int) and .1 <= v <= 2000 for v in asdict(self).values()):
            raise ValueError('Размеры должны быть от 0,1 до 2000 мм.')
        if min(self.distance, self.height, 2*self.inset) <= self.diameter:
            raise ValueError('Отверстия пересекаются или выходят за границу детали.')

    @property
    def distance(self):
        return self.width - 2*self.inset

    @property
    def volume(self):
        return (self.width*self.height - math.pi*self.diameter**2/2)*self.thickness

    @property
    def centers(self):
        return [(x, self.height/2) for x in (self.inset, self.width-self.inset)]

    def dump(self):
        return json.dumps(dict(format='solidarcad.plate/1', mm=asdict(self)), indent=2)

    @classmethod
    def load(cls, data):
        obj = json.loads(data)
        if not isinstance(obj, dict) or obj.get('format') != 'solidarcad.plate/1' or not isinstance(obj.get('mm'), dict) or set(obj['mm']) != set(cls.__annotations__):
            raise ValueError('Неизвестный формат проекта.')
        return cls(**obj['mm'])

    def rings(self, count=128):
        r = self.diameter/2
        for x,y in self.centers:
            yield [(x+r*math.cos(math.tau*i/count), y+r*math.sin(math.tau*i/count))
                   for i in range(count)]

    def triangles(self):
        # Split along the midplane. Each half has four fans joined along
        # cardinal rays from the hole. Share the midplane edges exactly.
        w,h,t = self.width,self.height,self.thickness
        def caps(a,b,c):
            yield ((*a,t),(*b,t),(*c,t))
            yield ((*a,0),(*c,0),(*b,0))

        def wall(a,b):
            yield ((*a,0),(*b,0),(*b,t))
            yield ((*a,0),(*b,t),(*a,t))

        for half,ring in enumerate(self.rings()):
            l,r = half*w/2,(half+1)*w/2
            corners = [(r,h),(l,h),(l,0),(r,0)]
            quarter = len(ring)//4
            for j,corner in enumerate(corners):
                start = j*quarter
                for i in range(start,start+quarter):
                    a,b = ring[i],ring[(i+1)%len(ring)]
                    yield from caps(corner,b,a)
                    yield from wall(b,a)
                prev = corners[j-1]
                yield from caps(prev,corner,ring[start])
                if not (prev[0] == corner[0] == w/2):
                    yield from wall(prev,corner)

    def stl(self):
        data = bytearray(84)
        count = 0
        for a,b,c in self.triangles():
            u,v = [[y-x for x,y in zip(a,p)] for p in (b,c)]
            n = [u[i-2]*v[i-1]-u[i-1]*v[i-2] for i in range(3)]
            length = math.sqrt(sum(x*x for x in n))
            data.extend(struct.pack('<12fH', *(x/length for x in n), *a,*b,*c,0))
            count += 1
        struct.pack_into('<I',data,80,count)
        return data
