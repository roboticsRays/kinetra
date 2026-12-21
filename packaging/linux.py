"""Bundle the same Python source with the pinned Linux x64 interpreter."""
from pathlib import Path
import copy
import hashlib
import io
import tarfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
src = ROOT/'tmp/linux-python.tar.gz'
url = 'https://github.com/astral-sh/python-build-standalone/releases/download/20261211/cpython-3.12.16%2B20261211-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz'
digest = 'cd332a11067f6b347839bc5f88a350b0bc00437a1e1db7629d66e03a7d4fba56'
src.parent.mkdir(exist_ok=True)
if not src.exists():
    urllib.request.urlretrieve(url,src)
if hashlib.sha256(src.read_bytes()).hexdigest()!=digest:
    raise SystemExit('Incorrect runtime digest')

launcher = b"""#!/bin/sh
set -eu
home=$(cd "$(dirname "$0")" && pwd -P)
export TCL_LIBRARY="$home/python/lib/tcl9.0"
export TK_LIBRARY="$home/python/lib/tk9.0"
exec "$home/python/bin/python3.12" -EsB "$home/app/solidarcad.py" "$@"
"""
dest = ROOT/'output/Kinetra-linux-x86_64.tar.gz'
dest.parent.mkdir(exist_ok=True)
with tarfile.open(src) as runtime, tarfile.open(dest,'w:gz',compresslevel=5) as out:
    for old in runtime:
        if '..' in Path(old.name).parts or old.name.split('/')[0]!='python':
            raise ValueError(old.name)
        item = copy.copy(old)
        item.name = 'Kinetra/'+old.name
        if item.islnk():
            item.linkname = 'Kinetra/'+old.linkname
        out.addfile(item,runtime.extractfile(old) if old.isfile() else None)
    def write(name,data,mode=0o644):
        info = tarfile.TarInfo('Kinetra/'+name)
        info.mode,info.size = mode,len(data)
        out.addfile(info,io.BytesIO(data))
    write('Kinetra',launcher,0o755)
    for name in ('geometry.py','step_writer.py','solidarcad.py'):
        write('app/'+name,(ROOT/'apps/desktop'/name).read_bytes())
    for asset in ('kinetra-logo.png', 'kinetra-icon.png'):
        write('app/'+asset,(ROOT/'assets/ui'/asset).read_bytes())
    write('README.txt','Запустите ./Kinetra из каталога распакованного архива. Требуется X11 или XWayland. Проект сохраняется в формате .sldrcad.'.encode())

with tarfile.open(dest) as bundle:
    for name in ('Kinetra','python/bin/python3.12'):
        assert bundle.getmember('Kinetra/'+name).mode & 0o111
    for name in ('python/lib/tcl9.0/init.tcl','python/lib/tk9.0/tk.tcl','app/solidarcad.py'):
        assert bundle.getmember('Kinetra/'+name).size>0
print(dest,dest.stat().st_size)
