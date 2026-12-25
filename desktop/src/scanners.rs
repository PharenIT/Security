// Optional engines only run on the bounded copy of selected source files.
use crate::{
    ast,
    checks::bounded,
    store::{clean, hash, Issue},
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const SKILLS:[(&str,&str,&str,&str);19]=[
 (ast::SKILL,"ast-grep","Zielursprung und temporäre Dateien","Prüft postMessage mit Ziel * in Webcode und tempfile.mktemp in Python."),
 ("ruff.crypto","Ruff","Python · Kryptografie","Prüft schwache Hashfunktionen, Chiffren, Schlüsselgrößen und unsichere Zufallsquellen."),
 ("ruff.tls","Ruff","Python · TLS","Prüft deaktivierte Zertifikatsprüfung, veraltete Protokolle und ungeschützte SSL-Konfiguration."),
 ("ruff.deserialize","Ruff","Python · Deserialisierung","Markiert sicherheitsrelevante pickle-, marshal- und YAML-Ladevorgänge."),
 ("ruff.process","Ruff","Python · Prozessaufrufe","Prüft Shell-Nutzung, Programmpfade und Startoptionen von Unterprozessen."),
 ("ruff.sql","Ruff","Python · SQL-Abfragen","Findet dynamisch zusammengesetzte SQL-Texte zur Prüfung auf Parameterbindung."),
 ("ruff.django","Ruff","Django · ORM und Ausgabe","Prüft rohe SQL-Ausdrücke im ORM (extra, RawSQL) und als sicher markierte HTML-Texte."),
 ("hadolint.docker","Hadolint","Docker · Build-Anweisungen","Prüft Dockerfile-Anweisungen und Shell-Code in RUN-Zeilen."),
 ("actionlint.workflow","actionlint","GitHub Actions · Syntax und Ausdrücke","Prüft Workflow-Struktur, Ausdrücke, Runner und Job-Verweise."),
 ("semgrep.code","Semgrep","Web-Code-Review","Verfolgt URL-Daten bis zur HTML-Ausgabe und prüft TLS- und Cookie-Optionen in JavaScript, TypeScript und Vue."),
 ("semgrep.django","Semgrep","Django · Zugriffsschutz","Listet Views ohne CSRF-Schutz, Endpunkte ohne Anmeldung, DEBUG-Modus und offene Hostlisten."),
 ("semgrep.settings","Semgrep","Django · Sicherheitseinstellungen","Prüft Einstellungen auf festen SECRET_KEY, ungeschützte Cookies, fehlendes HTTPS und abgeschaltete Passwortregeln."),
 ("semgrep.drf","Semgrep","DRF · Serializer und Berechtigungen","Listet Serializer mit allen Feldern, Views ohne Anmeldung oder Berechtigungsprüfung und AllowAny als Standard."),
 ("semgrep.client","Semgrep","Frontend · Daten im Browser","Prüft JavaScript und TypeScript auf Zugangsdaten im Web Storage und auf Code oder HTML, das zur Laufzeit aus Text entsteht."),
 ("semgrep.compose","Semgrep","Docker Compose · Laufzeit","Prüft Compose-Dateien auf Host-Rechte, den eingebundenen Docker-Socket und Images ohne feste Version."),
 ("semgrep.ci","Semgrep","GitHub-Actions-Review","Prüft Workflow-Dateien auf pauschale Schreibrechte und externe Actions ohne feste Commit-SHA."),
 ("zizmor.workflow","zizmor","Workflow-Berechtigungen","Prüft lokale GitHub-Actions-Workflows und Actions mit den Offline-Regeln von zizmor."),
 ("ruff.security","Ruff","Python-Sicherheitsregeln","Prüft Python mit den flake8-bandit-Regeln von Ruff. Einfache assert-Anweisungen sind ausgenommen."),
 ("gitleaks.secrets","Gitleaks","Secrets im Quellbaum","Prüft Textdateien mit den Gitleaks-Standardregeln auf Zugangsdaten. Befunde enthalten Regel und Fundstelle."),
];
fn executable(tool: &str) -> Option<PathBuf> {
    let file = if tool == "Semgrep" {
        "osemgrep".into()
    } else {
        tool.to_lowercase()
    };
    let file = format!("{file}{}", env::consts::EXE_SUFFIX);
    #[cfg(test)]
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tools/scanners")
        .join(if cfg!(windows) { "windows" } else { "macos" });
    #[cfg(not(test))]
    let dir = env::current_exe().ok()?.parent()?.join(if cfg!(windows) {
        "scanners"
    } else {
        "../Helpers"
    });
    let path = dir.join(file);
    path.is_file().then_some(path)
}
pub fn ast_available() -> bool {
    executable("ast-grep").is_some()
}
const TOOLS: [(&str, &str, &str); 7] = [
    (
        "ast-grep",
        "0.51.3",
        "Strukturelle Codemuster und eigene Projektregeln prüfen.",
    ),
    (
        "Hadolint",
        "2.15.1",
        "Dockerfiles auf Build-Fehler und riskante Standardwerte prüfen.",
    ),
    (
        "actionlint",
        "1.7.12",
        "Struktur und Ausdrücke von GitHub-Actions-Workflows prüfen.",
    ),
    (
        "Gitleaks",
        "8.30.1",
        "Zugangsdaten in Quelltext und Konfigurationsdateien finden.",
    ),
    (
        "Semgrep",
        "1.187.0",
        "TypeScript, Vue, Django und GitHub Actions mit lokalen Regeln prüfen.",
    ),
    (
        "Ruff",
        "0.15.16",
        "Python und Django mit den flake8-bandit-Regeln prüfen. Tests sind ausgenommen.",
    ),
    (
        "zizmor",
        "1.33.1",
        "Berechtigungen und Konfiguration von GitHub Actions offline prüfen.",
    ),
];
pub fn tools() -> Vec<Value> {
    TOOLS.iter().map(|(name,version,description)|json!({"name":name,"version":version,"description":description,"available":executable(name).is_some()})).collect()
}
pub fn tool_skills(tool: &str) -> Result<Vec<String>> {
    let keys: Vec<_> = SKILLS
        .iter()
        .filter(|s| s.1 == tool)
        .map(|s| s.0.to_owned())
        .collect();
    ensure!(!keys.is_empty(), "Unbekanntes Tool");
    Ok(keys)
}

pub fn accepts(key: &str, path: &Path) -> bool {
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
    let workflow = matches!(ext, "yaml" | "yml")
        && path
            .parent()
            .is_some_and(|p| p.ends_with(".github/workflows"));
    match key {
        ast::SKILL => ast::preset_file(path),
        "semgrep.code" | "semgrep.client" => matches!(
            ext,
            "js" | "jsx" | "ts" | "tsx" | "cjs" | "mjs" | "cts" | "mts" | "vue"
        ),
        "semgrep.django" | "semgrep.settings" | "semgrep.drf" => ext == "py",
        "semgrep.compose" => {
            matches!(ext, "yaml" | "yml")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.contains("compose"))
        }
        "semgrep.ci" | "actionlint.workflow" => workflow,
        "hadolint.docker" => path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            let n = n.to_ascii_lowercase();
            ["dockerfile", "containerfile"].iter().any(|&base| {
                n == base || n.starts_with(&format!("{base}.")) || n.ends_with(&format!(".{base}"))
            })
        }),
        k if k.starts_with("ruff.") => matches!(ext, "py" | "pyi"),
        "zizmor.workflow" => {
            workflow
                || path
                    .file_name()
                    .is_some_and(|n| n == "action.yml" || n == "action.yaml")
        }
        "gitleaks.secrets" => !matches!(
            path.file_name().and_then(|n| n.to_str()),
            Some(".ignore" | ".gitignore" | ".semgrepignore" | ".gitleaksignore")
        ),
        _ => false,
    }
}
fn ruff_rules(key: &str) -> &'static str {
    match key {
        "ruff.security" => "S",
        "ruff.crypto" => "S303,S304,S305,S311,S324,S505",
        "ruff.deserialize" => "S301,S302,S506",
        "ruff.sql" => "S608",
        "ruff.django" => "S308,S610,S611,S704",
        "ruff.tls" => "S501,S502,S503,S504",
        "ruff.process" => "S602,S603,S604,S605,S606,S607",
        _ => "",
    }
}
pub fn matches_ruff(key: &str, report: &str) -> bool {
    report.strip_prefix("Ruff · ").is_some_and(|rule| {
        ruff_rules(key)
            .split(',')
            .any(|s| !s.is_empty() && rule.starts_with(s))
    })
}
pub fn catalog() -> Vec<Value> {
    SKILLS.iter().map(|(id,tool,name,detail)|json!({"id":id,"name":name,"title":name,"engine":tool,"detail":detail,"available":executable(tool).is_some()})).collect()
}
pub fn external_id(key: &str) -> bool {
    key.starts_with("ast.custom.") || SKILLS.iter().any(|s| s.0 == key)
}

pub fn run_ast(work: &Path) -> Result<Vec<Issue>> {
    run_engine("ast-grep", &[], work, &[])
}

pub fn analyze(selected: &[String], work: &Path, custom: &[ast::Rule]) -> Result<Vec<Issue>> {
    let mut hits = vec![];
    for (tool, _, _) in TOOLS {
        if tool == "ast-grep" {
            if selected.iter().any(|k| k.starts_with("ast.")) {
                ast::prepare(work, selected, custom)?;
                let mut results = run_ast(work)?;
                for issue in &mut results {
                    if let Some(name) = ast::title(&issue.bericht, custom) {
                        issue.titel = name.into();
                        issue.massnahme = "Fundstelle anhand der Projektregel prüfen.".into();
                    }
                }
                hits.extend(results);
            }
            continue;
        }
        let skills = SKILLS
            .iter()
            .filter(|s| s.1 == tool && selected.iter().any(|v| v == s.0))
            .collect::<Vec<_>>();
        if skills.is_empty() {
            continue;
        }
        let files: Vec<_> = walkdir::WalkDir::new(work.join("source"))
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file() && skills.iter().any(|s| accepts(s.0, e.path())))
            .map(|e| e.into_path().strip_prefix(work).unwrap().to_path_buf())
            .collect();
        if files.is_empty() {
            continue;
        }
        if matches!(tool, "Hadolint" | "actionlint") {
            // Keep quoted argument paths below the Windows command-line limit.
            let mut start = 0;
            let mut length = 0;
            for (index, file) in files.iter().enumerate() {
                let size = file.as_os_str().len() + 4;
                ensure!(size < 24000, "Dateipfad überschreitet das Aufruflimit");
                if length + size > 24000 {
                    hits.extend(run_engine(tool, &skills, work, &files[start..index])?);
                    start = index;
                    length = 0;
                }
                length += size;
            }
            hits.extend(run_engine(tool, &skills, work, &files[start..])?);
        } else {
            hits.extend(run_engine(tool, &skills, work, &[])?);
        }
    }
    Ok(hits)
}
type Skill = (&'static str, &'static str, &'static str, &'static str);
fn run_engine(tool: &str, skills: &[&Skill], work: &Path, files: &[PathBuf]) -> Result<Vec<Issue>> {
    let binary = executable(tool).ok_or_else(|| {
        anyhow!("{tool} fehlt im App-Paket. Bitte Pharen Security neu installieren.")
    })?;
    let output = work.join(format!("{tool}.sarif"));
    // Hadolint asks Windows for this folder of the empty profile below and stops when it is missing.
    #[cfg(windows)]
    fs::create_dir_all(work.join("AppData/Roaming"))?;
    let mut cmd = Command::new(binary);
    cmd.current_dir(work)
        .env_clear()
        .env("HOME", work)
        .env("USERPROFILE", work)
        .env("LANG", "en_US.UTF-8")
        .env("PYTHONUTF8", "1")
        .env("PYTHONNOUSERSITE", "1")
        .env("PYTHONSAFEPATH", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for k in [
        "PATH",
        "TMPDIR",
        "TEMP",
        "TMP",
        "SystemRoot",
        "WINDIR",
        "SSL_CERT_FILE",
    ] {
        if let Some(v) = env::var_os(k) {
            cmd.env(k, v);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match tool {
        "ast-grep" => {
            cmd.args([
                "scan",
                "--config",
                "ast.yml",
                "--custom-languages",
                "ignore",
                "--format",
                "sarif",
                "--threads",
                "1",
            ]);
            for policy in ["hidden", "dot", "vcs", "parent", "global", "exclude"] {
                cmd.args(["--no-ignore", policy]);
            }
            cmd.arg("source").stdout(fs::File::create(&output)?);
        }
        "Hadolint" => {
            cmd.args(["--no-fail", "-f", "sarif"])
                .args(files)
                .stdout(fs::File::create(&output)?);
        }
        "actionlint" => {
            cmd.args(["-shellcheck=", "-pyflakes=", "-format", "{{json .}}"])
                .args(files)
                .stdout(fs::File::create(&output)?);
        }
        "Ruff" => {
            let selection = skills
                .iter()
                .map(|s| ruff_rules(s.0))
                .collect::<Vec<_>>()
                .join(",");
            cmd.args([
                "check",
                "--isolated",
                "--no-respect-gitignore",
                "--no-cache",
                "--no-fix",
                "--select",
                &selection,
                "--ignore",
                "S101",
                "--per-file-ignores",
                "**/tests/**:S,**/test/**:S,test_*.py:S,*_test.py:S,conftest.py:S",
                "--exit-zero",
                "--output-format",
                "sarif",
                "--output-file",
            ])
            .arg(&output)
            .arg("source");
        }
        "Gitleaks" => {
            let config = work.join("gitleaks.toml");
            // Vue script copies repeat lines Gitleaks already reads in the component file.
            fs::write(
                &config,
                "[extend]\nuseDefault = true\n[[allowlists]]\npaths = ['''\\.vue\\.script\\.ts$''']\n",
            )?;
            cmd.args([
                "dir",
                "source",
                "--no-banner",
                "--redact=100",
                "--exit-code=0",
                "--max-target-megabytes=1",
                "--timeout=240",
                "--config",
            ])
            .arg(config)
            .args(["--report-format=sarif", "--report-path"])
            .arg(&output);
        }
        "zizmor" => {
            cmd.args([
                "--offline",
                "--no-config",
                "--no-exit-codes",
                "--strict-collection",
                "--format",
                "sarif",
                "--no-progress",
                "./source",
            ])
            .stdout(fs::File::create(&output)?);
        }
        _ => {
            cmd.args([
                "scan",
                "--experimental",
                "--oss-only",
                "--metrics=off",
                "--disable-version-check",
                "--no-git-ignore",
                "--no-rewrite-rule-ids",
                "--strict",
                "--jobs=1",
                "--timeout=5",
                "--sarif",
            ])
            .stdout(fs::File::create(&output)?);
            for s in skills {
                let (name, rules) = match s.0 {
                    "semgrep.code" => ("code.yml", include_str!("../rules/code.yml")),
                    "semgrep.ci" => ("ci.yml", include_str!("../rules/workflows.yml")),
                    "semgrep.django" => ("django.yml", include_str!("../rules/django.yml")),
                    "semgrep.settings" => ("settings.yml", include_str!("../rules/settings.yml")),
                    "semgrep.drf" => ("drf.yml", include_str!("../rules/drf.yml")),
                    "semgrep.client" => ("client.yml", include_str!("../rules/client.yml")),
                    "semgrep.compose" => ("compose.yml", include_str!("../rules/compose.yml")),
                    _ => bail!("Unbekannte Semgrep-Regelgruppe"),
                };
                let config = work.join(name);
                fs::write(&config, rules)?;
                cmd.arg("--config").arg(config);
            }
            cmd.arg("source");
        }
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("{tool} konnte nicht starten"))?;
    let start = Instant::now();
    let findings_exit = loop {
        if let Some(status) = child.try_wait()? {
            #[cfg(windows)]
            if tool == "ast-grep" && status.code() == Some(0xc0000135u32 as i32) {
                bail!("Microsoft Visual C++ x64-Laufzeit fehlt. VC_redist.x64.exe im Scanner-Ordner öffnen und erneut prüfen.");
            }
            ensure!(
                status.success() || (tool == "actionlint" && status.code() == Some(1)),
                "{tool} meldet einen Fehler ({status}). Lauf nicht abgeschlossen."
            );
            break !status.success();
        }
        if start.elapsed() > Duration::from_secs(300)
            || fs::metadata(&output).is_ok_and(|m| m.len() > 8_000_000)
        {
            #[cfg(unix)]
            {
                let _ = Command::new("/bin/kill")
                    .args(["-KILL", &format!("-{}", child.id())])
                    .status();
            }
            #[cfg(windows)]
            if let Some(win) = env::var_os("SystemRoot") {
                let _ = Command::new(PathBuf::from(win).join("System32/taskkill.exe"))
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .output();
            }
            let _ = child.kill();
            let _ = child.wait();
            bail!("{tool} hat das Zeit- oder Ausgabelimit erreicht.");
        }
        thread::sleep(Duration::from_millis(50))
    };
    let bytes = bounded(&output, 8_000_000)
        .with_context(|| format!("{tool} lieferte keinen lesbaren Bericht"))?;
    let rows = if tool == "actionlint" {
        let input: Option<Vec<Value>> = serde_json::from_slice(&bytes)?;
        let results=input.unwrap_or_default().into_iter().map(|d|json!({
                "ruleId":d["kind"],"message":{"text":d["message"]},"level":"warning",
                "locations":[{"physicalLocation":{"artifactLocation":{"uri":d["filepath"]},"region":{"startLine":d["line"],"startColumn":d["column"]}}}]
            })).collect::<Vec<_>>();
        sarif(
            &serde_json::to_vec(&json!({"version":"2.1.0","runs":[{"results":results}]}))?,
            tool,
            Some(work),
        )?
    } else {
        sarif(&bytes, tool, Some(work))?
    };
    ensure!(
        !findings_exit || !rows.is_empty(),
        "{tool} hat die Analyse ohne auswertbare Befunde abgebrochen."
    );
    Ok(rows)
}
fn location(raw: &str, work: Option<&Path>) -> String {
    let decoded = tauri::Url::parse(raw)
        .ok()
        .and_then(|u| u.to_file_path().ok());
    let normalized = decoded
        .as_deref()
        .unwrap_or_else(|| Path::new(raw))
        .to_string_lossy()
        .replace('\\', "/");
    if let Some(w) = work {
        let absolute = w.join("source").to_string_lossy().replace('\\', "/");
        let rel = normalized
            .trim_start_matches("//?/")
            .strip_prefix(&format!("{}/", absolute.trim_start_matches("//?/")))
            .unwrap_or_else(|| {
                normalized
                    .trim_start_matches("./")
                    .strip_prefix("source/")
                    .unwrap_or(&normalized)
            });
        // Findings in a Vue script copy belong to the component it was cut from.
        return clean(
            rel.strip_suffix(".script.ts")
                .filter(|v| v.ends_with(".vue"))
                .unwrap_or(rel),
        );
    }
    clean(&normalized)
}
pub fn sarif(bytes: &[u8], source: &str, work: Option<&Path>) -> Result<Vec<Issue>> {
    let log: Value = serde_json::from_slice(bytes)?;
    ensure!(log["version"] == "2.1.0", "SARIF 2.1.0 erwartet");
    let mut rows = BTreeMap::new();
    for run in log["runs"].as_array().context("SARIF-Runs fehlen")? {
        let driver = &run["tool"]["driver"];
        let rules = driver["rules"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        ensure!(
            !run["invocations"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v["executionSuccessful"] == false
                    || v["toolExecutionNotifications"]
                        .as_array()
                        .is_some_and(|n| n.iter().any(|e| e["level"] == "error")))),
            "{source} meldet eine fehlgeschlagene Analyse"
        );
        let results = if run.get("results").is_none() {
            continue;
        } else {
            run["results"]
                .as_array()
                .context("SARIF-Ergebnisse ungültig")?
        };
        for hit in results {
            if hit["kind"].as_str().unwrap_or("fail") != "fail" {
                continue;
            }
            let id = hit["ruleId"].as_str();
            let definition = hit["ruleIndex"]
                .as_u64()
                .and_then(|i| rules.get(i as usize))
                .filter(|r| id.is_none_or(|s| r["id"] == s))
                .or_else(|| id.and_then(|s| rules.iter().find(|r| r["id"] == s)));
            let rule = id
                .or_else(|| definition.and_then(|r| r["id"].as_str()))
                .unwrap_or("SARIF");
            let level = hit["level"]
                .as_str()
                .or_else(|| definition.and_then(|r| r["defaultConfiguration"]["level"].as_str()))
                .unwrap_or("warning");
            let loc = &hit["locations"][0]["physicalLocation"];
            let path = location(
                loc["artifactLocation"]["uri"]
                    .as_str()
                    .unwrap_or("ohne Position"),
                work,
            );
            let line = loc["region"]["startLine"].as_u64();
            let msg = hit["message"]["text"]
                .as_str()
                .or_else(|| hit["message"]["markdown"].as_str())
                .unwrap_or(rule);
            let fp = ["fingerprints", "partialFingerprints"]
                .iter()
                .find_map(|k| hit[k].as_object().filter(|v| !v.is_empty()))
                .map(serde_json::to_string)
                .transpose()?;
            let local = work.is_some();
            // Some engines emit identical fingerprints for repeated matches in a single file.
            let identity = if local && line.is_none() && crate::addons::named(source).is_some() {
                format!("{rule}|{path}|{msg}")
            } else if local {
                format!("{rule}|{path}|{}", loc["region"])
            } else {
                format!(
                    "{rule}|{path}|{}",
                    fp.unwrap_or_else(|| format!("{msg}|{}", loc["region"]))
                )
            };
            let mut issue = Issue {
                id: hash(identity.as_bytes())[..16].into(),
                bericht: if local {
                    format!("{source} · {rule}")
                } else {
                    format!("SARIF · {rule}")
                },
                titel: if local && source == "Gitleaks" {
                    format!("Mögliches Geheimnis · {rule}")
                } else {
                    clean(msg)
                },
                schweregrad: match level {
                    "error" => "Hoch",
                    "warning" => "Mittel",
                    _ => "Hinweis",
                }
                .into(),
                zustand: "Zur Sichtung".into(),
                kategorie: String::new(),
                quelle: if local { path.clone() } else { source.into() },
                berichtstag: if local {
                    crate::store::now()
                } else {
                    String::new()
                },
                detailseite: 0,
                evidenz: format!(
                    "{} · {rule} · {path}{}",
                    driver["name"].as_str().unwrap_or(source),
                    line.map(|l| format!(" · Zeile {l}")).unwrap_or_default()
                ),
                massnahme: if local {
                    match source {
                        "Gitleaks"=>"Fundstelle prüfen, bestätigte Zugangsdaten rotieren und aus dem Quellbaum entfernen.".into(),
                        "Semgrep"=>clean(msg),
                        _=>definition.and_then(|r|r["fullDescription"]["text"].as_str()).map(clean).unwrap_or_else(||clean(msg)),
                    }
                } else {
                    String::new()
                },
                nachtest: if local {
                    format!("Nach der Korrektur dieselbe Prüfung starten und die Fundstelle für {rule} vergleichen.")
                } else {
                    String::new()
                },
            };
            issue.validate()?;
            rows.insert(issue.key(), issue);
            ensure!(rows.len() <= 10000, "Mehr als 10.000 SARIF-Befunde");
        }
    }
    Ok(rows.into_values().collect())
}

pub fn osv(report: &Value, source: &str) -> Result<Vec<Issue>> {
    let mut rows = BTreeMap::new();
    for group in report["results"]
        .as_array()
        .context("OSV-Ergebnisse fehlen")?
    {
        let path = group["source"]["path"]
            .as_str()
            .context("OSV-Quelldatei fehlt")?;
        for entry in group["packages"].as_array().context("OSV-Pakete fehlen")? {
            let pkg = &entry["package"];
            let name = pkg["name"].as_str().context("OSV-Paketname fehlt")?;
            let version = pkg["version"].as_str().unwrap_or("");
            // OSV also lists packages with no known advisories.
            let Some(vulns) = entry.get("vulnerabilities") else {
                continue;
            };
            for vuln in vulns.as_array().context("OSV-Advisories ungültig")? {
                let id = vuln["id"].as_str().context("OSV-Advisory-ID fehlt")?;
                let severity = vuln["database_specific"]["severity"].as_str().unwrap_or("");
                let score = entry["groups"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|g| {
                        g["ids"]
                            .as_array()
                            .is_some_and(|ids| ids.iter().any(|x| x == id))
                    })
                    .filter_map(|g| {
                        g["max_severity"]
                            .as_f64()
                            .or_else(|| g["max_severity"].as_str()?.parse().ok())
                    })
                    .fold(0.0_f64, f64::max);
                let level = match severity {
                    "CRITICAL" => "Kritisch",
                    "HIGH" => "Hoch",
                    "MODERATE" | "MEDIUM" => "Mittel",
                    "LOW" => "Niedrig",
                    _ if score >= 9.0 => "Kritisch",
                    _ if score >= 7.0 => "Hoch",
                    _ if score >= 4.0 => "Mittel",
                    _ if score > 0.0 => "Niedrig",
                    _ => "Hinweis",
                };
                let mut issue=Issue{
                    id:format!("{id} · {} · {name} {version}",pkg["ecosystem"].as_str().unwrap_or("")),
                    bericht:"OSV-Scanner".into(),titel:format!("{name} {version} · {id}"),
                    schweregrad:level.into(),zustand:"Zur Sichtung".into(),kategorie:"K-031".into(),
                    quelle:path.into(),berichtstag:String::new(),detailseite:0,
                    evidenz:format!("{source} · {id} · {}",vuln["summary"].as_str().unwrap_or("Paket im OSV-Bericht aufgeführt")),
                    massnahme:format!("Für {id} die betroffenen Versionsbereiche und eine korrigierte Paketversion prüfen."),
                    nachtest:"Lockfile erneut mit OSV-Scanner prüfen und den aktuellen Bericht vergleichen.".into(),
                };
                issue.validate()?;
                rows.insert(issue.key(), issue);
                ensure!(rows.len() <= 10000, "Mehr als 10.000 OSV-Befunde");
            }
        }
    }
    Ok(rows.into_values().collect())
}
