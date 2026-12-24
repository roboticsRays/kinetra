"""Common files and build steps for native Kinetra Linux packages."""
import csv
import hashlib
import json
import os
import platform
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = "crates/cad-solidcraft/Cargo.toml"
TARGET = "x86_64-unknown-linux-gnu"
APP = "kinetra-desktop"
SHARE = "/usr/share/kinetra"
DOC = "/usr/share/doc/kinetra"
LICENSES = "/usr/share/licenses/kinetra"


def check_binary(path, max_glibc=None):
    data = path.read_bytes()
    if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\x3e\x00":
        raise ValueError(f"Expected x86-64 ELF at {path}")
    if max_glibc is None:
        return
    versions = re.findall(rb"GLIBC_(\d+)\.(\d+)(?:\.\d+)?\x00", data)
    highest = max((int(a), int(b)) for a, b in versions)
    if highest > max_glibc:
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


def package_files(packages, binary, work, guide, helper, helper_dest):
    contents = []

    def add(src, dst, mode=0o644):
        src = Path(src)
        if not src.is_file() or src.is_symlink():
            raise ValueError(f"Missing or invalid package file: {src}")
        contents.append({"src": src.as_posix(), "dst": dst, "file_info": {"mode": mode}})

    add(binary, "/usr/bin/kinetra", 0o755)
    add(helper, helper_dest, 0o755)
    add("packaging/redos/kinetra.desktop", "/usr/share/applications/kinetra.desktop")
    add("packaging/redos/kinetra.xml", "/usr/share/mime/packages/kinetra.xml")
    add("assets/ui/kinetra-icon.png", "/usr/share/icons/hicolor/128x128/apps/kinetra.png")
    for name in (guide, "project-workflow.md", "eskd-editor.md", "sketcher-ui-r55.md",
                 "arrays-3d.md", "assembly-tools.md", "assembly-performance.md", "configurations.md",
                 "parameter-formulas.md", "shared-parameters.md", "parametric-rebuild.md",
                 "timeline-repair.md", "team-projects.md", "assembly-guide.md",
                 "modify-3d.md", "construction-3d.md", "assembly-simulation.png", "assembly-placement.png",
                 "extrude-3d.md", "view3d-tools.md", "step-stl.md", "arduino-uno.md", "robot-simulation.md"):
        add(Path("docs") / name, f"{DOC}/{name}")
    for path in sorted(Path("docs").glob("*.png")):
        if not path.name.startswith(("arduino-", "line-", "sonar-", "rover-", "tt-")):
            continue
        add(path, f"{DOC}/{path.name}")
    for path in sorted(Path("docs/images").glob("*/*.png")):
        add(path, f"{DOC}/{path.relative_to('docs').as_posix()}")
    workbook = Path("examples/Общие параметры/Параметры проекта.xlsx")
    add(workbook, f"{SHARE}/{workbook.as_posix()}")
    for path in sorted(Path("examples").rglob("*")):
        if path.suffix in {".sldrcad", ".sldrproj", ".sldrcircuit", ".ino", ".h", ".step", ".stl", ".json"}:
            add(path, f"{SHARE}/{path.as_posix()}")
    licenses(packages, work, add)
    return contents


def write_package(config, work, packager, filename, finalize=None):
    # JSON is a YAML subset. Use relative POSIX paths even when running nFPM on Windows.
    spec = work / "nfpm.yaml"
    spec.write_text(json.dumps(config, ensure_ascii=False, indent=2), encoding="utf-8")
    archive = work / filename
    subprocess.run(["nfpm", "package", "--packager", packager, "--config", spec, "--target", archive],
                   check=True)
    if finalize:
        finalize(archive)
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    result = Path("output") / archive.name
    result.parent.mkdir(exist_ok=True)
    shutil.copyfile(archive, result)
    result.with_name(archive.name + ".sha256").write_bytes(f"{checksum}  {archive.name}\n".encode())
    print(f"{result}  SHA256 {checksum}")


def build(package, variable, revision):
    os.chdir(ROOT)
    if not shutil.which("nfpm"):
        raise SystemExit("Install nFPM and add nfpm to PATH.")
    cargo = ["--manifest-path", MANIFEST, "--locked"]
    env = dict(os.environ, CARGO_PROFILE_RELEASE_STRIP="symbols")
    for key in ("KINETRA_RPM_REVISION", "KINETRA_ARCH_PKGREL"):
        env.pop(key, None)
    env[variable] = str(revision)
    subprocess.run(["cargo", "build", *cargo, "--release", "--target", TARGET, "-p", APP],
                   env=env, check=True)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", *cargo, "--format-version", "1", "--filter-platform", TARGET]))
    binary = Path(metadata["target_directory"]) / TARGET / "release" / APP
    # Native packages must pass the same checks as the portable Linux archive.
    # A Windows cross-build cannot execute a Linux test binary.
    if platform.system() == "Linux" and platform.machine() == "x86_64":
        subprocess.run(["cargo", "test", *cargo, "--release", "--target", TARGET, "--workspace"],
                       env=env, check=True)
        Path("output").mkdir(exist_ok=True)
        flavor = "rpm" if variable == "KINETRA_RPM_REVISION" else "arch"
        with Path(f"output/kinetra-{flavor}-step.csv").open("wb") as report:
            subprocess.run(["cargo", "run", *cargo, "--release", "--target", TARGET, "-p", APP,
                            "--example", "audit_step", "--", binary, "--strict"],
                           env=env, stdout=report, check=True)
    with tempfile.TemporaryDirectory(dir="tmp") as work:
        package(metadata, binary, Path(work).resolve().relative_to(ROOT))
