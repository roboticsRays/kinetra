"""Build a self-contained download site from the distribution selected by the launcher."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "output" / "Kinetra-site"
SCREENS = {
    "model.png": "Kinetra-desktop/00-3D-100.png",
    "sketch.png": "Kinetra-desktop/flange-100.png",
    "drawing.png": "Kinetra-desktop/workspace-drawing-100.png",
    "arduino.png": "Kinetra-desktop/serial-sg90-100.png",
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify(z, name):
    """Check CRC and every SHA-256 inside the original ZIP without extracting executables."""
    prefix = name + "/"
    names = z.namelist()
    check(len(set(names)) == len(names), "Duplicate ZIP entries")
    for entry in names:
        check(entry.startswith(prefix) and ".." not in entry and "\\" not in entry, entry)
    manifest = z.read(prefix + "SHA256SUMS.txt").decode("utf-8-sig")
    listed = set()
    for line in manifest.splitlines():
        sha, filename = line.split("  ", 1)
        filename = prefix + filename.replace("\\", "/")
        check(filename not in listed, "Duplicate file in SHA256SUMS")
        listed.add(filename)
        with z.open(filename) as f:
            check(hashlib.file_digest(f, "sha256").hexdigest() == sha.lower(), filename)
    check(listed == {n for n in names if not n.endswith("/")} - {prefix + "SHA256SUMS.txt"},
          "Missing or unexpected file in ZIP")
    for required in ("Kinetra.exe", "Sketch.cmd", "3D.cmd", "ESKD.cmd", "Uno.cmd",
                     "Робот/project.sldrproj", "Манипулятор.sldrcad", "SerialSG90/SerialSG90.ino",
                     "licenses/dependencies.csv", "flange.pdf", "flange.sldrcad"):
        check(prefix + required in listed, "Missing " + required)
    with z.open(prefix + "Kinetra.exe") as exe:
        check(exe.read(2) == b"MZ", "Invalid DOS header")
        exe.seek(60)
        exe.seek(int.from_bytes(exe.read(4), "little"))
        check(exe.read(6) == b"PE\x00\x00\x64\x86", "Expected a Windows x64 binary")
    print(f"Verified {len(listed)} entries, including the x64 executable")


def build(pack):
    launcher = (ROOT / "Кинетра.cmd").read_text(encoding="utf-8-sig")
    name = re.search(r'output\\(Kinetra-[\w.-]+)\\Kinetra\.exe', launcher)[1]
    version = re.fullmatch(r'Kinetra-([\w.-]+)-win64(?:-.*)?', name)[1]
    source = ROOT / "output" / (name + ".zip")
    check(source.name in (ROOT / "README.md").read_text(encoding="utf-8").splitlines()[2],
          "Launcher and README point to different distributions")
    filename = f"Kinetra-{version}-win64.zip"
    with source.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    print(source.name, digest)
    files = {}
    with zipfile.ZipFile(source) as z:
        verify(z, name)
        for src, dst in (("flange.sldrcad", "flange.sldrcad"), ("flange.pdf", "flange.pdf"),
                         ("licenses/OpenGost-LICENSE.txt", "OpenGost-LICENSE.txt")):
            files[dst] = z.read(name + "/" + src)
        check(files["flange.pdf"].startswith(b"%PDF-"), "Missing drawing")
        check(json.loads(files["flange.sldrcad"]) == json.loads((ROOT / "examples/flange.sldrcad").read_bytes()),
              "Flange geometry differs from the project")
    for filename_local, path in SCREENS.items():
        files[filename_local] = (ROOT / "output" / path).read_bytes()
    for path in ["style.css", "site.js", "hub.webp", "collar.webp", "base.webp", "flange.svg"]:
        files[path] = (HERE / path).read_bytes()
    for leaf in ["kinetra-logo.png", "kinetra-icon.png"]:
        files[leaf] = (ROOT / "assets" / "ui" / leaf).read_bytes()
    files["SHA256SUMS.txt"] = f"{digest}  {filename}\n".encode()
    html = (HERE / "index.html").read_text(encoding="utf-8").replace("../assets/ui/", "")
    fields = {"version": version, "size": f"{source.stat().st_size/1e6:.1f}".replace(".", ","),
              "sha256": digest, "archive": filename}
    for key, value in fields.items():
        html = html.replace("{{" + key + "}}", value)
    check("{{" not in html, "Unresolved template field")
    files["index.html"] = html.encode("utf-8")
    OUT.mkdir(exist_ok=True)
    check(not OUT.is_symlink() and OUT.resolve().parent == (ROOT / "output").resolve(), "Unexpected output path")
    unexpected = {p.name for p in OUT.iterdir()} - set(files) - {filename}
    check(not unexpected, "Unexpected files in output: " + repr(unexpected))
    for leaf in [*files, filename]:
        target = OUT / leaf
        check(not target.is_symlink() and not (target.exists() and target.stat().st_nlink > 1),
              "Refusing to overwrite links")
    shutil.copyfile(source, OUT / filename)
    with (OUT / filename).open("rb") as f:
        check(hashlib.file_digest(f, "sha256").hexdigest() == digest, "ZIP copy failed")
    for leaf, data in files.items():
        (OUT / leaf).write_bytes(data)
    if pack:
        with zipfile.ZipFile(OUT.with_suffix(".zip"), "w") as bundle:
            for leaf in sorted([*files, filename]):
                compression = zipfile.ZIP_DEFLATED if leaf.endswith((".html", ".js", ".css", ".svg", ".txt", ".sldrcad")) else zipfile.ZIP_STORED
                bundle.write(OUT / leaf, leaf, compress_type=compression)
        with zipfile.ZipFile(OUT.with_suffix(".zip")) as bundle:
            check(bundle.testzip() is None, "Damaged website bundle")
    print(OUT / "index.html")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--pack", action="store_true", help="Also write the upload ZIP")
    build(parser.parse_args().pack)
