mod addons;
mod ast;
mod checks;
pub mod cli;
mod codex;
mod flows;
mod models;
mod pentest;
mod reports;
mod scanners;
mod store;
mod traffic;
mod worker;
use anyhow::{anyhow, ensure, Context, Result};
use chrono::Utc;
use rfd::FileDialog;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, io::Write, path::PathBuf};
use store::*;
fn dbpath() -> Result<PathBuf> {
    // PHAREN_DATA keeps a workspace apart, for example in CI.
    let dir = match std::env::var_os("PHAREN_DATA").filter(|d| !d.is_empty()) {
        Some(d) => d.into(),
        None => dirs::data_local_dir()
            .ok_or_else(|| anyhow!("Kein Datenverzeichnis"))?
            .join("de.pharen.pruefwerk"),
    };
    fs::create_dir_all(&dir)?;
    Ok(dir.join("workspace.sqlite3"))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Cmd {
    State,
    Create {
        name: String,
    },
    Rename {
        name: String,
    },
    Delete,
    Setup {
        provider: String,
        zone: String,
    },
    #[cfg(test)]
    Demo,
    Import,
    Root,
    Run,
    AddIssue {
        title: String,
        severity: String,
        source: String,
        evidence: String,
        remedy: String,
        retest: String,
    },
    SaveRule {
        id: Option<i64>,
        name: String,
        language: String,
        pattern: String,
    },
    AddSkill {
        key: String,
    },
    SaveAgent {
        id: Option<i64>,
        name: String,
        skills: Vec<String>,
    },
    RunAgent {
        id: i64,
    },
    SaveScan {
        id: Option<i64>,
        name: String,
        agents: Vec<i64>,
        days: String,
        at: String,
        zone: String,
        #[serde(default)]
        kind: String,
        #[serde(default)]
        client: String,
        #[serde(default)]
        focus: String,
        #[serde(default)]
        topic: String,
        #[serde(default)]
        deep: bool,
        #[serde(default)]
        team: u8,
        #[serde(default)]
        model: String,
    },
    PartReport {
        id: i64,
    },
    SaveModel {
        client: String,
        name: String,
    },
    DeleteModel {
        client: String,
        name: String,
    },
    RunScan {
        id: i64,
        /// Starts over although a failed run could go on.
        #[serde(default)]
        fresh: bool,
    },
    StopScan {
        id: i64,
    },
    DeleteScan {
        id: i64,
    },
    RunTool {
        name: String,
    },
    InstallTool {
        id: String,
    },
    ExportSbom,
    Recommend,
    OpenReference {
        url: String,
    },
    ImportHar,
    TrafficLoad,
    TrafficPage {
        query: String,
        offset: u32,
    },
    Trace,
    InstallWorker,
    Stage {
        key: String,
        stage: String,
        note: String,
        #[serde(default)]
        all: bool,
    },
    Freeze,
    Export {
        id: i64,
        format: String,
    },
    SaveText {
        format: String,
        text: String,
    },
    Fix {
        client: String,
        text: String,
    },
    Report {
        id: i64,
    },
    Finding {
        key: String,
    },
    Source {
        key: String,
    },
    Codex {
        login: bool,
    },
    Access,
    Schedule {
        at: Option<String>,
        zone: String,
    },
    Profile {
        provider: String,
        model: String,
        key: String,
    },
    Review {
        approved: bool,
    },
    Handoff,
    Return,
    Preview,
}
// The agents a new project starts with: the stack this app is built for.
const TEAM: [(&str, &[&str]); 5] = [
    (
        "Backend (Django)",
        &[
            "ruff.crypto",
            "ruff.deserialize",
            "ruff.django",
            "ruff.sql",
            "ruff.tls",
            "semgrep.django",
            "semgrep.drf",
            "semgrep.settings",
        ],
    ),
    (
        "Frontend (Vue)",
        &[
            ast::SKILL,
            "js.eval",
            "semgrep.client",
            "semgrep.code",
            "vue.html",
        ],
    ),
    ("Secrets", &["gitleaks.secrets"]),
    (
        "CI/CD",
        &["actionlint.workflow", "semgrep.ci", "zizmor.workflow"],
    ),
    ("Container", &["hadolint.docker", "semgrep.compose"]),
];
fn project_name(name: &str) -> Result<String> {
    let n = clean(name.trim());
    ensure!(
        !n.is_empty() && n.chars().count() <= 80,
        "Projektname benötigt 1–80 Zeichen"
    );
    Ok(n)
}
fn save(name: &str, ext: &str, bytes: &[u8]) -> Result<Value> {
    let Some(path) = FileDialog::new()
        .add_filter(ext, &[ext])
        .set_file_name(name)
        .save_file()
    else {
        return Ok(Value::Null);
    };
    ensure!(
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(ext)),
        "Bitte die Dateiendung .{ext} verwenden"
    );
    let dir = path.parent().ok_or_else(|| anyhow!("Zielordner fehlt"))?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(json!("Datei gespeichert"))
}
fn state(c: &Connection, p: i64) -> Result<Value> {
    let projects = list(
        c,
        "SELECT json_object('id',id,'name',name) FROM projects WHERE id>? AND id NOT IN (SELECT p FROM sample_archive WHERE kind='project') ORDER BY id",
        0,
    )?;
    let id = projects
        .iter()
        .find(|x| x["id"] == p)
        .or_else(|| projects.first())
        .and_then(|v| v["id"].as_i64())
        .unwrap_or(0);
    let project = list(c, "SELECT json_object('id',id,'name',name,'root',root,'at',at,'zone',zone,'provider',provider,'model',model) FROM projects WHERE id=?", id)?
        .pop().unwrap_or(Value::Null);
    let next = project["at"]
        .as_str()
        .map(|t| checks::calendar(Utc::now(), t, project["zone"].as_str().unwrap()))
        .transpose()?
        .map(|v| v.1);
    let installed = addons::installed(c)?;
    let mut library = checks::project_skills(&ast::project_rules(c, id)?);
    for s in &mut library {
        if let Some(k) = s["package"].as_str() {
            s["available"] = json!(installed.contains_key(k));
        }
    }
    let mut scans = list(c, &format!("SELECT json_object('id',id,'name',name,'agents',json(agents),'days',days,'at',at,'zone',zone,'last_run',last_run,'hits',hits,'kind',kind,'client',client,'model',model,'focus',focus,'topic',topic,'deep',deep,'team',team,'running',CASE WHEN running>={} THEN running END,'progress',json(progress)) FROM scans WHERE p=? ORDER BY id DESC", pentest::STALE), id)?;
    for s in &mut scans {
        let days = s["days"].as_str().unwrap_or("");
        if !days.is_empty() {
            s["next"] = json!(
                checks::occurrence(
                    Utc::now(),
                    s["at"].as_str().unwrap(),
                    s["zone"].as_str().unwrap(),
                    days,
                    168
                )?
                .1
            );
        }
    }
    // Running reviews of every project: the sidebar shows them wherever the user is.
    let runs = c
        .prepare(&format!("SELECT json_object('p',s.p,'project',p.name,'id',s.id,'name',s.name,'running',s.running,'progress',json(s.progress)) FROM scans s JOIN projects p ON p.id=s.p WHERE s.running>={} ORDER BY s.running", pentest::STALE))?
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|r| Ok(serde_json::from_str::<Value>(&r?)?))
        .collect::<Result<Vec<_>>>()?;
    let has_sbom: bool =
        c.query_row("SELECT EXISTS(SELECT 1 FROM sboms WHERE p=?)", [id], |r| {
            r.get(0)
        })?;
    Ok(json!({"codexModel":codex::model(),
        // list binds one value; this table belongs to no project.
        "models":list(c,"SELECT json_object('client',client,'name',name) FROM ai_models WHERE ?1 ORDER BY client,name",1)?,"runs":runs,"worker":worker::installed(),"installed":installed.keys().collect::<Vec<_>>(),"hasSbom":has_sbom,"projects":projects,"project":project,"tools":scanners::tools(),"catalog":&*checks::CATALOG,"toolRuns":list(c,"SELECT json_object('name',tool,'at',at,'hits',hits,'detail',detail) FROM tool_runs WHERE p=? ORDER BY at DESC",id)?,"trafficCount":c.query_row("SELECT count(*) FROM traffic WHERE p=?",[id],|r|r.get::<_,i64>(0))?,"next":next,"scans":scans,"issues":issues(c,id)?,"languages":ast::languages(),"library":library,"skills":list(c,"SELECT json_quote(key) FROM skills WHERE p=? ORDER BY rowid DESC",id)?,
        "agents":list(c,"SELECT json_object('id',id,'name',name,'skills',json(skills),'last_run',last_run,'hits',hits) FROM agents WHERE p=? ORDER BY id DESC",id)?,"events":list(c,"SELECT json_object('at',at,'label',label) FROM events WHERE p=? ORDER BY id DESC LIMIT 80",id)?,"reports":list(c,"SELECT json_object('id',id,'at',at,'digest',digest,'title',json_extract(data,'$.title'),'count',json_array_length(data,'$.issues'),'modell',json_extract(data,'$.pentest.modell'),'tokens',json_extract(data,'$.pentest.lauf.tokens'),'lauf',json_extract(data,'$.pentest.lauf'),'umfang',json_extract(data,'$.pentest.umfang'),'abdeckung',json_extract(data,'$.pentest.abdeckung'),'endpunkte',json_extract(data,'$.pentest.endpunkte'),'owasp',json_extract(data,'$.pentest.owasp')) FROM reports WHERE p=? ORDER BY id DESC",id)?,
        "sightings":list(c,"SELECT json_object('key',key,'scan',scan,'at',at) FROM sightings WHERE p=?",id)?}))
}
fn execute(c: &mut Connection, p: i64, cmd: Cmd) -> Result<Value> {
    match cmd {
        Cmd::State => return state(c, p),
        Cmd::Create { name } => {
            let n = project_name(&name)?;
            if let Some(id) = c
                .query_row(
                    "SELECT p FROM sample_archive WHERE kind='project' AND original=?",
                    [&n],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?
            {
                c.execute(
                    "DELETE FROM sample_archive WHERE p=? AND kind='project'",
                    [id],
                )?;
                return Ok(json!(id));
            }
            c.execute("INSERT INTO projects(name) VALUES(?)", [n])
                .map_err(|_| anyhow!("Ein Projekt mit diesem Namen gibt es schon"))?;
            return Ok(json!(c.last_insert_rowid()));
        }
        _ => ensure!(
            c.query_row("SELECT 1 FROM projects WHERE id=?", [p], |r| r
                .get::<_, i32>(0))
                .optional()?
                .is_some(),
            "Projekt fehlt"
        ),
    }
    match cmd {
        #[cfg(test)]
        Cmd::Demo => {
            upsert(c, p, &parse(DEMO, "csv", "Referenz")?)?;
            log(c, p, "Testbefunde abgeglichen")?;
            Ok(Value::Null)
        }
        Cmd::Import => {
            let rows = {
                let Some(f) = FileDialog::new()
                    .add_filter("Befunde", &["csv", "sarif", "json"])
                    .pick_file()
                else {
                    return Ok(Value::Null);
                };
                parse(
                    &checks::bounded(&f, 8_000_000)?,
                    f.extension().and_then(|v| v.to_str()).unwrap_or(""),
                    f.file_name().and_then(|v| v.to_str()).unwrap_or("Import"),
                )?
            };
            let tx = c.transaction()?;
            upsert(&tx, p, &rows)?;
            let msg = format!("{} Herkunftseinträge abgeglichen", rows.len());
            log(&tx, p, &msg)?;
            tx.commit()?;
            Ok(json!(msg))
        }
        Cmd::Root => {
            let Some(f) = FileDialog::new()
                .set_title("Lokalen Prüfbereich wählen")
                .pick_folder()
            else {
                return Ok(Value::Null);
            };
            ensure!(f.is_dir(), "Ordner fehlt");
            c.execute(
                "UPDATE projects SET root=?,at=NULL WHERE id=?",
                params![f.canonicalize()?.to_string_lossy(), p],
            )?;
            Ok(json!("Prüfbereich gespeichert"))
        }
        Cmd::Rename { name } => {
            // ponytail: reports keep the old name in their title, so a check loses its "Bericht" shortcut to them.
            c.execute(
                "UPDATE projects SET name=? WHERE id=?",
                params![project_name(&name)?, p],
            )
            .map_err(|_| anyhow!("Ein Projekt mit diesem Namen gibt es schon"))?;
            Ok(json!("Projekt umbenannt"))
        }
        Cmd::Delete => {
            let tx = c.transaction()?;
            ensure!(
                !tx.query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM scans WHERE p=? AND running>={})",
                        pentest::STALE
                    ),
                    [p],
                    |r| r.get::<_, bool>(0)
                )?,
                "Erst die laufende Prüfung abbrechen"
            );
            // Every table that holds project data names it in a column p.
            let tables = {
                let mut q = tx.prepare("SELECT m.name FROM sqlite_master m JOIN pragma_table_info(m.name) i ON i.name='p' WHERE m.type='table'")?;
                let rows = q.query_map([], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for t in tables {
                tx.execute(&format!("DELETE FROM \"{t}\" WHERE p=?"), [p])?;
            }
            tx.execute("DELETE FROM projects WHERE id=?", [p])?;
            tx.commit()?;
            // The next project may get this number: it must not inherit the token.
            models::forget(p);
            Ok(json!("Projekt gelöscht"))
        }
        // One step from a folder to a project that can be checked: agents, a weekly review and a pentest.
        Cmd::Setup { provider, zone } => {
            let (root, current): (Option<String>, String) =
                c.query_row("SELECT root,provider FROM projects WHERE id=?", [p], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            ensure!(root.is_some(), "Zuerst den Projektordner wählen");
            if provider != current {
                models::configure(c, p, &provider, "", "")?;
            }
            let known = checks::project_skills(&ast::project_rules(c, p)?);
            let mut agents = vec![];
            for (name, skills) in TEAM {
                let id = c
                    .query_row(
                        "SELECT id FROM agents WHERE p=? AND name=?",
                        params![p, name],
                        |r| r.get::<_, i64>(0),
                    )
                    .optional()?;
                let skills: Vec<String> = skills
                    .iter()
                    .filter(|k| known.iter().any(|s| s["id"] == **k))
                    .map(|k| k.to_string())
                    .collect();
                agents.push(match id {
                    Some(id) => id,
                    None => execute(
                        c,
                        p,
                        Cmd::SaveAgent {
                            id: None,
                            name: name.into(),
                            skills,
                        },
                    )?
                    .as_i64()
                    .context("Agent fehlt")?,
                });
            }
            let mut made = 0;
            for (name, kind, days) in [
                ("Pentest", "pentest", ""),
                ("Wöchentliches Code-Review", "", "1"),
            ] {
                // One of each kind is enough: a project that has its own keeps it.
                if c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM scans WHERE p=? AND (name=? OR (kind=? AND (days='')=?)))",
                    params![p, name, kind, days.is_empty()],
                    |r| r.get::<_, bool>(0),
                )? {
                    continue;
                }
                execute(
                    c,
                    p,
                    Cmd::SaveScan {
                        id: None,
                        name: name.into(),
                        agents: agents.clone(),
                        days: days.into(),
                        at: "07:00".into(),
                        zone: zone.clone(),
                        kind: kind.into(),
                        client: if kind.is_empty() {
                            String::new()
                        } else {
                            provider.clone()
                        },
                        focus: String::new(),
                        topic: String::new(),
                        deep: false,
                        team: 0,
                        model: String::new(),
                    },
                )?;
                made += 1;
            }
            Ok(json!(format!(
                "Eingerichtet · {} Agents · {made} neue Prüfungen · {provider}",
                agents.len()
            )))
        }
        Cmd::InstallWorker => Ok(json!(worker::install()?)),
        Cmd::Run => Ok(json!(checks::run(c, p, None)?)),
        Cmd::AddIssue {
            title,
            severity,
            source,
            evidence,
            remedy,
            retest,
        } => {
            let tx = c.transaction()?;
            let id: String =
                tx.query_row("SELECT 'I-'||upper(hex(randomblob(5)))", [], |r| r.get(0))?;
            let mut issue = Issue {
                id,
                bericht: "Manuelle Prüfung".into(),
                titel: title,
                schweregrad: severity,
                zustand: "Zur Sichtung".into(),
                kategorie: String::new(),
                quelle: source,
                berichtstag: now(),
                detailseite: 0,
                evidenz: evidence,
                massnahme: remedy,
                nachtest: retest,
            };
            issue.validate()?;
            upsert(&tx, p, std::slice::from_ref(&issue))?;
            log(&tx, p, "Befund angelegt")?;
            tx.commit()?;
            Ok(json!(issue.key()))
        }
        Cmd::SaveRule {
            id,
            name,
            language,
            pattern,
        } => Ok(json!(ast::save(c, p, id, name, language, pattern)?)),
        Cmd::AddSkill { key } => {
            ensure!(
                checks::project_skills(&ast::project_rules(c, p)?)
                    .iter()
                    .any(|s| s["id"] == key),
                "Unbekannter Skill"
            );
            c.execute("INSERT OR IGNORE INTO skills VALUES(?,?)", params![p, key])?;
            Ok(Value::Null)
        }
        Cmd::SaveAgent {
            id,
            name,
            mut skills,
        } => {
            let name = clean(name.trim());
            ensure!(
                !name.is_empty() && name.chars().count() <= 80,
                "Name benötigt 1–80 Zeichen"
            );
            skills.sort();
            skills.dedup();
            ensure!(!skills.is_empty(), "Mindestens einen Skill wählen");
            let tx = c.transaction()?;
            let available = checks::project_skills(&ast::project_rules(&tx, p)?);
            ensure!(
                skills
                    .iter()
                    .all(|k| available.iter().any(|v| v["id"] == k.as_str())),
                "Unbekannter Skill"
            );
            let installed = addons::installed(&tx)?;
            for key in &skills {
                if let Some(k) = key.strip_prefix("oss.") {
                    ensure!(
                        installed.contains_key(k),
                        "Tool erst unter Tools installieren"
                    );
                }
                tx.execute("INSERT OR IGNORE INTO skills VALUES(?,?)", params![p, key])?;
            }
            let raw = serde_json::to_string(&skills)?;
            let agent = if let Some(id) = id {
                ensure!(
                    tx.execute(
                        "UPDATE agents SET name=?,skills=? WHERE p=? AND id=?",
                        params![name, raw, p, id]
                    )? == 1,
                    "Agent fehlt"
                );
                id
            } else {
                tx.execute(
                    "INSERT INTO agents(p,name,skills) VALUES(?,?,?)",
                    params![p, name, raw],
                )?;
                tx.last_insert_rowid()
            };
            tx.commit()?;
            Ok(json!(agent))
        }
        Cmd::RunAgent { id } => Ok(json!(checks::run_agent(c, p, None, Some(id))?)),
        Cmd::SaveScan {
            id,
            name,
            mut agents,
            days,
            at,
            zone,
            kind,
            client,
            focus,
            topic,
            deep,
            team,
            model,
        } => {
            // ponytail: twelve at most; more sessions at once only run into the subscription's limits sooner.
            let team = if team == 0 { 3 } else { team.min(12) };
            ensure!(
                topic.is_empty()
                    || kind == "pentest"
                        && focus.trim().is_empty()
                        && pentest::topic(&topic).is_some(),
                "Unbekanntes Thema"
            );
            ensure!(
                !deep || kind == "pentest",
                "Deep Scan gibt es nur bei Pentest oder eigener Prüfung"
            );
            ensure!(
                model.is_empty() || kind == "pentest",
                "Ein Modell gibt es nur bei Pentest oder eigener Prüfung"
            );
            let model = if model.is_empty() {
                model
            } else {
                models::model_name(&model)?
            };
            let focus = clean(focus.trim());
            ensure!(
                focus.chars().count() <= 2000 && (focus.is_empty() || kind == "pentest"),
                "Eigener Auftrag: höchstens 2000 Zeichen, nur bei Pentest oder eigener Prüfung"
            );
            ensure!(
                client.is_empty()
                    || kind == "pentest" && models::CLIENTS.contains(&client.as_str()),
                "Unbekannte Durchführung"
            );
            let name = clean(name.trim());
            ensure!(
                !name.is_empty() && name.chars().count() <= 80,
                "Name benötigt 1–80 Zeichen"
            );
            agents.sort();
            agents.dedup();
            ensure!(kind.is_empty() || kind == "pentest", "Unbekannte Art");
            ensure!(
                !agents.is_empty() || kind == "pentest",
                "Mindestens einen Agent wählen"
            );
            ensure!(
                days.len() <= 7
                    && days.bytes().all(|b| (b'1'..=b'7').contains(&b))
                    && days.as_bytes().windows(2).all(|w| w[0] < w[1]),
                "Unbekannter Rhythmus"
            );
            // Starts count from now on: a plan saved at noon does not run for this morning.
            let done = checks::occurrence(Utc::now(), &at, &zone, &days, 168)?.0;
            let tx = c.transaction()?;
            let (known, root): (i64, Option<String>) = tx.query_row(
                "SELECT (SELECT count(*) FROM agents a,json_each(?1) i WHERE a.p=p.id AND a.id=i.value),root FROM projects p WHERE id=?2",
                params![serde_json::to_string(&agents)?, p],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            ensure!(known as usize == agents.len(), "Agent fehlt");
            ensure!(
                days.is_empty() || root.is_some(),
                "Zuerst Prüfbereich wählen"
            );
            let raw = serde_json::to_string(&agents)?;
            let scan = if let Some(id) = id {
                ensure!(
                    tx.execute(
                        "UPDATE scans SET name=?,agents=?,days=?,at=?,zone=?,done=?,kind=?,client=?,focus=?,deep=?,team=?,model=?,topic=? WHERE p=? AND id=?",
                        params![name, raw, days, at, zone, done, kind, client, focus, deep, team, model, topic, p, id]
                    )? == 1,
                    "Prüfung fehlt"
                );
                id
            } else {
                tx.execute(
                    "INSERT INTO scans(p,name,agents,days,at,zone,done,kind,client,focus,deep,team,model,topic) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                    params![p, name, raw, days, at, zone, done, kind, client, focus, deep, team, model, topic],
                )
                .map_err(|_| anyhow!("Eine Prüfung mit diesem Namen besteht bereits"))?;
                tx.last_insert_rowid()
            };
            tx.commit()?;
            Ok(json!(scan))
        }
        Cmd::RunScan { id, fresh } => {
            let pentest: bool = c
                .query_row(
                    "SELECT kind='pentest' FROM scans WHERE p=? AND id=?",
                    params![p, id],
                    |r| r.get(0),
                )
                .optional()?
                .context("Prüfung fehlt")?;
            if !pentest {
                return Ok(json!(checks::run_scan(c, p, id)?));
            }
            // A review runs for minutes: it continues in the background, the scan shows its state.
            let job = pentest::claim(c, p, id, !fresh)?;
            let text = if job.resume.is_some() {
                "Pentest wird fortgesetzt"
            } else {
                "Pentest gestartet"
            };
            std::thread::spawn(move || {
                if let Err(e) = dbpath().and_then(|d| pentest::execute(&mut open(&d)?, job)) {
                    eprintln!("Pentest: {e}")
                }
            });
            Ok(json!(text))
        }
        Cmd::PartReport { id } => Ok(json!(pentest::interim(c, p, id)?)),
        Cmd::StopScan { id } => {
            pentest::stop(c, p, id)?;
            Ok(json!("Pentest abgebrochen"))
        }
        Cmd::DeleteScan { id } => {
            ensure!(
                c.execute("DELETE FROM scans WHERE p=? AND id=?", params![p, id])? == 1,
                "Prüfung fehlt"
            );
            c.execute("DELETE FROM sightings WHERE p=? AND scan=?", params![p, id])?;
            Ok(Value::Null)
        }
        Cmd::InstallTool { id } => addons::install(c, &id),
        Cmd::ExportSbom => {
            let raw: String = c
                .query_row("SELECT data FROM sboms WHERE p=?", [p], |r| r.get(0))
                .optional()?
                .context("Projekt hat noch kein Softwareinventar")?;
            save("Softwareinventar.cdx.json", "json", raw.as_bytes())
        }
        Cmd::Recommend => {
            let root: Option<String> =
                c.query_row("SELECT root FROM projects WHERE id=?", [p], |r| r.get(0))?;
            Ok(json!(checks::recommendations(
                root.as_deref().unwrap_or("")
            )))
        }
        Cmd::OpenReference { url } => {
            let catalog = &*checks::CATALOG;
            let allowed = catalog["sources"]
                .as_object()
                .unwrap()
                .values()
                .any(|v| v == &url)
                || ["tools", "guides"].iter().any(|key| {
                    catalog[*key]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v["url"] == url)
                });
            ensure!(allowed && url.starts_with("https://"), "Unbekannte Quelle");
            #[cfg(windows)]
            let mut open = std::process::Command::new(
                std::path::Path::new(
                    &std::env::var_os("SystemRoot")
                        .ok_or_else(|| anyhow!("Windows-Systemordner fehlt"))?,
                )
                .join("System32/rundll32.exe"),
            );
            #[cfg(windows)]
            open.arg("url.dll,FileProtocolHandler");
            #[cfg(not(windows))]
            let mut open = std::process::Command::new("/usr/bin/open");
            ensure!(
                open.arg(url).status()?.success(),
                "Quelle konnte nicht geöffnet werden"
            );
            Ok(Value::Null)
        }
        Cmd::RunTool { name } => {
            checks::selection(&name, &ast::project_rules(c, p)?)?;
            match checks::run_selected(c, p, None, None, Some(&name), None) {
                Ok(msg) => Ok(json!(msg)),
                Err(err) => {
                    let tx = c.transaction()?;
                    let detail = clean(&err.to_string());
                    tx.execute("INSERT OR REPLACE INTO tool_runs(p,tool,at,hits,detail) VALUES(?,?,?,NULL,?)",params![p,name,now(),detail])?;
                    log(&tx, p, &format!("{name} · Fehlgeschlagen · {detail}"))?;
                    tx.commit()?;
                    Err(err)
                }
            }
        }
        Cmd::ImportHar => traffic::import(c, p),
        Cmd::TrafficLoad => Ok(json!(traffic::load(c, p)?)),
        Cmd::TrafficPage { query, offset } => traffic::page(c, p, &query, offset),
        Cmd::Trace => {
            let Some(path) = FileDialog::new()
                .add_filter("Bereinigte Ablaufmetadaten", &["json"])
                .pick_file()
            else {
                return Ok(Value::Null);
            };
            let trace: flows::Trace = serde_json::from_slice(&checks::bounded(&path, 100000)?)?;
            let msg = flows::describe(&trace)?;
            log(c, p, &format!("Importierter Benutzerweg · {msg}"))?;
            Ok(json!(msg))
        }
        Cmd::Stage {
            key,
            stage,
            note,
            all,
        } => {
            ensure!(
                [
                    "In Prüfung",
                    "Bestätigt",
                    "In Behebung",
                    "Nachtest bestanden",
                    "Akzeptiertes Risiko",
                    "Fehlalarm"
                ]
                .contains(&stage.as_str())
                    && !note.trim().is_empty(),
                "Status und Begründung benötigt"
            );
            let tx = c.transaction()?;
            // all: every place the same rule reported, so 40 false alarms need one decision.
            let n = tx.execute(
                "UPDATE issues SET stage=?1,note=?2 WHERE p=?4 AND (key=?3 OR (?5 AND (json_extract(data,'$.bericht'),json_extract(data,'$.titel'))=(SELECT json_extract(data,'$.bericht'),json_extract(data,'$.titel') FROM issues WHERE p=?4 AND key=?3)))",
                params![stage, clean(&note), key, p, all],
            )?;
            ensure!(n > 0, "Befund fehlt");
            log(
                &tx,
                p,
                &format!(
                    "Bewertung {} · {} · {}{}",
                    key.get(..12).unwrap_or(&key),
                    stage,
                    clean(&note),
                    if n > 1 {
                        format!(" · {n} Fundstellen")
                    } else {
                        String::new()
                    }
                ),
            )?;
            tx.commit()?;
            Ok(json!(if n > 1 {
                format!("Bewertung für {n} Fundstellen gespeichert")
            } else {
                "Bewertung gespeichert".into()
            }))
        }
        Cmd::Freeze => {
            let tx = c.transaction()?;
            let id = snapshot(&tx, p)?;
            tx.commit()?;
            Ok(json!(format!("Berichtsstand {id} eingefroren")))
        }
        Cmd::Export { id, format } => {
            let raw: String = c.query_row(
                "SELECT data FROM reports WHERE p=? AND id=?",
                params![p, id],
                |r| r.get(0),
            )?;
            let v = serde_json::from_str(&raw)?;
            let bytes = match format.as_str() {
                "json" => raw.into_bytes(),
                "html" => reports::html(&v).into_bytes(),
                "pdf" => reports::print(&reports::html(&v))?,
                _ => return Err(anyhow!("Unbekanntes Format")),
            };
            save(&format!("Pruefbericht-{id}.{format}"), &format, &bytes)
        }
        // Findings as a file the user places: the fix brief (md) or the table (csv), written by the page.
        Cmd::SaveText { format, text } => {
            ensure!(
                matches!(format.as_str(), "md" | "csv"),
                "Unbekanntes Format"
            );
            save(&format!("Befunde.{format}"), &format, text.as_bytes())
        }
        // The fix brief goes to Claude Code or Codex in the Terminal, in the project folder.
        Cmd::Fix { client, text } => Ok(json!(pentest::fix(
            c,
            p,
            &client,
            &text,
            &dbpath()?.with_file_name(format!("beheben-{p}"))
        )?)),
        // The report as a page, for reading it inside the app.
        Cmd::Report { id } => {
            let raw: String = c.query_row(
                "SELECT data FROM reports WHERE p=? AND id=?",
                params![p, id],
                |r| r.get(0),
            )?;
            Ok(json!(reports::html(&serde_json::from_str(&raw)?)))
        }
        // What the newest pentest report says about a finding: place, impact, steps, code, measures.
        Cmd::Finding { key } => {
            let raw: String = c.query_row(
                "SELECT data FROM issues WHERE p=? AND key=?",
                params![p, key],
                |r| r.get(0),
            )?;
            let i: Issue = serde_json::from_str(&raw)?;
            // ponytail: reads every stored report per open; keep the finding beside the issue once reports pile up.
            let mut q = c.prepare("SELECT data FROM reports WHERE p=? ORDER BY id DESC")?;
            for raw in q.query_map([p], |r| r.get::<_, String>(0))? {
                let v: Value = serde_json::from_str(&raw?)?;
                let t = &v["pentest"];
                if i.bericht.strip_prefix("Pentest · ") != t["scan"].as_str() {
                    continue;
                }
                if let Some(f) = t["befunde"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|f| f["id"] == i.id.as_str())
                {
                    return Ok(f.clone());
                }
            }
            // A tool finding has no report text: show the lines around its place.
            let line = i.evidenz.split("Zeile ").nth(1).and_then(|s| {
                s.split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse::<usize>()
                    .ok()
            });
            let root: Option<String> =
                c.query_row("SELECT root FROM projects WHERE id=?", [p], |r| r.get(0))?;
            let (Some(line), Some(root)) = (line, root) else {
                return Ok(Value::Null);
            };
            // The place comes from scanner output or an import: only files inside the project folder are read.
            let Ok(root) = std::path::Path::new(&root).canonicalize() else {
                return Ok(Value::Null);
            };
            let Some(text) = root
                .join(&i.quelle)
                .canonicalize()
                .ok()
                .filter(|f| f.starts_with(&root))
                .and_then(|f| checks::bounded(&f, 2_000_000).ok())
            else {
                return Ok(Value::Null);
            };
            let rows: Vec<Value> = String::from_utf8_lossy(&text)
                .lines()
                .enumerate()
                .skip(line.saturating_sub(4))
                .take(7)
                .map(|(n, l)| json!([n + 1, l.chars().take(220).collect::<String>()]))
                .collect();
            Ok(json!({"zeile": line, "zeilen": rows}))
        }
        Cmd::Codex { login } => Ok(json!(codex::account(login)?)),
        Cmd::Access => Ok(pentest::access()),
        Cmd::SaveModel { client, name } => {
            ensure!(
                models::CLIENTS.contains(&client.as_str()),
                "Unbekannte Durchführung"
            );
            c.execute(
                "INSERT OR IGNORE INTO ai_models VALUES(?,?)",
                params![client, models::model_name(&name)?],
            )?;
            Ok(json!("Modell gespeichert"))
        }
        // A check set to the model keeps it; only the list loses the name.
        Cmd::DeleteModel { client, name } => {
            c.execute(
                "DELETE FROM ai_models WHERE client=? AND name=?",
                params![client, name],
            )?;
            Ok(json!("Modell entfernt"))
        }
        Cmd::Source { key } => {
            use base64::{engine::general_purpose::STANDARD, Engine};
            let raw: String = c.query_row(
                "SELECT data FROM issues WHERE p=? AND key=?",
                params![p, key],
                |r| r.get(0),
            )?;
            let i: Issue = serde_json::from_str(&raw)?;
            ensure!(
                i.detailseite > 0 && i.quelle.to_lowercase().ends_with(".pdf"),
                "Keine PDF-Quelle verknüpft"
            );
            let Some(f) = FileDialog::new()
                .set_title(format!("Original auswählen: {}", i.quelle))
                .add_filter("PDF", &["pdf"])
                .pick_file()
            else {
                return Ok(Value::Null);
            };
            ensure!(
                f.file_name().and_then(|v| v.to_str()) == Some(i.quelle.as_str()),
                "Der Dateiname stimmt nicht mit der Quelle überein"
            );
            let bytes = checks::bounded(&f, 16_000_000)?;
            ensure!(bytes.starts_with(b"%PDF-"), "Kein gültiger PDF-Header");
            Ok(json!({"bytes":STANDARD.encode(bytes),"page":i.detailseite}))
        }
        Cmd::Schedule { at, zone } => {
            if let Some(t) = &at {
                checks::calendar(Utc::now(), t, &zone)?;
                let root: Option<String> =
                    c.query_row("SELECT root FROM projects WHERE id=?", [p], |r| r.get(0))?;
                ensure!(root.is_some(), "Zuerst Prüfbereich wählen");
            }
            c.execute(
                "UPDATE projects SET at=?,zone=? WHERE id=?",
                params![at, zone, p],
            )?;
            Ok(json!("Tagesplan gespeichert"))
        }
        Cmd::Profile {
            provider,
            model,
            key,
        } => {
            models::configure(c, p, &provider, &model, &key)?;
            Ok(json!("Zugang gespeichert"))
        }
        Cmd::Preview => models::packet(c, p),
        Cmd::Review { approved } => Ok(json!(models::review(c, p, approved)?)),
        Cmd::Handoff => save(
            "Claude-Auftrag.json",
            "json",
            &serde_json::to_vec_pretty(&models::handoff(c, p)?)?,
        ),
        Cmd::Return => {
            let Some(f) = FileDialog::new()
                .add_filter("Claude-Rückgabe", &["json"])
                .pick_file()
            else {
                return Ok(Value::Null);
            };
            Ok(json!(models::accept(
                c,
                p,
                &serde_json::from_slice(&checks::bounded(&f, 64000)?)?
            )?))
        }
        _ => unreachable!(),
    }
}
#[tauri::command]
async fn workspace(project: i64, command: Cmd) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        let mut c = open(&dbpath()?)?;
        execute(&mut c, project, command)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
/// The desktop app and the background calls it makes of itself.
pub fn run() {
    // --einrichten <Ordner> <Name>: the project for a folder without opening the window, with Claude Code.
    // --neustart <Ordner> <Name>: the same after a backup of the workspace and the removal of every project.
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, root, name] = &args[..] {
        if flag == "--einrichten" || flag == "--neustart" {
            let run = || -> Result<Value> {
                let path = dbpath()?;
                let mut c = open(&path)?;
                let root = std::path::Path::new(root).canonicalize()?;
                ensure!(root.is_dir(), "Ordner fehlt");
                if flag == "--neustart" {
                    let copy = path.with_file_name(format!(
                        "workspace.backup-{}-vor-neustart.sqlite3",
                        Utc::now().format("%Y-%m-%d-%H%M%S")
                    ));
                    c.execute("VACUUM INTO ?", [copy.to_string_lossy()])?;
                    println!("Sicherung: {}", copy.display());
                    let all = c
                        .prepare("SELECT id FROM projects WHERE id NOT IN (SELECT p FROM sample_archive WHERE kind='project')")?
                        .query_map([], |r| r.get::<_, i64>(0))?
                        .collect::<rusqlite::Result<Vec<_>>>()?;
                    for p in all {
                        execute(&mut c, p, Cmd::Delete)?;
                    }
                }
                let known: Option<i64> = c
                    .query_row("SELECT id FROM projects WHERE name=? AND id NOT IN (SELECT p FROM sample_archive WHERE kind='project')", [name], |r| r.get(0))
                    .optional()?;
                let p = match known {
                    Some(p) => p,
                    None => execute(&mut c, 0, Cmd::Create { name: name.clone() })?
                        .as_i64()
                        .context("Projekt fehlt")?,
                };
                c.execute(
                    "UPDATE projects SET root=? WHERE id=?",
                    params![root.to_string_lossy(), p],
                )?;
                execute(
                    &mut c,
                    p,
                    Cmd::Setup {
                        provider: "Claude Code".into(),
                        zone: "Europe/Berlin".into(),
                    },
                )
            };
            match run() {
                Ok(v) => println!("{}", v.as_str().unwrap_or_default()),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1)
                }
            }
            return;
        }
    }
    if std::env::args().nth(1).as_deref() == Some("--tick") {
        if let Err(e) = dbpath().and_then(|p| checks::tick(&mut open(&p)?)) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    tauri::Builder::default()
        .setup(|_| {
            let path = dbpath()?;
            open(&path)?;
            std::thread::spawn(move || loop {
                if let Err(e) = open(&path).and_then(|mut c| checks::tick(&mut c)) {
                    eprintln!("Zeitplan: {e}")
                }
                std::thread::sleep(std::time::Duration::from_secs(60))
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![workspace])
        .run(tauri::generate_context!())
        .expect("Desktop konnte nicht starten");
}
#[cfg(test)]
mod tests;
