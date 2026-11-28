use crate::{ast, store::*};
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Datelike, Days, LocalResult, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use walkdir::WalkDir;

pub fn bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= max,
        "Nur reguläre Dateien bis zum Größenlimit erlaubt"
    );
    let mut bytes = vec![];
    fs::File::open(path)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= max, "Datei zu groß");
    Ok(bytes)
}
struct Rule(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const TOKEN: Rule = Rule(
    "secret.literal",
    "K-027",
    "Hoch",
    "Mögliches Geheimnis im Quelltext",
    "Fundstelle lokal prüfen, Zugang bei Bedarf rotieren und aus dem Code entfernen.",
);
const EVAL: Rule = Rule(
    "js.eval",
    "K-057",
    "Mittel",
    "Direkter eval-Aufruf",
    "Dynamische Auswertung durch einen Parser mit begrenzter Grammatik ersetzen.",
);
const QUALITY: Rule = Rule(
    "quality.trailing",
    "",
    "Hinweis",
    "Leerzeichen am Zeilenende",
    "Formatierung der Datei korrigieren.",
);
const MOBILE: Rule = Rule(
    "mobile.cleartext",
    "K-028",
    "Mittel",
    "Klartextverkehr ausdrücklich erlaubt",
    "Transportausnahme fachlich prüfen und auf nötige Ziele begrenzen.",
);
const NETWORK: Rule = Rule(
    "inventory.cleartext",
    "K-038",
    "Mittel",
    "Klartextdienst im Inventarexport",
    "Dienstverantwortliche und verschlüsselte Alternative prüfen.",
);
const AI: Rule = Rule(
    "ai.tool_wildcard",
    "K-058",
    "Hoch",
    "Unbegrenzte Werkzeugfreigabe im Manifest",
    "Werkzeuge einzeln und für die Rolle begrenzt freigeben.",
);
const VUE: Rule = Rule(
    "vue.html",
    "K-010",
    "Mittel",
    "v-html in Vue-Vorlage",
    "Herkunft des Inhalts prüfen. Textausgabe nutzen oder HTML vorher bereinigen.",
);
const RULES: [Rule; 7] = [TOKEN, EVAL, VUE, QUALITY, MOBILE, NETWORK, AI];
pub static CATALOG: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/security-catalog.json"))
        .expect("valid bundled security catalog")
});
pub(crate) fn project_entry(e: &walkdir::DirEntry) -> bool {
    e.depth() == 0
        || !matches!(
            e.file_name().to_str(),
            Some(
                ".git"
                    | "node_modules"
                    | "target"
                    | "build"
                    | "dist"
                    | ".venv"
                    | ".idea"
                    | ".ssh"
                    | ".aws"
                    | ".codex"
            )
        )
}
/// Regular files of a project. Git decides what belongs to it (tracked files plus new ones that
/// are not ignored); folders without Git are walked without build output and key folders.
// ponytail: uses the git on PATH and trusts its ignore rules. Without git the walk also reads
// ignored folders; bundle a git library if that ever matters.
pub(crate) fn project_files(root: &Path) -> Box<dyn Iterator<Item = PathBuf>> {
    if root.ancestors().any(|d| d.join(".git").exists()) {
        let mut git = Command::new("git");
        git.args(["-c", "core.fsmonitor=false", "-C"])
            .arg(root)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            git.creation_flags(0x08000000);
        }
        if let Some(out) = git.output().ok().filter(|o| o.status.success()) {
            let files: Vec<_> = out
                .stdout
                .split(|b| *b == 0)
                .filter_map(|n| std::str::from_utf8(n).ok().filter(|n| !n.is_empty()))
                .map(|n| root.join(n))
                .collect();
            // Git also lists deleted files, links and submodule folders.
            return Box::new(
                files
                    .into_iter()
                    .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file())),
            );
        }
    }
    Box::new(
        WalkDir::new(root)
            .follow_links(false)
            .max_depth(25)
            .into_iter()
            .filter_entry(project_entry)
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(walkdir::DirEntry::into_path),
    )
}
/// Blanks everything outside the script blocks so TypeScript engines report the original lines.
pub(crate) fn vue_script(body: &str) -> String {
    let mut inside = false;
    body.lines()
        .map(|line| {
            let tag = line.trim_start();
            if tag.starts_with("<script") || tag.starts_with("</script") {
                inside = tag.starts_with("<script");
                return "";
            }
            if inside {
                line
            } else {
                ""
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
pub fn recommendations(root: &str) -> Vec<String> {
    if root.is_empty() {
        return vec![];
    }
    let mut found = std::collections::BTreeSet::new();
    let clock = Instant::now();
    for path in project_files(Path::new(root)).take(60000) {
        if clock.elapsed() > Duration::from_secs(2) {
            break;
        }
        for tool in crate::addons::packages() {
            let name = tool["name"].as_str().unwrap();
            if !found.contains(name) && crate::addons::accepts(tool, &path) {
                found.insert(name);
            }
        }
        for (key, engine, _, _) in crate::scanners::SKILLS {
            if found.contains(engine) || !crate::scanners::accepts(key, &path) {
                continue;
            }
            found.insert(engine);
        }
    }
    found.into_iter().map(str::to_owned).collect()
}
pub fn project_skills(custom: &[ast::Rule]) -> Vec<Value> {
    let mut all = skills();
    all.extend(custom.iter().map(ast::Rule::entry));
    all
}
pub fn selection(name: &str, custom: &[ast::Rule]) -> Result<Vec<String>> {
    if let Some(id) = name.strip_prefix("skill:") {
        ensure!(
            project_skills(custom).iter().any(|s| s["id"] == id),
            "Unbekannter Skill"
        );
        Ok(vec![id.into()])
    } else if let Some(id) = name.strip_prefix("profile:") {
        serde_json::from_value(CATALOG["profiles"][id]["skills"].clone())
            .map_err(|_| anyhow::anyhow!("Unbekanntes Agent-Profil"))
    } else {
        if let Some(t) = crate::addons::named(name) {
            return Ok(vec![crate::addons::key(t)]);
        }
        let mut keys = crate::scanners::tool_skills(name)?;
        if name == "ast-grep" {
            keys.extend(custom.iter().map(ast::Rule::key));
        }
        Ok(keys)
    }
}
pub fn skills() -> Vec<Value> {
    RULES
        .iter()
        .map(|r| json!({"id":r.0,"title":r.3,"severity":r.2,"detail":r.4,"engine":"Integriert","available":true}))
        .chain(crate::scanners::catalog()).chain(crate::addons::skills())
        .collect()
}
#[cfg(test)]
pub fn scan(root: &Path) -> Result<(Vec<Issue>, Value)> {
    scan_selected(root, None, &[])
}
fn scan_selected(
    root: &Path,
    selected: Option<&[String]>,
    custom: &[ast::Rule],
) -> Result<(Vec<Issue>, Value)> {
    let accepts = |key: &str, path: &Path| {
        crate::scanners::accepts(key, path) || ast::custom_file(key, path, custom)
    };
    let enabled = |rule: &Rule| selected.is_none_or(|s| s.iter().any(|k| k == rule.0));

    ensure!(
        !fs::symlink_metadata(root)?.is_symlink() && root.is_dir(),
        "Quellordner fehlt oder ist ein Verweis"
    );
    let root = root.canonicalize()?;
    let staging =
        if selected.is_some_and(|keys| keys.iter().any(|k| crate::scanners::external_id(k))) {
            let temp = tempfile::tempdir()?;
            fs::create_dir(temp.path().join("source"))?;
            Some(temp)
        } else {
            None
        };
    let work = staging
        .as_ref()
        .map(|t| t.path().canonicalize())
        .transpose()?;
    let mut hits = BTreeMap::new();
    let mut files = 0;
    let mut ignored = 0;
    let mut bytes = 0;
    let mut incomplete = false;
    let clock = Instant::now();
    for path in project_files(&root) {
        if files >= 50_000 || bytes >= 512_000_000 || clock.elapsed() > Duration::from_secs(120) {
            incomplete = true;
            break;
        }
        if work.as_deref().is_some_and(|w| path.starts_with(w)) {
            continue;
        }
        let path = path.as_path();
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let script = matches!(ext, "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "vue");
        let extra = selected.is_some_and(|keys| keys.iter().any(|key| accepts(key, path)));
        if !(script
            || matches!(
                ext,
                "py" | "swift" | "json" | "xml" | "plist" | "toml" | "yaml" | "yml"
            )
            || extra)
        {
            continue;
        }
        if selected.is_some_and(|keys| {
            !keys.iter().any(|k| match k.as_str() {
                "js.eval" => script,
                "vue.html" => ext == "vue",
                "mobile.cleartext" => matches!(name, "AndroidManifest.xml" | "Info.plist"),
                "inventory.cleartext" => name == "inventory.json",
                "ai.tool_wildcard" => name == "tool-manifest.json",
                "quality.trailing" | "secret.literal" => true,
                _ => accepts(k, path),
            })
        }) {
            continue;
        }
        let Ok(data) = bounded(path, 1_000_000) else {
            ignored += 1;
            continue;
        };
        let Ok(body) = std::str::from_utf8(&data) else {
            ignored += 1;
            continue;
        };
        if body.contains('\0') {
            ignored += 1;
            continue;
        }
        bytes += data.len();
        files += 1;
        if let Some(work) = &work {
            let dest = work.join("source").join(path.strip_prefix(&root)?);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::write(&dest, &data)?;
            if ext == "vue" {
                fs::write(dest.with_extension("vue.script.ts"), vue_script(body))?;
            }
        }
        let rel = clean(
            &path
                .strip_prefix(&root)?
                .to_string_lossy()
                .replace('\\', "/"),
        );
        let mut add = |rule: &Rule, location: String| {
            let key = format!("{}|{rel}", rule.0);
            hits.entry(key).or_insert_with(||Issue{id:rule.0.into(),bericht:"Lokale Prüfung".into(),titel:rule.3.into(),schweregrad:rule.2.into(),zustand:"Zur Sichtung".into(),kategorie:rule.1.into(),quelle:rel.clone(),berichtstag:now(),detailseite:0,evidenz:format!("Regel {} v1 · {} · SHA-256 {}",rule.0,location,hash(&data)),massnahme:rule.4.into(),nachtest:"Gleichen Ordner und dieselbe Regel erneut prüfen und die Fundstelle vergleichen.".into()});
        };
        for (n, line) in body.lines().enumerate() {
            if enabled(&TOKEN) && SECRET.is_match(line) {
                add(&TOKEN, format!("Zeile {}", n + 1))
            }
            if enabled(&EVAL) && script && line.contains("eval(") {
                add(&EVAL, format!("Zeile {}", n + 1))
            }
            if enabled(&VUE) && ext == "vue" && line.contains("v-html") {
                add(&VUE, format!("Zeile {}", n + 1))
            }
            if enabled(&QUALITY) && line.ends_with([' ', '\t']) {
                add(&QUALITY, format!("Zeile {}", n + 1))
            }
            if enabled(&MOBILE)
                && name == "AndroidManifest.xml"
                && line.contains("android:usesCleartextTraffic=\"true\"")
            {
                add(&MOBILE, format!("Zeile {}", n + 1))
            }
        }
        if enabled(&MOBILE)
            && name == "Info.plist"
            && body
                .split_whitespace()
                .collect::<String>()
                .contains("<key>NSAllowsArbitraryLoads</key><true/>")
        {
            add(&MOBILE, "Info.plist · NSAllowsArbitraryLoads".into())
        }
        if (enabled(&NETWORK) && name == "inventory.json")
            || (enabled(&AI) && name == "tool-manifest.json")
        {
            match serde_json::from_str::<Value>(body) {
                Ok(v) if name == "inventory.json" && v["services"].is_array() => {
                    if v["services"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|s| matches!(s["protocol"].as_str(), Some("telnet" | "ftp")))
                    {
                        add(&NETWORK, "services[].protocol".into())
                    }
                }
                Ok(v) if name == "tool-manifest.json" && v["allowed_tools"].is_array() => {
                    if v["allowed_tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|s| s == "*")
                    {
                        add(&AI, "allowed_tools[]".into())
                    }
                }
                _ => ignored += 1,
            }
        }
    }
    if let (Some(work), Some(keys)) = (work, selected) {
        for issue in crate::scanners::analyze(keys, &work, custom)? {
            hits.insert(issue.key(), issue);
        }
    }
    Ok((
        hits.into_values().collect(),
        json!({"dateien":files,"uebersprungen":ignored,"limit":incomplete,"regeln":selected.map_or(RULES.len(), |s|s.len())}),
    ))
}
pub fn run(c: &mut Connection, p: i64, occurrence: Option<String>) -> Result<String> {
    run_agent(c, p, occurrence, None)
}
pub fn run_agent(
    c: &mut Connection,
    p: i64,
    occurrence: Option<String>,
    agent: Option<i64>,
) -> Result<String> {
    run_selected(c, p, occurrence, agent, None, None)
}
pub fn fail(c: &mut Connection, p: i64, id: i64, name: &str, e: &anyhow::Error) -> Result<()> {
    let tx = c.transaction()?;
    tx.execute(
        "UPDATE scans SET last_run=?,hits=NULL WHERE id=?",
        params![now(), id],
    )?;
    log(&tx, p, &format!("{name} · Fehlgeschlagen · {e}"))?;
    tx.commit()?;
    Ok(())
}
/// Runs every skill of the scan's agents in one pass, for a pentest followed by the review.
/// A failed run is recorded on the scan.
pub fn run_scan(c: &mut Connection, p: i64, id: i64) -> Result<String> {
    let (name, root, kind): (String, Option<String>, String) = c
        .query_row(
            "SELECT s.name,p.root,s.kind FROM scans s JOIN projects p ON p.id=s.p WHERE s.p=? AND s.id=?",
            params![p, id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .context("Prüfung fehlt")?;
    ensure!(root.is_some(), "Zuerst Prüfbereich wählen");
    let result = if kind == "pentest" {
        match crate::pentest::claim(c, p, id, false) {
            Ok(job) => return crate::pentest::execute(c, job),
            // A due date that meets a run in progress is not a failed scan.
            Err(e) if e.to_string() == crate::pentest::BUSY => return Err(e),
            Err(e) => Err(e),
        }
    } else {
        run_selected(c, p, None, None, None, Some(id))
    };
    if let Err(e) = &result {
        fail(c, p, id, &name, e)?;
    }
    result
}
pub fn run_selected(
    c: &mut Connection,
    p: i64,
    occurrence: Option<String>,
    agent: Option<i64>,
    tool: Option<&str>,
    scan: Option<i64>,
) -> Result<String> {
    let configuration = |db: &Connection| -> Result<(String, Option<String>)> {
        Ok(db.query_row(
            "SELECT p.root,CASE WHEN ?3 IS NULL THEN a.skills ELSE (SELECT json_group_array(v) FROM (SELECT DISTINCT k.value v FROM scans s,json_each(s.agents) i,agents g,json_each(g.skills) k WHERE s.id=?3 AND s.p=?2 AND g.id=i.value AND g.p=?2 ORDER BY 1)) END FROM projects p LEFT JOIN agents a ON a.p=p.id AND a.id=?1 WHERE p.id=?2 AND (?1 IS NULL OR a.id IS NOT NULL)",
            params![agent,p,scan], |r| Ok((r.get(0)?,r.get(1)?)))?)
    };
    if let Some(ref date) = occurrence {
        let done: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM occurrences WHERE p=? AND date=?)",
            params![p, date],
            |r| r.get(0),
        )?;
        if done {
            return Ok("Termin bereits verarbeitet".into());
        }
    }
    let config = configuration(c)?;
    let custom = ast::project_rules(c, p)?;
    let selected = if let Some(tool) = tool {
        Some(selection(tool, &custom)?)
    } else {
        config
            .1
            .as_deref()
            .map(serde_json::from_str::<Vec<String>>)
            .transpose()?
    };
    let native = selected.as_ref().map(|keys| {
        keys.iter()
            .filter(|k| !k.starts_with("oss."))
            .cloned()
            .collect::<Vec<_>>()
    });
    let root = Path::new(&config.0);
    let (mut items, mut stats) = if native.as_ref().is_some_and(Vec::is_empty) {
        (vec![], json!({"dateien":0,"uebersprungen":0,"limit":false}))
    } else {
        scan_selected(root, native.as_deref(), &custom)?
    };
    let mut sbom = None;
    let mut package_scans = 0;
    for key in selected.iter().flatten().filter(|k| k.starts_with("oss.")) {
        let tool = crate::addons::packages()
            .iter()
            .find(|t| crate::addons::key(t) == *key)
            .ok_or_else(|| anyhow::anyhow!("Unbekanntes Tool-Paket"))?;
        let result = crate::addons::scan(c, root, tool)?;
        stats["dateien"] = json!(stats["dateien"].as_u64().unwrap_or(0) + result.files as u64);
        stats["uebersprungen"] =
            json!(stats["uebersprungen"].as_u64().unwrap_or(0) + result.skipped as u64);
        stats["limit"] = json!(stats["limit"] == true || result.limited);
        items.extend(result.issues);
        if result.sbom.is_some() {
            sbom = result.sbom;
        }
        package_scans += 1;
    }
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(
        configuration(&tx)? == config
            && (!selected
                .as_ref()
                .is_some_and(|keys| keys.iter().any(|k| k.starts_with("ast.")))
                || ast::project_rules(&tx, p)? == custom),
        "Projektordner oder Skills wurden während des Laufs geändert. Bitte erneut prüfen."
    );
    if let Some(ref d) = occurrence {
        if tx.execute(
            "INSERT OR IGNORE INTO occurrences(p,date) VALUES(?,?)",
            params![p, d],
        )? == 0
        {
            return Ok("Termin bereits verarbeitet".into());
        }
    }
    if let Some(id) = agent {
        tx.execute(
            "UPDATE agents SET last_run=?,hits=? WHERE p=? AND id=?",
            params![now(), items.len(), p, id],
        )?;
    }
    let old = issues(&tx, p)?;
    let seen = items
        .iter()
        .map(Issue::key)
        .collect::<std::collections::HashSet<_>>();
    let absent = old
        .iter()
        .filter(|r| {
            let report = r["bericht"].as_str().unwrap_or("");
            let addon_key = report
                .split_once(" · ")
                .and_then(|(name, _)| crate::addons::named(name))
                .map(crate::addons::key);
            let skill = if addon_key.is_some() {
                addon_key.as_deref()
            } else if report.starts_with("ast-grep · ast.structure.") {
                Some(ast::SKILL)
            } else if let Some(key) = report.strip_prefix("ast-grep · ") {
                Some(key)
            } else if report.starts_with("Hadolint · ") {
                Some("hadolint.docker")
            } else if report.starts_with("actionlint · ") {
                Some("actionlint.workflow")
            } else if report == "Lokale Prüfung" {
                r["id"].as_str()
            } else if report.starts_with("Gitleaks · ") {
                Some("gitleaks.secrets")
            } else if report.starts_with("zizmor · ") {
                Some("zizmor.workflow")
            } else if report.starts_with("Ruff · ") {
                Some("ruff.security")
            } else if let Some(rule) = report.strip_prefix("Semgrep · pharen.") {
                // A rule id starts with its skill: pharen.drf.… belongs to semgrep.drf. The web rules keep their older names.
                let group = rule.split('.').next().unwrap_or("");
                Some(
                    crate::scanners::SKILLS
                        .iter()
                        .map(|s| s.0)
                        .find(|k| k.strip_prefix("semgrep.") == Some(group))
                        .unwrap_or("semgrep.code"),
                )
            } else {
                None
            };
            skill.is_some_and(|k| {
                selected
                    .as_ref()
                    .map_or(report == "Lokale Prüfung", |keys| {
                        keys.iter().any(|s| {
                            s == k
                                || (k == "ruff.security"
                                    && s.starts_with("ruff.")
                                    && crate::scanners::matches_ruff(s, report))
                        })
                    })
            }) && !seen.contains(r["key"].as_str().unwrap_or(""))
        })
        .count();
    if let Some(data) = &sbom {
        tx.execute(
            "INSERT INTO sboms(p,data) VALUES(?,?) ON CONFLICT(p) DO UPDATE SET data=excluded.data",
            params![p, data],
        )?;
    }
    upsert(&tx, p, &items)?;
    if let Some(id) = scan {
        crate::store::sighted(&tx, p, id, &items)?;
    }
    let label = if stats["dateien"] == 0 {
        format!(
            "Keine passenden Dateien geprüft · {} Dateien ausgelassen{}",
            stats["uebersprungen"],
            if stats["limit"] == true {
                " · Ressourcenlimit erreicht"
            } else {
                ""
            }
        )
    } else {
        format!("{} Dateien geprüft · {} Regelhinweise · {} frühere Beobachtungen im Lauf nicht gesehen · {} Dateien ausgelassen{}",stats["dateien"],items.len(),absent,stats["uebersprungen"],if stats["limit"]==true{" · Ressourcenlimit erreicht"}else{""})
    };
    let label = if package_scans > 0 && stats["dateien"] != 0 {
        label.replace("Dateien geprüft", "Dateiprüfungen")
    } else {
        label
    };
    let label = if sbom.is_some() {
        format!("{label} · Softwareinventar erstellt")
    } else {
        label
    };
    let label = if let Some(tool) = tool {
        tx.execute(
            "INSERT OR REPLACE INTO tool_runs(p,tool,at,hits,detail) VALUES(?,?,?,?,?)",
            params![p, tool, now(), items.len(), label],
        )?;
        format!(
            "{} · {label}",
            tool.trim_start_matches("profile:")
                .trim_start_matches("skill:")
        )
    } else if let Some(id) = scan {
        tx.execute(
            "UPDATE scans SET last_run=?,hits=? WHERE id=?",
            params![now(), items.len(), id],
        )?;
        let name: String = tx.query_row("SELECT name FROM scans WHERE id=?", [id], |r| r.get(0))?;
        format!("{name} · {label}")
    } else {
        label
    };
    log(&tx, p, &label)?;
    snapshot(&tx, p)?;
    tx.commit()?;
    Ok(label)
}
pub fn instant(day: NaiveDate, t: NaiveTime, z: Tz) -> Option<DateTime<Utc>> {
    let mut d = day.and_time(t);
    for _ in 0..=180 {
        match z.from_local_datetime(&d) {
            LocalResult::None => d += chrono::Duration::minutes(1),
            x => return x.earliest().map(|v| v.with_timezone(&Utc)),
        }
    }
    None
}
pub fn calendar(when: DateTime<Utc>, at: &str, zone: &str) -> Result<(Option<String>, String)> {
    occurrence(when, at, zone, "1234567", 24)
}
/// Latest start within the last `hours` and the next start, for a plan on the ISO weekdays in
/// `days` (1 = Monday). A week of catch-up means a sleeping computer never skips a weekly scan.
pub fn occurrence(
    when: DateTime<Utc>,
    at: &str,
    zone: &str,
    days: &str,
    hours: i64,
) -> Result<(Option<String>, String)> {
    let z: Tz = zone.parse()?;
    let time = NaiveTime::parse_from_str(at, "%H:%M")?;
    let first = when.with_timezone(&z).date_naive() - Days::new(7);
    let mut due = None;
    let mut next = None;
    for d in (0..=14).map(|n| first + Days::new(n)) {
        if !days.contains(&d.weekday().number_from_monday().to_string()) {
            continue;
        }
        if let Some(t) = instant(d, time, z) {
            if t <= when && when - t < chrono::Duration::hours(hours) {
                due = Some(d.to_string())
            } else if t > when && next.is_none() {
                next = Some(t.to_rfc3339())
            }
        }
    }
    Ok((due, next.unwrap_or_default()))
}
pub fn tick(c: &mut Connection) -> Result<()> {
    let plans=list(c,"SELECT json_object('id',id,'at',at,'zone',zone) FROM projects WHERE at IS NOT NULL AND id>?",0)?;
    for v in plans {
        let p = v["id"].as_i64().unwrap();
        let (d, _) = calendar(
            Utc::now(),
            v["at"].as_str().unwrap(),
            v["zone"].as_str().unwrap(),
        )?;
        if let Some(d) = d {
            if let Err(e) = run(c, p, Some(d.clone())) {
                let tx = c.transaction()?;
                if tx.execute(
                    "INSERT OR IGNORE INTO occurrences(p,date) VALUES(?,?)",
                    params![p, d],
                )? > 0
                {
                    log(&tx, p, &format!("Tagesauftrag fehlgeschlagen · {e}"))?
                }
                tx.commit()?
            }
        }
    }
    let scans = list(c, "SELECT json_object('id',id,'p',p,'days',days,'at',at,'zone',zone) FROM scans WHERE days<>'' AND id>?", 0)?;
    for v in scans {
        let (Some(id), Some(p), Some(at), Some(zone), Some(days)) = (
            v["id"].as_i64(),
            v["p"].as_i64(),
            v["at"].as_str(),
            v["zone"].as_str(),
            v["days"].as_str(),
        ) else {
            continue;
        };
        let Some(d) = occurrence(Utc::now(), at, zone, days, 168)?.0 else {
            continue;
        };
        // Claim the date first: the app and the background worker tick at the same time.
        if c.execute(
            "UPDATE scans SET done=?1 WHERE id=?2 AND (done IS NULL OR done<?1)",
            params![d, id],
        )? == 1
        {
            let _ = run_scan(c, p, id);
        }
    }
    Ok(())
}
