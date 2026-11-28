"""Prepare the redistributable scanners from verified upstream releases."""
from hashlib import sha256
from pathlib import Path
import subprocess
import shutil
import sys
import tarfile
import tempfile
import zipfile

root = Path(__file__).resolve().parents[1] / "tools/scanners"
gitleaks = "https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_"
wheels = "https://files.pythonhosted.org/packages/"
artifacts = {
    "macos": [
        ('https://github.com/ast-grep/ast-grep/releases/download/0.51.3/app-aarch64-apple-darwin.zip', '7954eab1e2803d1485f263377be7f359db6d3915312b5d773cd575eb009330b1', 'ast-grep'),
        ('https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_darwin_arm64.tar.gz', 'aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f', 'actionlint'),
        ('https://github.com/hadolint/hadolint/releases/download/v2.15.1/hadolint-macos-arm64', '5c09f3213f8e40406abe048233d985eebef336d4a6a20021be47fadb6cf480a2', 'hadolint'),
        (wheels+'53/7c/daf61ca2ce346934d2263333eb56ab79cc4ef07628b9d66d48f99e945739/semgrep-1.187.0-cp310.cp311.cp312.cp313.cp314.py310.py311.py312.py313.py314-none-macosx_11_0_arm64.whl', 'a44a8f486719e69fe38c451c70b4808bed5532bbcb4c25a8dd04a74617dfcca0', 'semgrep-core'),
        (wheels+'e1/fa/6e0fe9169c5675614767b120a0d34f42c30f7858beb3b2121d9fd798275d/zizmor-1.33.1-py3-none-macosx_11_0_arm64.whl', 'eaaeb5c4c4947fe4a29d69e90f45cd31bd68a7cb99f3171e4d32199761cb8aba', 'zizmor'),
        (gitleaks+"darwin_arm64.tar.gz", "b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5", "gitleaks"),
        (wheels+"bc/72/3ce2ac000a5299ec238e01f51397b3b653c93b077d9b1bfe8715bb895f20/ruff-0.15.16-py3-none-macosx_11_0_arm64.whl", "3a39fec45ab316cc23e7558f23fea4a70403ddb5648ea9a4a3854a16973d0071", "ruff"),
    ],
    "windows": [
        ('https://download.visualstudio.microsoft.com/download/pr/78d061c5-9ef3-42ab-98ed-3309d1095dc4/9C02C9ED120F671B900E6B9471D890E3B2414117A7E53F4AE2E855466FA2B7C9/VC_redist.x64.exe', '9c02c9ed120f671b900e6b9471d890e3b2414117a7e53f4ae2e855466fa2b7c9', 'VC_redist.x64.exe'),
        ('https://github.com/ast-grep/ast-grep/releases/download/0.51.3/app-x86_64-pc-windows-msvc.zip', '1f27ff60ee033bdfe5d7ea781a869e410b2d882d6c84a6afea8280fc4bbf0716', 'ast-grep.exe'),
        ('https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_windows_amd64.zip', '6e7241b51e6817ea6a047693d8e6fed13b31819c9a0dd6c5a726e1592d22f6e9', 'actionlint.exe'),
        ('https://github.com/hadolint/hadolint/releases/download/v2.15.1/hadolint-windows-x86_64.exe', '01d927294962b5387f9ead4f18679158452be4f17c765ad0bdffe5264b9c7b0a', 'hadolint.exe'),
        (wheels+'10/23/dcc485fa556ba8d225764d5d0766019d5ecade7647058ca7c2a1ddffa3b3/semgrep-1.187.0-cp310.cp311.cp312.cp313.cp314.py310.py311.py312.py313.py314-none-win_amd64.whl', 'fc28bd9430e042299aab11315839732fca10786acae34b9f2c9cc6ad3b0dda0a', 'semgrep-core.exe'),
        (wheels+'35/ee/24f1d8f12ea4df22658978dfbe3d6cdfb01b5420f17a56c1735130f6342f/zizmor-1.33.1-py3-none-win_amd64.whl', '1ebbb1111f5d98e6d0a3643afed1d808f880c7b7cbe671b0d08f37a26f0b7b0b', 'zizmor.exe'),
        (gitleaks+"windows_x64.zip", "d29144deff3a68aa93ced33dddf84b7fdc26070add4aa0f4513094c8332afc4e", "gitleaks.exe"),
        (wheels+"8b/9e/02e845ef151b1dee585e55c4739f8e1734ae1d9f1221dff65761c162208b/ruff-0.15.16-py3-none-win_amd64.whl", "408256017284eddf98fff77b29aa4fb30f586042d535b2d9befc6512f400aaec", "ruff.exe"),
    ],
}
platform = sys.argv[1]
dest = root / platform
dest.mkdir(exist_ok=True, parents=True)
for url, digest, binary in artifacts[platform]:
    archive = root / url.rsplit("/", 1)[1]
    if not archive.exists() or sha256(archive.read_bytes()).hexdigest() != digest:
        with tempfile.TemporaryDirectory(dir=root) as tmp:
            path = Path(tmp) / "archive"
            subprocess.run(["curl", "--proto", "=https", "--proto-redir", "=https", "-fsSL", "--retry", "2", "--max-time", "120", "-o", path, url], check=True)
            if sha256(path.read_bytes()).hexdigest() != digest:
                raise ValueError("Prüfsumme stimmt nicht: "+archive.name)
            path.replace(archive)
    if "--fetch-only" in sys.argv or binary == "VC_redist.x64.exe": continue
    source_license = Path(__file__).resolve().parents[1] / "packaging/licenses" / (binary.split(".")[0] + "-LICENSE.txt")
    if source_license.exists():
        shutil.copyfile(source_license, dest / source_license.name)
    if binary.startswith("hadolint"):
        shutil.copyfile(archive, dest / binary)
        (dest / binary).chmod(0o755)
        continue
    with (tarfile.open(archive) if url.endswith("tar.gz") else zipfile.ZipFile(archive)) as pkg:
        names = pkg.getnames() if isinstance(pkg, tarfile.TarFile) else pkg.namelist()
        found_binary = False
        found_license = source_license.exists()
        for name in names:
            if name.endswith("/"):
                continue
            leaf = Path(name).name
            if leaf == binary:
                output = dest / binary.replace("semgrep-core", "osemgrep")
                found_binary = True
            elif leaf.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                output = dest / (binary.split(".")[0] + "-" + leaf.removesuffix(".txt") + ".txt")
                found_license = True
            elif binary.startswith("semgrep-core") and "/semgrep/bin/" in name and leaf.endswith((".dll", ".dylib")):
                output = (dest / "libs" if leaf.endswith(".dylib") else dest) / leaf
                output.parent.mkdir(exist_ok=True)
            else:
                continue
            with (pkg.extractfile(name) if isinstance(pkg, tarfile.TarFile) else pkg.open(name)) as src, output.open("wb") as dst:
                shutil.copyfileobj(src, dst)
            if leaf == binary: output.chmod(0o755)
        if not (found_binary and found_license):
            raise ValueError("Unvollständiges Paket: "+archive.name)
