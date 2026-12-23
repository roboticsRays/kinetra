"""Build a one-paste Timeweb setup from a locally verified release and GitHub JSON."""
import argparse
import base64
import hashlib
import html
import json
from pathlib import Path
import textwrap
import zlib

import sync

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "output"


def build(entries, out=OUT):
    _, _, release, sides = sync.newest(entries)
    root = out / ("Kinetra-site-" + release["tag_name"][1:])
    before = {}
    for a in release["assets"] + sides:
        sync.verify(root / a["name"], a)
        before[a["name"]] = a["digest"][7:]
    values, sums = sync.fields(release)
    template = (HERE / "index.html").read_text("utf-8")
    page = sync.render(template, values)
    for name, content in [("index.html", page), ("SHA256SUMS.txt", sums)]:
        sync.require(content == (root / name).read_bytes(), "Local website mismatch")
        before[name] = hashlib.sha256(content).hexdigest()
    reverse = page.decode()
    ordered = sorted(values.items(), key=lambda item: -len(item[1]))
    for key, value in ordered:
        reverse = reverse.replace(value, "{{" + key + "}}")
    sync.require(reverse == template, "Cannot recover the deployed template")
    seed = dict(release, assets=release["assets"] + sides)
    bundle = dict(code=(HERE / "sync.py").read_text("utf-8"), fields=dict(ordered),
                  seed=seed, before=before, template_hash=hashlib.sha256(template.encode()).hexdigest())
    payload = zlib.compress(json.dumps(bundle).encode(), 9)
    code = (HERE / "install_sync.py").read_text("utf-8")
    code = code.replace("@PAYLOAD@", "\n" + textwrap.fill(base64.b64encode(payload).decode(), 112) + "\n")
    code = code.replace("@HASH@", hashlib.sha256(payload).hexdigest())
    compile(code, "<install_sync>", "exec")
    paste = "python3 -I - <<'KINETRA_SYNC'\n" + code.rstrip() + "\nKINETRA_SYNC"
    (out / "Kinetra-Sync-Timeweb.txt").write_bytes(paste.encode())
    setup = (HERE / "setup.html").read_text("utf-8").replace("{{command}}", html.escape(paste, quote=False))
    (out / "Kinetra-Sync-Timeweb.html").write_bytes(setup.encode())
    print("Paste length", len(paste), "bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("releases", type=Path, help="Local copy of GitHub releases API response")
    build(json.loads(parser.parse_args().releases.read_text("utf-8-sig")))
