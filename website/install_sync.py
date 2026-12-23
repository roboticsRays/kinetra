"""Install the Kinetra sync timer. Filled in locally by make_setup.py."""
import base64
import grp
import hashlib
import json
import os
from pathlib import Path
import pwd
import shutil
import subprocess
import sys
import zlib

SITE = Path("/opt/solidarcad-site")
HOME = Path("/opt/kinetra-sync")
UNIT = "kinetra-sync"
UNITS = Path("/etc/systemd/system")
SERVICE = """[Unit]
Description=Publish verified Kinetra packages and update feed
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
User=kinetra-sync
Group=kinetra-sync
WorkingDirectory=/opt/kinetra-sync
ExecStart=/usr/bin/python3 -I -B /opt/kinetra-sync/sync.py
TimeoutStartSec=45min
UMask=0022
NoNewPrivileges=yes
CapabilityBoundingSet=
PrivateTmp=yes
PrivateDevices=yes
ProtectSystem=full
ProtectHome=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
"""
TIMER = """[Unit]
Description=Check for new Kinetra releases every ten minutes

[Timer]
OnActiveSec=20s
OnUnitInactiveSec=10min
AccuracySec=5s
Unit=kinetra-sync.service

[Install]
WantedBy=timers.target
"""


def require(ok, msg):
    if not ok:
        raise SystemExit(msg)


def run(*cmd):
    subprocess.run(cmd, check=True)


def install(bundle):
    require(os.geteuid() == 0, "Run this command as root in the Timeweb Linux console")
    require(sys.version_info >= (3, 8) and Path("/run/systemd/system").is_dir(),
            "Python 3.8+ and systemd required")
    require(SITE.resolve() == SITE and SITE.is_dir() and not HOME.is_symlink(),
            "Unexpected site directory")
    require(SITE.stat().st_dev == HOME.parent.stat().st_dev, "Different file systems")
    code = bundle["code"].encode()
    existing = HOME / "sync.py"
    if HOME.exists():
        require(existing.is_file() and existing.read_bytes() == code and HOME.stat().st_uid == 0,
                "Unexpected existing service. No changes made.")
        require((UNITS / (UNIT + ".service")).read_text() == SERVICE and
                (UNITS / (UNIT + ".timer")).read_text() == TIMER, "Check existing unit files")
    else:
        require(shutil.which("useradd") and shutil.which("systemctl"), "Missing useradd or systemctl")
        require(not any(os.path.lexists(UNITS / (UNIT + suffix)) for suffix in (".service", ".timer")),
                "Unit already exists")
        require(not os.path.lexists(SITE / "updates.json"), "An update feed already exists")
        for lookup in (pwd.getpwnam, grp.getgrnam):
            try:
                lookup(UNIT)
            except KeyError:
                continue
            raise SystemExit("Service account already exists")
        for name, digest in bundle["before"].items():
            f = SITE / name
            require(not f.is_symlink() and f.is_file() and hashlib.sha256(f.read_bytes()).hexdigest() == digest,
                    "Unexpected website file: " + name)
        require(not SITE.stat().st_mode & 0o1000, "Sticky site directory")
        page = (SITE / "index.html").read_text(encoding="utf-8")
        for key, value in bundle["fields"].items():
            page = page.replace(value, "{{" + key + "}}")
        require(hashlib.sha256(page.encode()).hexdigest() == bundle["template_hash"], "Template mismatch")
        HOME.mkdir(mode=0o755)
        HOME.chmod(0o755)
        backup = HOME / "original"
        backup.mkdir(mode=0o700)
        for name in ("index.html", "SHA256SUMS.txt"):
            shutil.copy2(SITE / name, backup / name)
        info = SITE.stat()
        (backup / "permissions.json").write_text(json.dumps([info.st_gid, info.st_mode & 0o7777]))
        for file, data in [(existing, code), (HOME / "index.html", page.encode()),
                           (HOME / "seed.json", json.dumps(bundle["seed"]).encode()),
                           (UNITS / (UNIT + ".service"), SERVICE.encode()),
                           (UNITS / (UNIT + ".timer"), TIMER.encode())]:
            with file.open("xb") as out:
                out.write(data)
            file.chmod(0o644)
        run("useradd", "--system", "--user-group", "--no-create-home", "--home-dir", "/nonexistent",
            "--shell", "/usr/sbin/nologin", UNIT)
        user = pwd.getpwnam(UNIT)
        work = HOME / "work"
        work.mkdir(mode=0o700)
        os.chown(work, user.pw_uid, user.pw_gid)
        os.chown(SITE, -1, user.pw_gid)
        SITE.chmod((info.st_mode & 0o7777) | 0o070)
    run("systemctl", "daemon-reload")
    run("systemctl", "start", UNIT + ".service")
    run("systemctl", "enable", "--now", UNIT + ".timer")
    run("systemctl", "is-active", "--quiet", UNIT + ".timer")
    feed = json.loads((SITE / "updates.json").read_bytes())
    print("KINETRA SYNC OK", feed["release"]["tag_name"], "https://kinetra3d.ru/updates.json")


if __name__ == "__main__":
    payload = base64.b64decode(b"""@PAYLOAD@""")
    require(hashlib.sha256(payload).hexdigest() == "@HASH@", "Incomplete setup block")
    install(json.loads(zlib.decompress(payload)))
