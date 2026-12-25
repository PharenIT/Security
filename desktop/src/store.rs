use anyhow::{anyhow, ensure, Result};
use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::LazyLock};

#[cfg(test)]
#[cfg(test)]
pub const DEMO: &[u8] = include_bytes!("../../data/demo-findings.csv");
const CATALOG: &[u8] = include_bytes!("../../data/check-catalog.csv");
pub fn now() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
pub fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}
pub static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:sk-[a-z0-9_-]{12,}|gh[pousr]_[a-z0-9_]{12,}|AKIA[A-Z0-9]{16}|AIza[a-z0-9_-]{20,}|eyJ[a-z0-9_-]{8,}\.[a-z0-9_-]+\.[a-z0-9_-]+|(?:password|passwd|secret|api[_-]?key|token)\s*["']?\s*[:=]\s*["']?[^\s,"';}]{4,}|Bearer\s+[a-z0-9._-]{8,})"#).unwrap()
});
pub fn clean(s: &str) -> String {
    SECRET
        .replace_all(s, "[redigiert]")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(3000)
        .collect()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Issue {
    pub id: String,
    pub bericht: String,
    pub titel: String,
    pub schweregrad: String,
    pub zustand: String,
    pub kategorie: String,
    pub quelle: String,
    pub berichtstag: String,
    pub detailseite: u32,
    pub evidenz: String,
    #[serde(default)]
    pub massnahme: String,
    #[serde(default)]
    pub nachtest: String,
}
impl Issue {
    pub fn key(&self) -> String {
        hash(&serde_json::to_vec(&(&self.bericht, &self.quelle, &self.id)).unwrap())
    }
    pub fn validate(&mut self) -> Result<()> {
        ensure!(
            !self.id.trim().is_empty()
                && !self.quelle.trim().is_empty()
                && !self.titel.trim().is_empty()
                && !self.evidenz.trim().is_empty(),
            "ID, Titel, Quelle und Beleg werden benötigt"
        );
        ensure!(
            ["Kritisch", "Hoch", "Mittel", "Niedrig", "Hinweis"]
                .contains(&self.schweregrad.as_str()),
            "Unbekannter Schweregrad"
        );
        ensure!(
            ["Offen laut Quelle", "Behoben laut Quelle", "Zur Sichtung"]
                .contains(&self.zustand.as_str()),
            "Unbekannter Quellstatus"
        );
        ensure!(
            self.kategorie.is_empty() || CATS.iter().any(|c| c["id"] == self.kategorie),
            "Unbekannte Kategorie"
        );
        for s in [
            &mut self.id,
            &mut self.bericht,
            &mut self.titel,
            &mut self.quelle,
            &mut self.berichtstag,
            &mut self.evidenz,
            &mut self.massnahme,
            &mut self.nachtest,
        ] {
            *s = clean(s);
        }
        if let Some(category) = CATS.iter().find(|c| c["id"] == self.kategorie) {
            if self.massnahme.is_empty() {
                self.massnahme = format!(
                    "Prüfvorschlag: {}",
                    category["methode"].as_str().unwrap_or("")
                );
            }
            if self.nachtest.is_empty() {
                self.nachtest = category["abnahmekriterium"].as_str().unwrap_or("").into();
            }
        }
        Ok(())
    }
}
pub static CATS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let mut r = csv::Reader::from_reader(CATALOG);
    let heads = r.headers().unwrap().clone();
    r.records()
        .map(|r| {
            Value::Object(
                heads
                    .iter()
                    .zip(r.unwrap().iter())
                    .map(|(k, v)| (k.to_string(), json!(v)))
                    .collect(),
            )
        })
        .collect()
});
pub fn open(path: &Path) -> Result<Connection> {
    let mut c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(15))?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
    let version: i32 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(version <= 15, "Datenbank benötigt eine neuere Version");
    if version == 0 {
        c.execute_batch("BEGIN IMMEDIATE;
 CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY,name TEXT NOT NULL UNIQUE,root TEXT,at TEXT,zone TEXT NOT NULL DEFAULT 'Europe/Berlin',provider TEXT DEFAULT 'Offline',model TEXT DEFAULT '');
 CREATE TABLE IF NOT EXISTS issues(p INTEGER REFERENCES projects(id),key TEXT,data TEXT NOT NULL,stage TEXT DEFAULT '',note TEXT DEFAULT '',PRIMARY KEY(p,key));
 CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY,p INTEGER REFERENCES projects(id),at TEXT,label TEXT);
 CREATE TABLE IF NOT EXISTS reports(id INTEGER PRIMARY KEY,p INTEGER REFERENCES projects(id),at TEXT,data TEXT,digest TEXT);
 CREATE TABLE IF NOT EXISTS occurrences(p INTEGER REFERENCES projects(id),date TEXT,PRIMARY KEY(p,date));
 CREATE TABLE IF NOT EXISTS handoffs(id TEXT PRIMARY KEY,p INTEGER REFERENCES projects(id),digest TEXT,answer TEXT);
 CREATE TABLE IF NOT EXISTS model_days(p INTEGER REFERENCES projects(id),day TEXT,PRIMARY KEY(p,day));
 PRAGMA user_version=1;COMMIT;")?;
    }
    if version < 2 {
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))? < 2 {
            tx.execute_batch("CREATE TABLE skills(p INTEGER REFERENCES projects(id),key TEXT,PRIMARY KEY(p,key));
                CREATE TABLE agents(id INTEGER PRIMARY KEY,p INTEGER REFERENCES projects(id),name TEXT NOT NULL,skills TEXT NOT NULL,last_run TEXT,hits INTEGER,UNIQUE(p,name));
                CREATE TABLE traffic(id INTEGER PRIMARY KEY,p INTEGER REFERENCES projects(id),source TEXT,position INTEGER,entry TEXT,UNIQUE(p,source,position));
                CREATE INDEX traffic_project ON traffic(p,id);
                CREATE TABLE sample_archive(p INTEGER,kind TEXT,original TEXT);")?;
            tx.execute_batch("PRAGMA user_version=2;")?;
        }
        tx.commit()?;
    }
    if version < 3 {
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS tool_runs(p INTEGER REFERENCES projects(id),tool TEXT,at TEXT NOT NULL,hits INTEGER,detail TEXT NOT NULL,PRIMARY KEY(p,tool)); PRAGMA user_version=3; COMMIT;")?;
    }
    if version < 4 {
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS ast_rules(id INTEGER PRIMARY KEY, p INTEGER NOT NULL REFERENCES projects(id), name TEXT NOT NULL, language TEXT NOT NULL, pattern TEXT NOT NULL, UNIQUE(p,name)); PRAGMA user_version=4; COMMIT;")?;
    }
    if version < 5 {
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS installed_packages(tool TEXT PRIMARY KEY,image TEXT NOT NULL); CREATE TABLE IF NOT EXISTS sboms(p INTEGER PRIMARY KEY REFERENCES projects(id),data TEXT NOT NULL); PRAGMA user_version=5; COMMIT;")?;
    }
    if version < 6 {
        // days holds ISO weekdays ("1" = every Monday, "1234567" = daily, "" = only on request).
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS scans(id INTEGER PRIMARY KEY, p INTEGER NOT NULL REFERENCES projects(id), name TEXT NOT NULL, agents TEXT NOT NULL, days TEXT NOT NULL DEFAULT '', at TEXT NOT NULL DEFAULT '07:00', zone TEXT NOT NULL DEFAULT 'Europe/Berlin', done TEXT, last_run TEXT, hits INTEGER, UNIQUE(p,name)); PRAGMA user_version=6; COMMIT;")?;
    }
    if version < 7 {
        // kind '' runs the agents, 'pentest' adds the review by Claude Code or Codex. running holds its start.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN kind TEXT NOT NULL DEFAULT ''; ALTER TABLE scans ADD COLUMN running TEXT; PRAGMA user_version=7; COMMIT;")?;
    }
    if version < 8 {
        // progress is what a running pentest shows: phase, steps and its last lines.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN progress TEXT; PRAGMA user_version=8; COMMIT;")?;
    }
    if version < 9 {
        // client is who carries out a pentest: Claude Code or Codex, chosen per check. '' falls back to the project's old setting.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN client TEXT NOT NULL DEFAULT ''; PRAGMA user_version=9; COMMIT;")?;
    }
    if version < 10 {
        // focus is the user's own brief of a custom check, deep marks a deep scan. found is when a finding first appeared;
        // older rows only know the day of their report. The agents of the one-click setup get the skills added in this version.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN focus TEXT NOT NULL DEFAULT ''; ALTER TABLE scans ADD COLUMN deep INTEGER NOT NULL DEFAULT 0; ALTER TABLE issues ADD COLUMN found TEXT; UPDATE issues SET found=json_extract(data,'$.berichtstag');
            UPDATE agents SET skills=json_insert(skills,'$[#]','semgrep.drf','$[#]','semgrep.settings') WHERE name='Backend (Django)' AND skills NOT LIKE '%semgrep.drf%';
            UPDATE agents SET skills=json_insert(skills,'$[#]','semgrep.client') WHERE name='Frontend (Vue)' AND skills NOT LIKE '%semgrep.client%';
            UPDATE agents SET skills=json_insert(skills,'$[#]','semgrep.compose') WHERE name='Container' AND skills NOT LIKE '%semgrep.compose%';
            INSERT OR IGNORE INTO skills SELECT a.p,s.value FROM agents a,json_each(a.skills) s WHERE s.value IN ('semgrep.drf','semgrep.settings','semgrep.client','semgrep.compose');
            PRAGMA user_version=10; COMMIT;")?;
    }
    if version < 11 {
        // sightings says which check reported a finding and when it last did. A pentest's own findings carry its name,
        // so they are known from the start; a tool's hint is first tied to a check when that check runs again.
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE sightings(p INTEGER REFERENCES projects(id),key TEXT,scan INTEGER,at TEXT,PRIMARY KEY(p,key,scan));
            INSERT INTO sightings SELECT i.p,i.key,s.id,coalesce(i.found,s.last_run,'') FROM issues i JOIN scans s ON s.p=i.p AND json_extract(i.data,'$.bericht')='Pentest · '||s.name;
            PRAGMA user_version=11; COMMIT;")?;
    }
    if version < 12 {
        // The models a check can be set to, per program and for every project; a check without one runs the program's own.
        // Use the identifiers accepted by each client's model flag.
        c.execute_batch("BEGIN IMMEDIATE; CREATE TABLE ai_models(client TEXT NOT NULL,name TEXT NOT NULL,PRIMARY KEY(client,name));
            INSERT INTO ai_models VALUES('Claude Code','fable'),('Claude Code','opus'),('Claude Code','sonnet'),('Claude Code','haiku'),
                ('Codex','gpt-6.3-astra');
            ALTER TABLE scans ADD COLUMN model TEXT NOT NULL DEFAULT ''; PRAGMA user_version=12; COMMIT;")?;
    }
    if version < 13 {
        // What a deep scan has finished: its plan of areas, then one result per area. A run that fails goes on from there.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN parts TEXT; PRAGMA user_version=13; COMMIT;")?;
    }
    if version < 14 {
        // topic names a built-in review other than the security pentest: scalability, AI slop and the like.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN topic TEXT NOT NULL DEFAULT ''; PRAGMA user_version=14; COMMIT;")?;
    }
    if version < 15 {
        // team is how many areas a deep scan reviews at the same time.
        c.execute_batch("BEGIN IMMEDIATE; ALTER TABLE scans ADD COLUMN team INTEGER NOT NULL DEFAULT 3; PRAGMA user_version=15; COMMIT;")?;
    }
    Ok(c)
}
pub fn log(c: &Connection, p: i64, label: &str) -> Result<()> {
    c.execute(
        "INSERT INTO events(p,at,label) VALUES(?,?,?)",
        params![p, now(), clean(label)],
    )?;
    Ok(())
}
pub fn parse(bytes: &[u8], ext: &str, source: &str) -> Result<Vec<Issue>> {
    ensure!(bytes.len() <= 8_000_000, "Datei überschreitet 8 MB");
    let mut rows: Vec<Issue> = match ext {
        "csv" => csv::Reader::from_reader(bytes)
            .deserialize()
            .collect::<Result<_, _>>()?,
        "json" => {
            let v: Value = serde_json::from_slice(bytes)?;
            if v.get("runs").is_some() {
                return crate::scanners::sarif(bytes, source, None);
            }
            if v.get("results").is_some() {
                return crate::scanners::osv(&v, source);
            }
            serde_json::from_value(v)?
        }
        "sarif" => return crate::scanners::sarif(bytes, source, None),
        _ => return Err(anyhow!("CSV, JSON oder SARIF erwartet")),
    };
    ensure!(
        !rows.is_empty() && rows.len() <= 10000,
        "Import erwartet 1 bis 10.000 Befunde"
    );
    let mut ids = std::collections::HashSet::new();
    for r in &mut rows {
        r.validate()?;
        ensure!(
            ids.insert(r.key()),
            "Doppelte Herkunfts-ID innerhalb der Datei"
        );
    }
    Ok(rows)
}
pub fn upsert(c: &Connection, p: i64, rows: &[Issue]) -> Result<()> {
    let mut q=c.prepare("INSERT INTO issues(p,key,data,found) VALUES(?,?,?,?) ON CONFLICT(p,key) DO UPDATE SET data=excluded.data")?;
    let at = now();
    for r in rows {
        q.execute(params![p, r.key(), serde_json::to_string(r)?, at])?;
    }
    Ok(())
}
/// Remembers that this check reported these findings in the run that just ended.
pub fn sighted(c: &Connection, p: i64, scan: i64, rows: &[Issue]) -> Result<()> {
    let mut q = c.prepare("INSERT OR REPLACE INTO sightings(p,key,scan,at) VALUES(?,?,?,?)")?;
    let at = now();
    for r in rows {
        q.execute(params![p, r.key(), scan, at])?;
    }
    Ok(())
}
pub fn issues(c: &Connection, p: i64) -> Result<Vec<Value>> {
    let mut q = c.prepare("SELECT key,data,stage,note,found FROM issues WHERE p=? ORDER BY key")?;
    let rows = q.query_map([p], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    let mut out = vec![];
    for r in rows {
        let (key, data, stage, note, found) = r?;
        let mut v: Value = serde_json::from_str(&data)?;
        v["gefunden"] = json!(found);
        v["key"] = json!(key);
        v["stage"] = json!(stage);
        v["note"] = json!(note);
        out.push(v);
    }
    Ok(out)
}
pub fn list(c: &Connection, sql: &str, p: i64) -> Result<Vec<Value>> {
    let mut q = c.prepare(sql)?;
    let rows = q.query_map([p], |r| r.get::<_, String>(0))?;
    rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
}
pub fn snapshot(c: &Connection, p: i64) -> Result<i64> {
    let name: String = c.query_row("SELECT name FROM projects WHERE id=?", [p], |r| r.get(0))?;
    let at = now();
    let rows = issues(c, p)?;
    let events = list(
        c,
        "SELECT json_object('at',at,'label',label) FROM events WHERE p=? ORDER BY id",
        p,
    )?;
    let data = serde_json::to_string_pretty(
        &json!({"schema":1,"title":format!("Prüfbericht · {name}"),"summary":"","project":name,"at":at,"issues":rows,"events":events,"grenzen":"Lokale Einzelregeln und Angaben der Quellen. Weitere fachliche Prüfziele und nicht zugeordnete Prüfkriterien bleiben offen."}),
    )?;
    c.execute(
        "INSERT INTO reports(p,at,data,digest) VALUES(?,?,?,?)",
        params![p, at, data, hash(data.as_bytes())],
    )?;
    Ok(c.last_insert_rowid())
}
