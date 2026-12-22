"""Build the Kinetra desktop RPM with Cargo and nFPM, including on a cross host."""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from linux_dist import APP, DOC, LICENSES, SHARE, build, check_binary, package_files, write_package

RPM_REVISION = 1

# winit and wgpu also load libraries at runtime, beyond the ELF NEEDED entries.
REQUIRES = [
    "glibc >= 2.28", "libgcc", "libX11", "libX11-xcb", "libXcursor", "libXrandr", "libXi",
    "libxcb", "libxkbcommon", "libxkbcommon-x11", "xkeyboard-config",
    "libwayland-client", "libwayland-cursor", "libwayland-egl",
    "libglvnd-egl", "libglvnd-gles", "mesa-libEGL", "mesa-dri-drivers",
    "vulkan-loader", "shared-mime-info", "desktop-file-utils",
    "dnf", "rpm", "polkit", "python3", "ca-certificates",
]


def rpm_version(version):
    match = re.fullmatch(r"(\d+\.\d+\.\d+)(?:-preview\.(\d+))?", version)
    if not match:
        raise ValueError(f"Unknown release format: {version}")
    base, preview = match.groups()
    # Numeric release 0 sorts before the eventual production release 1.
    release = f"0.preview.{preview}.{RPM_REVISION}" if preview else str(RPM_REVISION)
    return base, release + ".redos7_3"


def package(metadata, binary, work):
    check_binary(binary, max_glibc=(2, 28))
    packages = metadata["packages"]
    version = next(p["version"] for p in packages if p["name"] == APP)
    base, release = rpm_version(version)
    contents = package_files(packages, binary, work, "redos.md",
                             "packaging/redos/kinetra-update", "/usr/libexec/kinetra-update")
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
    write_package(config, work, "rpm", f"kinetra-{base}-{release}.x86_64.rpm")


if __name__ == "__main__":
    build(package, "KINETRA_RPM_REVISION", RPM_REVISION)
