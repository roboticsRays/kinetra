"""Synchronize the Kinetra download page with public GitHub releases (Python 3.8+)."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile
import time
from urllib import request
from urllib.parse import urlsplit

API = "https://api.github.com/repos/roboticsRays/kinetra/releases?per_page=30"
DOWNLOAD = "https://github.com/roboticsRays/kinetra/releases/download/"
SITE = Path("/opt/solidarcad-site")
HOME = Path(__file__).resolve().parent
KEYS = ("win", "rpm", "arch")
META = ("SHA256SUMS.txt", "index.html", "updates.json")
MAX = 1024 ** 3


def require(condition, message):
    if not condition:
        raise ValueError(message)


def version_key(tag):
    n = r"(0|[1-9][0-9]{0,8})"
    match = re.fullmatch("v" + r"\.".join([n]*3) + r"(?:-preview\." + n + ")?", tag)
    if match:
        major, minor, patch, pre = match.groups()
        return int(major), int(minor), int(patch), pre is None, int(pre or 0)


def patterns(tag):
    version = tag[1:]
    base, _, pre = version.partition("-preview.")
    rpm = "kinetra-" + base + ("-0.preview." + pre + "." if pre else "-")
    arch = "kinetra-" + base + ("preview" + pre if pre else "") + "-"
    rev = r"([1-9][0-9]{0,8})"
    return (re.escape("Kinetra-Setup-" + version + "-win64.exe"),
            re.escape(rpm) + rev + r"\.redos7_3\.x86_64\.rpm",
            re.escape(arch) + rev + r"-x86_64\.pkg\.tar\.zst")


def checked_asset(tag, a):
    name = a["name"]
    url = DOWNLOAD + tag + "/" + name
    require(a["browser_download_url"] == url, "Unexpected URL for " + name)
    require(a.get("state", "uploaded") == "uploaded", "Upload in progress")
    require(type(a["size"]) is int and 0 < a["size"] <= (1024 if name.endswith(".sha256") else MAX),
            "Invalid size for " + name)
    require(re.fullmatch("sha256:[a-f0-9]{64}", a.get("digest") or ""), "Missing SHA-256 for " + name)
    return {k: a[k] for k in ("name", "size", "digest", "browser_download_url")}


def candidate(entry):
    """Return sanitized metadata and sidecars only for a complete, published release."""
    tag = entry["tag_name"]
    key = version_key(tag)
    if not key or entry["draft"] is not False or entry["prerelease"] != (not key[3]):
        return None
    by_name = {a["name"]: a for a in entry["assets"]}
    require(len(by_name) == len(entry["assets"]), "Duplicate assets")
    files, sides, revisions = [], [], []
    for pattern in patterns(tag):
        matches = [(int(m.group(1)) if m.groups() else 0, name)
                   for name in by_name for m in [re.fullmatch(pattern, name)] if m]
        if not matches:
            return None
        rev, name = max(matches)
        if name + ".sha256" not in by_name:
            return None
        revisions.append(rev)
        files.append(checked_asset(tag, by_name[name]))
        sides.append(checked_asset(tag, by_name[name + ".sha256"]))
    release = dict(tag_name=tag, prerelease=entry["prerelease"], draft=False, assets=files)
    return key, revisions, release, sides


def newest(entries):
    valid = [item for entry in entries if (item := candidate(entry))]
    require(valid, "No complete release")
    return max(valid, key=lambda item: item[0])


def fields(release):
    values = {"version": release["tag_name"][1:]}
    sums = []
    for key, a in zip(KEYS, release["assets"]):
        values[key + "_file"] = a["name"]
        values[key + "_size"] = f'{a["size"]/1e6:.1f}'.replace(".", ",")
        values[key + "_sha256"] = a["digest"][7:]
        sums.append(a["digest"][7:] + "  " + a["name"] + "\n")
    return values, "".join(sums).encode("ascii")


def render(template, values):
    for key, value in values.items():
        token = "{{" + key + "}}"
        require(token in template, "Missing field " + token)
        template = template.replace(token, value)
    require("{{" not in template, "Unresolved template field")
    return template.encode("utf-8")


class HTTPSRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        url = urlsplit(newurl)
        require(url.scheme == "https" and url.hostname in
                ("github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"),
                "Unexpected release redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(url, limit, destination):
    client = request.build_opener(HTTPSRedirect())
    req = request.Request(url, headers={"User-Agent": "Kinetra-site-sync/1"})
    with client.open(req, timeout=60) as stream:
        require(stream.status == 200, "Unexpected response")
        while True:
            data = stream.read(min(limit + 1, 262144))
            if not data:
                return
            limit -= len(data)
            require(limit >= 0, "Response too large")
            destination.write(data)


def verify(path, asset):
    require(not path.is_symlink() and path.is_file() and path.stat().st_size == asset["size"],
            "Unexpected file or size: " + path.name)
    h = hashlib.sha256()
    with path.open("rb") as src:
        for chunk in iter(lambda: src.read(1048576), b""):
            h.update(chunk)
    require("sha256:" + h.hexdigest() == asset["digest"], "SHA-256 mismatch: " + path.name)


def write_file(path, data):
    path.write_bytes(data)
    path.chmod(0o644)


def restore(site, backup):
    # A leftover marker means a previous metadata switch did not finish.
    marker = backup / "pending"
    if marker.is_file():
        for name in META:
            old = backup / name
            if old.exists():
                staged = backup / "restore"
                write_file(staged, old.read_bytes())
                os.replace(staged, site / name)
            elif name == "updates.json" and (site / name).is_file():
                (site / name).unlink()
        marker.unlink()


def publish(site, work, stage, changed):
    backup = work / "previous"
    backup.mkdir(exist_ok=True)
    if changed:
        for name in META:
            target = backup / name
            if (site / name).exists():
                target.write_bytes((site / name).read_bytes())
            elif target.exists():
                target.unlink()
        (backup / "pending").touch()
    try:
        for name in META if changed else ("updates.json",):
            os.replace(stage / name, site / name)
        if changed:
            (backup / "pending").unlink()
    except BaseException:
        restore(site, backup)
        raise


def trim_cache(site, owned, current, previous):
    # Only unlink our own hard-linked cache entries. Never manage older manual uploads.
    keep = set()
    for release in (current, previous):
        if release:
            for asset in release["assets"]:
                keep.update((asset["name"], asset["name"] + ".sha256"))
    for cached in owned.iterdir():
        if cached.name in keep or cached.is_symlink() or not cached.is_file():
            continue
        public = site / cached.name
        if not public.is_symlink() and public.is_file() and public.samefile(cached):
            public.unlink()
        cached.unlink()


def sync(site, work, template, entries, download=fetch, now=None):
    require(site.resolve() == site and site.is_dir() and work.resolve() == work
            and work.stat().st_dev == site.stat().st_dev, "Unexpected site or staging directory")
    for name in META:
        require(not (site / name).is_symlink(), "Unexpected symlink")
    restore(site, work / "previous")
    key, revisions, release, sides = newest(entries)
    assets = release["assets"]
    feed = site / "updates.json"
    old = json.loads(feed.read_bytes())["release"] if feed.exists() else None
    if old:
        prev_key = version_key(old["tag_name"])
        require(key >= prev_key, "Refusing a downgrade")
        if key == prev_key:
            for a, b, pat, rev in zip(old["assets"], assets, patterns(old["tag_name"]), revisions):
                m = re.fullmatch(pat, a["name"])
                require(m and (b == a or (m.groups() and rev > int(m.group(1)))),
                        "Existing release was replaced or downgraded")
    values, checksums = fields(release)
    html = render(template, values)
    expected, sums = fields(old or release)
    require((site / "index.html").read_bytes() == render(template, expected)
            and (site / "SHA256SUMS.txt").read_bytes() == sums, "Unrecognized manual website edit")
    changed = old != release
    needed = sum(a["size"] for a in assets + sides if not (site / a["name"]).exists())
    if needed:
        require(shutil.disk_usage(work).free > needed + 2 * MAX, "Not enough disk space")
    owned = work / "cache"
    owned.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=str(work)) as tmp:
        stage = Path(tmp)
        for a in assets + sides:
            dst = site / a["name"]
            require(not dst.is_symlink(), "Unexpected symlink")
            if dst.exists():
                if changed or a in sides:
                    verify(dst, a)
                else:
                    require(dst.is_file() and dst.stat().st_size == a["size"], "Invalid cached file")
            else:
                dst = stage / a["name"]
                with dst.open("xb") as out:
                    download(a["browser_download_url"], a["size"], out)
                verify(dst, a)
                dst.chmod(0o644)
            if a in sides:
                parent = assets[sides.index(a)]
                require(dst.read_text("ascii").split() == [parent["digest"][7:], parent["name"]],
                        "Invalid checksum file")
        for a in assets + sides:
            src = stage / a["name"]
            if src.exists():
                os.link(src, site / src.name)
                if not (owned / src.name).exists():
                    os.link(src, owned / src.name)
        if changed:
            write_file(stage / "index.html", html)
            write_file(stage / "SHA256SUMS.txt", checksums)
        body = {"schema": 1, "checked_at": int(time.time() if now is None else now), "release": release}
        write_file(stage / "updates.json", (json.dumps(body, indent=2) + "\n").encode())
        publish(site, work, stage, changed)
    if changed:
        trim_cache(site, owned, release, old)
    print("Published" if changed else "Verified", release["tag_name"], revisions, flush=True)


def main():
    import io
    template = (HOME / "index.html").read_text("utf-8")
    if not (SITE / "updates.json").exists() and not (HOME / "work/previous/pending").exists():
        # First use works even if the server shares an exhausted GitHub quota.
        seed = json.loads((HOME / "seed.json").read_bytes())
        sync(SITE, HOME / "work", template, [seed])
        return
    data = io.BytesIO()
    fetch(API, 4 * 1024 * 1024, data)
    sync(SITE, HOME / "work", template, json.loads(data.getvalue()))


if __name__ == "__main__":
    main()
