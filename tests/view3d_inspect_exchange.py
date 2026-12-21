"""Cross-check history inspection with SolidCraft and the packaged cascade model."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from view3d_cascade_exchange import reference


def verify(package, directory):
    model = json.loads((package / 'view3d-cascade-before.sldrcad').read_bytes())
    reference(directory, model, "native-result")
    script = json.loads((directory / 'native.json').read_bytes())['commands']
    source = directory / 'probe.json'
    result = directory / 'report.json'
    base = model['profiles'][0]
    variables = {v['name']: v['expression'] for v in model['variables']}
    initial = None
    for pos in [5, 3, 2, 0]:
        query = [dict(command='timeline.inspect', params={'feature': k}) for k in range(1, 6)]
        rollback = dict(command='timeline.rollback', params=dict(position=pos))
        source.write_text(json.dumps(dict(commands=script + [rollback] + query)), encoding='utf8')
        subprocess.run(["solidcraft-cli", "run", str(source), "--quiet", "--results", "--json-out",
                        str(result)], check=True)
        data = json.loads(result.read_text('utf-8-sig'))[-5:]
        assert [r['id'] for r in data] == list(range(1, 6))
        assert [r['type'] for r in data] == ['box', 'sketch', 'split', 'sketch', 'split']
        assert all(not r['suppressed'] and not r['error'] and not r['warning'] for r in data)
        assert [r.pop('rolled_back') for r in data] == [i > pos for i in range(1, 6)]
        if initial is None:
            initial = data
        assert data == initial
        params = base['base']['args']
        for field in data[0]['inputs']:
            value = params[field['label'].lower()]
            assert float(variables.get(value, value)) == float(field['expression'])
            assert field['unit'] == 'mm'
        assert len(data[0]['inputs']) == 3
        for n in range(2):
            op = base['details'][n]['kind']['Model']
            native = data[2 + 2 * n]['definition']
            assert native['sketch'] == 2 + 2 * n
            assert op['chain']['id'] == model['sketches'][n]['model_id']
            assert [native['line'], *native['curves']] == op['args']['curves']
            assert native['keep_name_at'] == op['args']['keep_name_at']
            outputs = [p for p in model['profiles'] if p['base']['key'] == 'split_result'
                       and p['base']['args']['source_step'] == base['details'][n]['id']]
            assert len(native['body_names']) == len(outputs) == 2 - n
        print('Inspected five stages at', pos, 'with identical definitions and named inputs')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        verify(Path(sys.argv[1]), Path(work))
