"""Build the Kinetra download site from a verified Windows ZIP and three native packages."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tomllib
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUTPUT = ROOT / "output"
SCREENS = {
    "model.png": OUTPUT / "Kinetra-desktop/00-3D-100.png",
    "sketch.png": OUTPUT / "Kinetra-desktop/flange-100.png",
    "arduino.png": OUTPUT / "Kinetra-desktop/serial-sg90-100.png",
    **{name: HERE / "screens" / name for name in (
        "hinge.png", "plate.png", "drawing.png", "drawing-dark.png", "blink.png",
    )},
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


def native_packages(version):
    """Use only the current release. Select the highest numeric Linux revision."""
    release = re.fullmatch(r"(\d+\.\d+\.\d+)-preview\.(\d+)", version)
    check(release, "Expected a preview version")
    base, number = release.groups()

    def latest(prefix, suffix):
        matches = []
        for path in OUTPUT.glob(prefix + "*" + suffix):
            revision = path.name[len(prefix):-len(suffix)]
            if re.fullmatch("[1-9][0-9]*", revision):
                matches.append((int(revision), path))
        check(matches, "Missing package for " + prefix)
        return max(matches)[1]

    return {
        "win": OUTPUT / f"Kinetra-Setup-{version}-win64.exe",
        "rpm": latest(f"kinetra-{base}-0.preview.{number}.", ".redos7_3.x86_64.rpm"),
        "arch": latest(f"kinetra-{base}preview{number}-", "-x86_64.pkg.tar.zst"),
    }


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def build(pack):
    version = tomllib.loads((ROOT / "apps/desktop/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    packages = native_packages(version)
    name = f"Kinetra-{version}-win64-desktop"
    source = OUTPUT / (name + ".zip")
    out = OUTPUT / ("Kinetra-site-" + version)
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
        files[filename_local] = path.read_bytes()
    for path in ["style.css", "site.js", "hub.webp", "collar.webp", "base.webp", "flange.svg"]:
        files[path] = (HERE / path).read_bytes()
    for leaf in ["kinetra-logo.png", "kinetra-icon.png"]:
        files[leaf] = (ROOT / "assets" / "ui" / leaf).read_bytes()
    fields = {"version": version}
    checksums = []
    for key, path in packages.items():
        check(path.is_file() and not path.is_symlink() and path.stat().st_size > 0, path.name)
        sha = digest(path)
        sidecar = path.with_name(path.name + ".sha256")
        data = sidecar.read_bytes()
        check(data.decode("ascii").split() == [sha, path.name], "Wrong checksum for " + path.name)
        files[sidecar.name] = data
        checksums.append(f"{sha}  {path.name}\n")
        fields[key + "_file"] = path.name
        fields[key + "_size"] = f"{path.stat().st_size/1e6:.1f}".replace(".", ",")
        fields[key + "_sha256"] = sha
    files["SHA256SUMS.txt"] = "".join(checksums).encode("ascii")
    html = (HERE / "index.html").read_text(encoding="utf-8")
    for key, value in fields.items():
        token = "{{" + key + "}}"
        check(token in html, "Missing field " + token)
        html = html.replace(token, value)
    check("{{" not in html, "Unresolved template field")
    files["index.html"] = html.encode("utf-8")
    out.mkdir(exist_ok=True)
    check(not out.is_symlink() and out.resolve().parent == OUTPUT.resolve(), "Unexpected output path")
    leaves = set(files) | {path.name for path in packages.values()}
    unexpected = {p.name for p in out.iterdir()} - leaves
    check(not unexpected, "Unexpected files in output: " + repr(unexpected))
    for leaf in leaves:
        target = out / leaf
        check(not target.is_symlink() and not (target.exists() and target.stat().st_nlink > 1),
              "Refusing to overwrite links")
    for key, path in packages.items():
        shutil.copyfile(path, out / path.name)
        check(digest(out / path.name) == fields[key + "_sha256"], "Package copy failed")
    for leaf, data in files.items():
        (out / leaf).write_bytes(data)
    if pack:
        archive = out.parent / (out.name + ".zip")
        check(not archive.is_symlink() and not (archive.exists() and archive.stat().st_nlink > 1),
              "Refusing to overwrite links")
        with zipfile.ZipFile(archive, "w") as bundle:
            for leaf in sorted(leaves):
                compression = zipfile.ZIP_DEFLATED if leaf.endswith((".html", ".js", ".css", ".svg", ".txt", ".sldrcad")) else zipfile.ZIP_STORED
                bundle.write(out / leaf, leaf, compress_type=compression)
        with zipfile.ZipFile(archive) as bundle:
            check(bundle.testzip() is None, "Damaged website bundle")
    print(out / "index.html")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--pack", action="store_true", help="Also write the upload ZIP")
    build(parser.parse_args().pack)
