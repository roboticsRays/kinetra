"""Verify the shipped matrix, example and hashes both on disk and in the ZIP."""
from pathlib import Path
from hashlib import sha256
from zipfile import ZipFile
from collections import Counter
import csv
import re
import sys

root = Path(__file__).resolve().parents[1]
dest = Path(sys.argv[1]).resolve(strict=True)
archive = Path(str(dest) + '.zip')
names = ['view3d-audit.md', 'view3d-matrix.md', 'solidcraft-063-commands.csv']
for name in names:
    assert (dest/name).read_bytes() == (root/'docs'/name).read_bytes(), name
assert (dest/'view3d.sldrcad').read_bytes() == (root/'examples/view3d.sldrcad').read_bytes()
match = re.search(r'view3d-(?:ui-)?r(\d+)(?:-|$)', dest.name)
revision = int(match[1]) if match else (71 if (dest / "turn.sldrcad").is_file() else 0)
if revision >= 19:
    assert (dest/'view3d-repair.step').read_bytes() == (root/'examples/view3d-repair.step').read_bytes()
for since, fixtures in [
    (50, ['nested']),
    (41, ['folders', 'folders-moved', 'folders-lifted']),
    (40, ['delete-23','delete-45','delete-2345','delete-3']),
    (37, ['cascade-before', 'cascade-after', 'datum-marker']),
    (36, ['split-marker']),
    (34, ['marker-result']),
    (32, ['mates-result']),
    (27, ['patches-result']),
    (26, ['patches']),
    (25, ['rays']),
    (20, ['cells-result', 'motion-result', 'fingers-result', 'tabs-result', 'beads-result']),
    (19, ['cells', 'fingers', 'tabs', 'beads', 'bolts']),
    (17, ['motion']),
    (16, ['pipe-result', 'sweep-result', 'loft-result']),
    (15, ['sections']),
    (14, ['config']),
    (13, ['support', 'multi-result']),
    (11, ['multi']),
    (10, ['params', 'chain-result']),
    (9, ['chain']),
    (8, ['sequence', 'cut']),
]:
    for fixture in fixtures:
        name = f'view3d-{fixture}.sldrcad'
        if revision >= since or (dest/name).is_file():
            assert (dest/name).read_bytes() == (root/'examples'/name).read_bytes(), name
if revision >= 8 or (dest/'view3d-sequence.sldrcad').is_file():
    assert len(list((dest/'SequenceSTEP').glob('*.step'))) == 2
    assert '7214' in (dest/'SequenceSTEP/components.csv').read_text(encoding='utf-8-sig')
if (dest/'view3d-tools.sldrcad').is_file():
    assert (dest/'view3d-tools.sldrcad').read_bytes() == (root/'examples/view3d-tools.sldrcad').read_bytes()
    assert (dest/'ToolsSTEP/part-002.step').is_file()
if (dest/'view3d-history.sldrcad').is_file():
    assert (dest/'view3d-history.sldrcad').read_bytes() == (root/'examples/view3d-history.sldrcad').read_bytes()
    assert '46115' in (dest/'RollbackSTEP/components.csv').read_text(encoding='utf-8-sig')
with (dest/names[2]).open(encoding='utf-8-sig', newline='') as f:
    ids = {r['id'] for r in csv.DictReader(f)}
matrix = (dest/names[1]).read_text(encoding='utf8')
rows = re.findall(r'^\| `([^`]+)` \| [^|]+ \| (Есть|Часть|Открыто) \|', matrix, re.MULTILINE)
assert len(rows) == len(dict(rows)) == 298
assert set(dict(rows)) <= ids
view = {k for k in ids if k.startswith('view.')}
assert len(view) == 62 and view <= set(dict(rows))
print('All', Counter(v for k, v in rows))
print('View', Counter(v for k, v in rows if k in view))

def digest(reader):
    h = sha256()
    for buf in iter(lambda: reader.read(1024*1024), b''):
        h.update(buf)
    return h.hexdigest().upper()

with ZipFile(archive) as z:
    files = {name.replace('\\', '/').removeprefix(dest.name+'/'):name
             for name in z.namelist() if not name.endswith('/')}
    assert len(files) == len([n for n in z.namelist() if not n.endswith('/')])
    sums = (dest/'SHA256SUMS.txt').read_bytes()
    assert z.read(files.pop('SHA256SUMS.txt')) == sums
    for line in sums.decode('utf-8-sig').splitlines():
        expected, name = line.split('  ', 1)
        name = name.replace('\\', '/')
        assert (dest/name).resolve().is_relative_to(dest)
        with (dest/name).open('rb') as f:
            assert digest(f) == expected.upper(), name
        with z.open(files.pop(name)) as f:
            assert digest(f) == expected.upper(), name
        if name == 'Kinetra.exe':
            print('EXE', expected)
    assert not files, files
    print('Manifest OK', len(sums.splitlines()))
with archive.open('rb') as f:
    print('ZIP', digest(f))

