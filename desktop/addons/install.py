"""Build one fixed scanner package inside the app-generated Docker context."""

import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request

key = sys.argv[1]
pkg = json.loads(Path("packages.json").read_text())[key]


def run(*args):
    return subprocess.run(args, check=True)


if pkg["apt"]:
    run("apt-get", "update", "-qq")
    run("apt-get", "install", "-y", "--no-install-recommends", *pkg["apt"])
    shutil.rmtree("/var/lib/apt/lists")
if "assets" in pkg:
    arch = {"x86_64": "amd64", "aarch64": "arm64"}[platform.machine()]
    url, digest = pkg["assets"][arch]
    archive = Path("/tmp/package")
    for attempt in range(3):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "Pharen-Security"})
            with (
                urllib.request.urlopen(req, timeout=35) as incoming,
                archive.open("wb") as out,
            ):
                shutil.copyfileobj(incoming, out)
            break
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2**attempt)
    with archive.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != digest:
            raise ValueError("Release checksum mismatch")
    dest = Path("/usr/local/bin", pkg["bin"])
    if url.endswith((".tgz", ".tar.gz")):
        with tarfile.open(archive) as t:
            entry = next(
                m for m in t if m.isfile() and Path(m.name).name == pkg["bin"]
            )
            with t.extractfile(entry) as src, dest.open("wb") as out:
                shutil.copyfileobj(src, out)
    else:
        shutil.copyfile(archive, dest)
    dest.chmod(0o755)
    archive.unlink()
elif key in ("bandit", "pip-audit"):
    run(
        sys.executable,
        "-m",
        "pip",
        "install",
        "--no-cache-dir",
        key + "==" + pkg["version"],
    )
elif key == "eslint-security":
    run(
        "npm",
        "install",
        "--ignore-scripts",
        "--no-audit",
        "--no-fund",
        "eslint@8.57.1",
        "eslint-plugin-security@" + pkg["version"],
    )
    Path("eslint.cjs").write_text(
        "module.exports={root:true,extends:['plugin:security/recommended-legacy'],parserOptions:{ecmaVersion:'latest',sourceType:'module'}}"
    )
Path("/cache").mkdir(exist_ok=True)
os.chown("/cache", 65534, 65534)
probe = {
    "osv": ["osv-scanner", "--version"],
    "eslint-security": ["/opt/pharen/node_modules/.bin/eslint", "--version"],
}
run(*probe.get(key, [pkg["bin"], "--version"]))
