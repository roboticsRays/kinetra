"""Height changes of a box after a round trip through a saved Preview 5 file."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import cadquery as cq
from view3d_cutter_exchange import solidcraft


def verify(package, directory):
    doc=json.loads((package/'view3d-params.sldrcad').read_text(encoding="utf-8-sig"))
    assert doc['variables'][0]['favorite']
    for n in [5, 10, 15, 0]:
        doc['variables'][0]['expression']=str(n)
        dest=directory/str(n)
        source=directory/'sample.sldrcad'
        source.write_text(json.dumps(doc), encoding='utf8')
        trial=subprocess.run([str(package/'SolidarCAD.exe'), '--export-components', str(source), str(dest)],
                             capture_output=True)
        if not n:
            assert trial.returncode != 0 and not list(dest.glob('*.step'))
            print('Invalid height rejected')
            continue
        trial.check_returncode()
        files=list(dest.glob('*.step'))
        assert len(files)==1
        path=files[0]
        body=cq.importers.importStep(str(path)).val()
        assert body.isValid() and len(body.Solids())==1
        assert abs(body.Volume()-800*n)<1e-4 and abs(body.BoundingBox().zlen-n)<1e-5
        ref=solidcraft(directory,path,'reference')
        assert len(ref)==1 and abs(ref[0]-body.Volume())<1e-4
        print(n, body.Volume(), ref[0])


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as name:
        verify(Path(sys.argv[1]),Path(name))

