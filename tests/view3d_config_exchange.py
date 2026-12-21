"""Compare actual Preview 5 configuration exports with native SolidCraft activations."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile

import cadquery as cq
from view3d_cutter_exchange import solidcraft


def reference(folder, height):
    commands = [
        ('parameters.add', dict(name='Height3', expression='10', unit='mm')),
        ('solid.box', dict(length=40, width=20, height='Height3', body_name='Block')),
        ('config.configure', dict(params=['Height3'])),
        ('config.row', dict(name='Row', values={'param:Height3': str(height)})),
        ('config.activate', dict(row='Row')),
    ]
    script = folder/'config.json'
    script.write_text(json.dumps(dict(commands=[dict(command=k, params=v) for k,v in commands])), encoding='utf8')
    result = solidcraft(folder, script, 'reference')
    assert len(result) == 1 and abs(result[0] - 800*height) < 1e-4
    return result[0]


def verify(folder, package):
    source = package/'view3d-config.sldrcad'
    initial = source.read_bytes()
    exe = str(package/'SolidarCAD.exe')
    for n, label in [(5,'Низкий'), (10,'Стандарт'), (15,'Высокий')]:
        ref = reference(folder,n)
        target = folder/str(n)
        subprocess.run([exe,'--export-configuration',str(source),label,str(target)],check=True)
        path, = target.glob('*.step')
        body = cq.importers.importStep(str(path)).val()
        assert body.isValid() and len(body.Solids())==1
        assert abs(body.Volume()-ref)<1e-4 and abs(body.BoundingBox().zlen-n)<1e-5
        result, = solidcraft(folder,path,'step')
        assert abs(result-ref)<1e-4
        print(label, ref, body.Volume(), result)
    for reason in ('missing','rule','duplicate','column'):
        v = json.loads(initial)
        config = v['views']['configs']
        if reason == 'rule':
            config['rows'][0]['cells'][0]='21'
        elif reason == 'duplicate':
            config['rows'][1]['id']=config['rows'][0]['id']
        elif reason == 'column':
            config['columns'][0]['param']='Missing'
        bad = folder/'invalid.sldrcad'
        bad.write_text(json.dumps(v),encoding='utf8')
        dest = folder/reason
        label = 'Нет' if reason=='missing' else 'Низкий'
        p = subprocess.run([exe,'--export-configuration',str(bad),label,str(dest)],capture_output=True)
        assert p.returncode and not list(dest.glob('*.step')),reason
        print('Rejected', reason)
    assert source.read_bytes()==initial


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as name:
        verify(Path(name),Path(sys.argv[1]))
