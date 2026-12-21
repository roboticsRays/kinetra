"""Build the Kinetra desktop RPM with Cargo and nFPM, including on a cross host."""
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = "crates/cad-solidcraft/Cargo.toml"
TARGET = "x86_64-unknown-linux-gnu"
APP = "kinetra-desktop"
SHARE = "/usr/share/kinetra"
DOC = "/usr/share/doc/kinetra"
LICENSES = "/usr/share/licenses/kinetra"

# winit and wgpu also load libraries at runtime, beyond the ELF NEEDED entries.
REQUIRES = [
    "glibc >= 2.28", "libgcc", "libX11", "libX11-xcb", "libXcursor", "libXrandr", "libXi",
    "libxcb", "libxkbcommon", "libxkbcommon-x11", "xkeyboard-config",
    "libwayland-client", "libwayland-cursor", "libwayland-egl",
    "libglvnd-egl", "libglvnd-gles", "mesa-libEGL", "mesa-dri-drivers",
    "vulkan-loader", "shared-mime-info", "desktop-file-utils",
]


def rpm_version(version):
    match = re.fullmatch(r"(\d+\.\d+\.\d+)(?:-preview\.(\d+))?", version)
    if not match:
        raise ValueError(f"Unknown release format: {version}")
    base, preview = match.groups()
    # Numeric release 0 sorts before the eventual production release 1.
    release = f"0.preview.{preview}.1" if preview else "1"
    return base, release + ".redos7_3"


def check_binary(path):
    data = path.read_bytes()
    if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\x3e\x00":
        raise ValueError(f"Expected x86-64 ELF at {path}")
    versions = re.findall(rb"GLIBC_(\d+)\.(\d+)(?:\.\d+)?\x00", data)
    highest = max((int(a), int(b)) for a, b in versions)
    if highest > (2, 28):
        raise ValueError(f"Requires glibc {highest[0]}.{highest[1]}. Use a glibc 2.28 or older sysroot.")


def licenses(packages, work, add):
    for name in ("LICENSE-MIT", "LICENSE-APACHE", "NOTICE", "ATTRIBUTION.md",
                 "THIRD-PARTY-LICENSES.txt"):
        add(Path("tmp/sc") / name, f"{LICENSES}/SolidCraft-{name}")
    for name in ("LICENSE", "NOTICE", "ATTRIBUTION.md"):
        add(Path("tmp/sc/solidcore") / name, f"{LICENSES}/SolidCore-{name}")
    for asset in ("ui/Lucide-LICENSE.txt", "eskd/OpenGost-LICENSE.txt"):
        add(Path("assets") / asset, f"{LICENSES}/{Path(asset).name}")

    inventory, notices = work / "dependencies.csv", work / "dependencies.txt"
    with inventory.open("w", encoding="utf-8", newline="") as table, notices.open("wb") as text:
        writer = csv.writer(table)
        fields = ("name", "version", "license", "repository")
        writer.writerow(fields)
        for pkg in packages:
            writer.writerow([pkg[key] for key in fields])
            if not pkg["source"]:
                continue
            root = Path(pkg["manifest_path"]).parent
            files = [f for f in root.iterdir()
                     if f.is_file() and re.match("license|copying|notice|copyright", f.name, re.I)]
            if pkg["name"] == "epaint_default_fonts":
                files.extend((root / "fonts").glob("*.txt"))
            for path in sorted(files):
                title = f"{pkg['name']} {pkg['version']} / {path.name}"
                text.write(f"\n===== {title} =====\n".encode() + path.read_bytes() + b"\n")
    for path in (inventory, notices):
        add(path, f"{LICENSES}/{path.name}")


def package(metadata, binary, work):
    check_binary(binary)
    packages = metadata["packages"]
    version = next(p["version"] for p in packages if p["name"] == APP)
    base, release = rpm_version(version)
    contents = []

    def add(src, dst, mode=0o644):
        src = Path(src)
        if not src.is_file() or src.is_symlink():
            raise ValueError(f"Missing or invalid package file: {src}")
        contents.append({"src": src.as_posix(), "dst": dst, "file_info": {"mode": mode}})

    add(binary, "/usr/bin/kinetra", 0o755)
    add("packaging/redos/kinetra.desktop", "/usr/share/applications/kinetra.desktop")
    add("packaging/redos/kinetra.xml", "/usr/share/mime/packages/kinetra.xml")
    add("assets/ui/kinetra-icon.png", "/usr/share/icons/hicolor/128x128/apps/kinetra.png")
    for name in ("redos.md", "project-workflow.md", "eskd-editor.md", "sketcher-ui-r55.md",
                 "extrude-3d.md", "view3d-tools.md", "step-stl.md", "arduino-uno.md", "robot-simulation.md"):
        add(Path("docs") / name, f"{DOC}/{name}")
    for path in sorted(Path("docs").glob("arduino-*.png")):
        add(path, f"{DOC}/{path.name}")
    for path in sorted(Path("examples").rglob("*")):
        if path.suffix in {".sldrcad", ".sldrproj", ".sldrcircuit", ".ino", ".h", ".step", ".stl", ".json"}:
            add(path, f"{SHARE}/{path.as_posix()}")
    licenses(packages, work, add)
    # Own only application directories so rpm -e can remove them when empty.
    directories = {DOC, LICENSES, SHARE, f"{SHARE}/examples"}
    directories.update(entry["dst"].rsplit("/", 1)[0] for entry in contents
                       if entry["dst"].startswith(SHARE + "/"))
    contents.extend({"type": "dir", "dst": path, "file_info": {"mode": 0o755}}
                    for path in sorted(directories))
    config = {
        "name": "kinetra", "arch": "amd64", "platform": "linux",
        "version": base, "release": release,
        "homepage": "https://github.com/roboticsRays/kinetra",
        "license": "LicenseRef-Kinetra",
        "description": f"Кинетра {version} — САПР для РЕД ОС 7.3 «Муром»\n"
                       "Параметрическое 3D-моделирование, чертежи ЕСКД и проекты Arduino.",
        "depends": REQUIRES, "contents": contents,
        "rpm": {"compression": "gzip", "group": "Applications/Engineering"},
    }
    # JSON is a YAML subset. Use relative POSIX paths even when running nFPM on Windows.
    spec = work / "nfpm.yaml"
    spec.write_text(json.dumps(config, ensure_ascii=False, indent=2), encoding="utf-8")
    rpm = work / f"kinetra-{base}-{release}.x86_64.rpm"
    subprocess.run(["nfpm", "package", "--packager", "rpm", "--config", spec, "--target", rpm],
                   check=True)
    checksum = hashlib.sha256(rpm.read_bytes()).hexdigest()
    result = Path("output") / rpm.name
    result.parent.mkdir(exist_ok=True)
    shutil.copyfile(rpm, result)
    result.with_suffix(".rpm.sha256").write_bytes(f"{checksum}  {rpm.name}\n".encode())
    print(f"{result}  SHA256 {checksum}")


def main():
    os.chdir(ROOT)
    if not shutil.which("nfpm"):
        raise SystemExit("Install nFPM and add nfpm to PATH.")
    cargo = ["--manifest-path", MANIFEST, "--locked"]
    env = dict(os.environ, CARGO_PROFILE_RELEASE_STRIP="symbols")
    subprocess.run(["cargo", "build", *cargo, "--release", "--target", TARGET, "-p", APP],
                   env=env, check=True)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", *cargo, "--format-version", "1", "--filter-platform", TARGET]))
    binary = Path(metadata["target_directory"]) / TARGET / "release" / APP
    with tempfile.TemporaryDirectory(dir="tmp") as work:
        package(metadata, binary, Path(work).resolve().relative_to(ROOT))


if __name__ == "__main__":
    main()
