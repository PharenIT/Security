"""Run the installed static analyzer against the filtered read-only source tree."""

import json
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote

ROOT = Path("/src")
OUT = Path("/tmp/report")
LIMIT = 8_000_000
files = sorted(p for p in ROOT.rglob("*") if p.is_file())
results = []
sbom = None


def run(*args, codes=(0,), cwd="/opt/pharen"):
    # File-backed output keeps even verbose upstream tools inside the tmpfs limit.
    with open("/tmp/stdout", "wb") as stdout, open("/tmp/stderr", "wb") as err:
        proc = subprocess.run(args, cwd=cwd, stdout=stdout, stderr=err)
    if proc.returncode not in codes:
        msg = Path("/tmp/stderr").read_bytes()[-1200:].decode(errors="replace")
        raise ValueError(f"{Path(args[0]).name} (Exit {proc.returncode}): {msg}")
    return read(Path("/tmp/stdout"))


def read(path):
    if path.stat().st_size > LIMIT:
        raise ValueError("Bericht überschreitet 8 MB")
    return path.read_text(errors="replace")


def source(value, fallback):
    s = (
        unquote(str(value or ""))
        .removeprefix("file://")
        .removeprefix("/src/")
        .removeprefix("./")
    )
    if not s or s.startswith("/") or ".." in Path(s).parts:
        s = str(fallback).removeprefix("/src/")
    return "source/" + s


def finding(rule, msg, path, level="warning", line=None, col=None, fallback="Projekt"):
    loc = {"artifactLocation": {"uri": source(path, fallback)}}
    if line:
        loc["region"] = {"startLine": int(line), "startColumn": max(1, int(col or 1))}
    results.append(
        {
            "ruleId": str(rule),
            "message": {"text": str(msg)},
            "level": level,
            "locations": [{"physicalLocation": loc}],
        }
    )
    if len(results) > 10000:
        raise ValueError("Mehr als 10.000 Befunde")


def sarif(raw, fallback="Projekt", base=ROOT):
    report = json.loads(raw)
    if report.get("version") != "2.1.0" or not isinstance(report.get("runs"), list):
        raise ValueError("SARIF-Bericht fehlt")
    for batch in report["runs"]:
        if any(
            v.get("executionSuccessful") is False for v in batch.get("invocations", [])
        ):
            raise ValueError("Scanner meldet unvollständige Prüfung")
        for hit in batch.get("results", []):
            loc = (hit.get("locations") or [{}])[0].get("physicalLocation", {})
            path = loc.get("artifactLocation", {}).get("uri", "")
            if path and not path.startswith(("file:", "/")):
                path = base / unquote(path)
            reg = loc.get("region", {})
            finding(
                hit.get("ruleId", "Review"),
                hit["message"]["text"],
                path,
                hit.get("level", "warning"),
                reg.get("startLine"),
                reg.get("startColumn"),
                fallback,
            )


def anchors(name):
    found = [p for p in files if p.name == name]
    if not found:
        raise ValueError(f"{name} fehlt im Prüfbereich")
    return found


def scan(k):
    global sbom
    if k == "bandit":
        doc = json.loads(
            run("bandit", "-r", "-q", "-f", "json", "--exit-zero", str(ROOT))
        )
        if doc.get("errors"):
            raise ValueError("Bandit konnte Quelldateien nicht analysieren")
        for h in doc["results"]:
            finding(
                h["test_id"],
                h["issue_text"],
                h["filename"],
                {"HIGH": "error", "LOW": "note"}.get(h["issue_severity"], "warning"),
                h["line_number"],
                h.get("col_offset", 0) + 1,
            )
    elif k == "shellcheck":
        for h in json.loads(
            run("shellcheck", "--norc", "--format=json", *files, codes=(0, 1))
        ):
            finding(
                "SC" + str(h["code"]),
                h["message"],
                h["file"],
                {"error": "error", "warning": "warning"}.get(h["level"], "note"),
                h["line"],
                h["column"],
            )
    elif k == "eslint-security":
        doc = json.loads(
            run(
                "/opt/pharen/node_modules/.bin/eslint",
                "--no-eslintrc",
                "--no-inline-config",
                "--no-ignore",
                "-c",
                "/opt/pharen/eslint.cjs",
                "-f",
                "json",
                *files,
                codes=(0, 1),
            )
        )
        for row in doc:
            for h in row["messages"]:
                finding(
                    h.get("ruleId") or "parse",
                    h["message"],
                    row["filePath"],
                    "warning",
                    h.get("line"),
                    h.get("column"),
                )
    elif k == "osv":
        sarif(
            run(
                "osv-scanner",
                "scan",
                "source",
                "--format",
                "sarif",
                "--recursive",
                str(ROOT),
                codes=(0, 1),
            ),
            files[0],
        )
    elif k == "pip-audit":
        for req in anchors("requirements.txt"):
            for line in req.read_text().splitlines():
                line = line.split("#", 1)[0].strip()
                if line and not re.fullmatch(r"[\w.-]+==[\w.!+-]+", line, re.ASCII):
                    raise ValueError(
                        "pip-audit benötigt ein requirements.txt mit Name==Version je Zeile"
                    )
            doc = json.loads(
                run(
                    "pip-audit",
                    "--disable-pip",
                    "--no-deps",
                    "--progress-spinner",
                    "off",
                    "-f",
                    "json",
                    "-r",
                    req,
                    codes=(0, 1),
                )
            )
            for dep in doc["dependencies"]:
                if "skip_reason" in dep:
                    raise ValueError(dep["skip_reason"])
                for v in dep["vulns"]:
                    finding(v["id"], f"{dep['name']} {dep['version']} · {v['id']}", req)
    elif k == "trivy":
        sarif(
            run(
                "trivy",
                "fs",
                "--skip-version-check",
                "--disable-telemetry",
                "--scanners",
                "vuln,misconfig",
                "--format",
                "sarif",
                str(ROOT),
            ),
            files[0],
        )
    elif k == "syft":
        sbom = json.loads(run("syft", "scan", "dir:/src", "-o", "cyclonedx-json"))
        if sbom.get("bomFormat") != "CycloneDX":
            raise ValueError("CycloneDX-Bericht fehlt")
    elif k == "grype":
        bom = [p for p in files if p.name.endswith(".cdx.json")]
        for target in ["sbom:" + str(p) for p in bom] if bom else ["dir:/src"]:
            doc = json.loads(run("grype", target, "-o", "json"))
            for h in doc["matches"]:
                v = h["vulnerability"]
                p = h["artifact"]
                loc = (p.get("locations") or [{}])[0]
                finding(
                    v["id"],
                    f"{p['name']} {p['version']} · {v['id']}",
                    loc.get("path", "").removeprefix("/"),
                    "error" if v["severity"] in ("Critical", "High") else "warning",
                    fallback=files[0],
                )
    else:
        raise ValueError("Unbekanntes Tool")


if __name__ == "__main__":
    scan(sys.argv[1])
    print(
        json.dumps(
            {"version": "2.1.0", "runs": [{"results": results}], "sbom": sbom},
            ensure_ascii=False,
        )
    )
