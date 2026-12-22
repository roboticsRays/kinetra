"""Create an x86_64 Arch Linux package for pacman -U."""
from datetime import datetime, timezone
import gzip
import io
from pathlib import Path
import re
import sys
import tarfile

try:
    from compression import zstd
except ImportError:
    import zstandard as zstd

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from linux_dist import APP, build, check_binary, package_files, write_package

PKGREL = 1

# winit and wgpu also open libraries at runtime.
REQUIRES = [
    "glibc", "libgcc", "libx11", "libxcursor", "libxrandr", "libxi", "libxcb",
    "libxkbcommon", "libxkbcommon-x11", "xkeyboard-config", "wayland",
    "libglvnd", "mesa", "vulkan-icd-loader", "shared-mime-info",
    "desktop-file-utils", "hicolor-icon-theme", "pacman", "polkit", "python",
    "ca-certificates",
]


def pkgver(version):
    # vercmp sorts 0.8.0preview9 below 0.8.0. A dot before preview reverses this.
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-preview\.\d+)?", version):
        raise ValueError(f"Unknown release format: {version}")
    return version.replace("-preview.", "preview")


def escape_mtree(archive):
    # nFPM 2.49 writes literal UTF-8 paths into .MTREE. libarchive then reports
    # an empty manifest to pacman -Qkk. Only escape paths in the manifest.
    def escape(line):
        path, sep, attrs = line.partition(b" time=")
        if not path.startswith(b"./") or not sep:
            return line
        path = re.sub(rb"[^!-~]|[#\\]", lambda m: b"\\%03o" % m[0][0], path)
        return path + sep + attrs

    fixed = archive.with_suffix(".fixed.zst")
    with zstd.open(archive, "rb") as src, zstd.open(fixed, "wb") as dst:
        with tarfile.open(fileobj=src, mode="r|") as inp, tarfile.open(fileobj=dst, mode="w|") as out:
            for entry in inp:
                body = inp.extractfile(entry) if entry.isfile() else None
                if entry.name == ".MTREE":
                    lines = gzip.decompress(body.read()).splitlines()
                    data = gzip.compress(b"\n".join(map(escape, lines)) + b"\n", mtime=0)
                    entry.size, body = len(data), io.BytesIO(data)
                out.addfile(entry, body)
    fixed.replace(archive)


def package(metadata, binary, work):
    check_binary(binary)
    packages = metadata["packages"]
    version = pkgver(next(p["version"] for p in packages if p["name"] == APP))
    contents = package_files(packages, binary, work, "arch.md",
                             "packaging/arch/kinetra-update", "/usr/lib/kinetra/kinetra-update")
    # Fractional timestamps can round differently in nFPM's tar headers and .MTREE.
    # pacman -Qkk compares the two to detect modified files.
    stamp = datetime.now(timezone.utc).isoformat(timespec="seconds")
    for entry in contents:
        entry["file_info"]["mtime"] = stamp
    config = {
        "name": "kinetra", "arch": "amd64", "platform": "linux",
        "mtime": stamp, "archlinux": {"packager": "Kinetra"},
        "version": version, "version_schema": "none", "release": str(PKGREL),
        "homepage": "https://github.com/roboticsRays/kinetra",
        "license": "LicenseRef-Kinetra",
        "description": "Кинетра — параметрическое 3D-моделирование, чертежи ЕСКД и проекты Arduino",
        "depends": REQUIRES, "contents": contents,
    }
    write_package(config, work, "archlinux", f"kinetra-{version}-{PKGREL}-x86_64.pkg.tar.zst",
                  finalize=escape_mtree)


if __name__ == "__main__":
    build(package, "KINETRA_ARCH_PKGREL", PKGREL)
