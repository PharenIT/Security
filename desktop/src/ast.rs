use crate::{scanners, store::clean};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{fs, path::Path};

pub const SKILL: &str = "ast.structure";
const LANGUAGES: &[(&str, &[&str])] = &[
    ("JavaScript", &["js", "jsx", "mjs", "cjs"]),
    ("TypeScript", &["ts", "mts", "cts", "vue"]),
    ("Tsx", &["tsx"]),
    ("Python", &["py"]),
    ("Swift", &["swift"]),
];
pub fn languages() -> Vec<&'static str> {
    LANGUAGES.iter().map(|l| l.0).collect()
}

#[derive(Debug, PartialEq)]
pub struct Rule {
    id: i64,
    name: String,
    language: String,
    pattern: String,
}
impl Rule {
    pub fn key(&self) -> String {
        format!("ast.custom.{}", self.id)
    }
    pub fn entry(&self) -> Value {
        json!({"id":self.key(),"ruleId":self.id,"engine":"ast-grep","name":self.name,"title":self.name,
            "input":self.language,"detail":self.pattern,"available":scanners::ast_available()})
    }
}

pub fn project_rules(c: &Connection, p: i64) -> Result<Vec<Rule>> {
    let mut stmt =
        c.prepare("SELECT id,name,language,pattern FROM ast_rules WHERE p=? ORDER BY id DESC")?;
    let rows = stmt.query_map([p], |r| {
        Ok(Rule {
            id: r.get(0)?,
            name: r.get(1)?,
            language: r.get(2)?,
            pattern: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
fn matches_file(lang: &str, path: &Path) -> bool {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    LANGUAGES
        .iter()
        .any(|(l, exts)| *l == lang && exts.contains(&ext))
}
pub fn preset_file(path: &Path) -> bool {
    ["JavaScript", "TypeScript", "Tsx", "Python"]
        .iter()
        .any(|l| matches_file(l, path))
}
pub fn custom_file(key: &str, path: &Path, rules: &[Rule]) -> bool {
    let Some(id) = key
        .strip_prefix("ast.custom.")
        .and_then(|s| s.parse::<i64>().ok())
    else {
        return false;
    };
    rules
        .iter()
        .any(|r| r.id == id && matches_file(&r.language, path))
}
fn write_rule(
    dir: &Path,
    key: &str,
    language: &str,
    matcher: Value,
    message: &str,
    severity: &str,
) -> Result<()> {
    let config =
        json!({"id":key,"language":language,"rule":matcher,"message":message,"severity":severity});
    fs::write(dir.join(format!("{key}.yml")), serde_json::to_vec(&config)?)?;
    Ok(())
}
pub fn prepare(work: &Path, selected: &[String], rules: &[Rule]) -> Result<()> {
    let dir = work.join("ast-rules");
    fs::create_dir(&dir)?;
    fs::write(work.join("ast.yml"), "ruleDirs: [ast-rules]\n")?;
    if selected.iter().any(|s| s == SKILL) {
        for lang in ["JavaScript", "TypeScript", "Tsx"] {
            write_rule(
                &dir,
                &format!("{SKILL}.{lang}"),
                lang,
                json!({"any":[{"pattern":r#"$OBJ.postMessage($MSG, "*")"#},{"pattern":"$OBJ.postMessage($MSG, '*')"}]}),
                "Bei postMessage mit Ziel * prüfen, ob ein fester Zielursprung erforderlich ist.",
                "warning",
            )?;
        }
        write_rule(
            &dir,
            "ast.structure.Python",
            "Python",
            json!({"pattern":"tempfile.mktemp($$$ARGS)"}),
            "Temporäre Datei atomar erstellen, etwa mit tempfile.NamedTemporaryFile.",
            "warning",
        )?;
    }
    for r in rules.iter().filter(|r| selected.contains(&r.key())) {
        write_rule(
            &dir,
            &r.key(),
            &r.language,
            json!({"pattern":r.pattern}),
            "Treffer für eigene Projektregel",
            "info",
        )?;
    }
    Ok(())
}
pub fn title<'a>(report: &str, rules: &'a [Rule]) -> Option<&'a str> {
    let id = report
        .strip_prefix("ast-grep · ast.custom.")?
        .parse::<i64>()
        .ok()?;
    rules.iter().find(|r| r.id == id).map(|r| r.name.as_str())
}
pub fn save(
    c: &mut Connection,
    p: i64,
    id: Option<i64>,
    name: String,
    language: String,
    pattern: String,
) -> Result<String> {
    let name = clean(name.trim());
    let pattern = pattern.trim().to_owned();
    ensure!(
        !name.is_empty() && name.chars().count() <= 80,
        "Name benötigt 1–80 Zeichen"
    );
    ensure!(
        languages().contains(&language.as_str()),
        "Unbekannte Regelsprache"
    );
    ensure!(
        !pattern.is_empty() && pattern.chars().count() <= 3000 && !pattern.contains('\0'),
        "Codemuster benötigt 1–3000 Zeichen"
    );
    let rule = Rule {
        id: id.unwrap_or(0),
        name,
        language,
        pattern,
    };
    let tmp = tempfile::tempdir()?;
    fs::create_dir(tmp.path().join("source"))?;
    prepare(tmp.path(), &[rule.key()], std::slice::from_ref(&rule))?;
    scanners::run_ast(tmp.path())
        .context("Regelprüfung fehlgeschlagen. Sprache und Muster prüfen.")?;
    let tx = c.transaction()?;
    let row = if let Some(id) = id {
        ensure!(
            tx.execute(
                "UPDATE ast_rules SET name=?,language=?,pattern=? WHERE id=? AND p=?",
                params![rule.name, rule.language, rule.pattern, id, p]
            )? == 1,
            "Regel gehört nicht zu diesem Projekt"
        );
        id
    } else {
        let count: i64 = tx.query_row("SELECT count(*) FROM ast_rules WHERE p=?", [p], |r| {
            r.get(0)
        })?;
        ensure!(count < 100, "Maximal 100 eigene Regeln pro Projekt");
        tx.execute(
            "INSERT INTO ast_rules(p,name,language,pattern) VALUES(?,?,?,?)",
            params![p, rule.name, rule.language, rule.pattern],
        )?;
        tx.last_insert_rowid()
    };
    let key = format!("ast.custom.{row}");
    tx.execute("INSERT OR IGNORE INTO skills VALUES(?,?)", params![p, key])?;
    tx.commit()?;
    Ok(key)
}
