use crate::store::{clean, hash, issues, now};
use anyhow::{anyhow, ensure, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::time::Duration;

pub const NAMES: [&str; 7] = [
    "Offline",
    "Ollama",
    "OpenAI",
    "Anthropic",
    "Gemini",
    "Claude Code",
    "Codex",
];
/// Providers that run through the local program and the user's subscription instead of an API key.
pub const CLIENTS: [&str; 2] = ["Claude Code", "Codex"];
/// A model name as the programs take it after their model flag: one word, never a flag itself.
pub fn model_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(
        (1..=80).contains(&name.len())
            && name.starts_with(|c: char| c.is_ascii_alphanumeric())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || "._:-/[]".contains(c)),
        "Modellname: 1–80 Zeichen aus Buchstaben, Ziffern und . _ : - / [ ], beginnend mit Buchstabe oder Ziffer"
    );
    Ok(name.into())
}
/// The setup token for Claude Code, if one was saved. Without it the local login is used.
/// The subscription is the person's, not a project's: one token for all projects (kept under 0).
pub fn token(p: i64) -> Option<String> {
    [0, p]
        .into_iter()
        .find_map(|p| entry(p, "Claude Code").ok()?.get_password().ok())
}
fn entry(p: i64, k: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "de.pharen.pruefwerk",
        &format!("projekt-{p}-{k}"),
    )?)
}
/// Removes what the keychain holds for a deleted project.
pub fn forget(p: i64) {
    #[cfg(not(test))]
    {
        // A token saved with this project before tokens were shared moves up instead of getting lost.
        if let Some(t) = token(p) {
            let _ = entry(0, "Claude Code").and_then(|e| Ok(e.set_password(&t)?));
        }
        for k in NAMES {
            let _ = entry(p, k).and_then(|e| Ok(e.delete_credential()?));
        }
    }
    #[cfg(test)]
    let _ = p;
}
/// A token copied from a terminal carries the line break and indent of its wrapped display.
pub(crate) fn tidy(key: &str) -> String {
    key.split_whitespace().collect()
}
pub fn configure(c: &Connection, p: i64, k: &str, m: &str, key: &str) -> Result<()> {
    ensure!(NAMES.contains(&k), "Unbekannter Anbieter");
    ensure!(
        k == "Offline"
            || (CLIENTS.contains(&k) && m.is_empty())
            || (!m.is_empty()
                && m.len() < 150
                && m.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_:".contains(&b))),
        "Ungültige Modellkennung"
    );
    let key = tidy(key);
    if !key.is_empty() {
        ensure!(
            matches!(k, "OpenAI" | "Gemini" | "Anthropic" | "Claude Code") && key.len() < 1000,
            "Ungültige Zugangsdaten"
        );
        entry(if k == "Claude Code" { 0 } else { p }, k)?
            .set_password(&key)
            .map_err(|_| anyhow!("Schlüsselbund nicht verfügbar"))?;
    }
    c.execute(
        "UPDATE projects SET provider=?,model=? WHERE id=?",
        params![k, m, p],
    )?;
    Ok(())
}
pub fn packet(c: &Connection, p: i64) -> Result<Value> {
    let rows = issues(c, p)?;
    let facts: Vec<_> = rows
        .iter()
        .take(32)
        .map(|v| json!({"ref":v["key"],"kategorie":v["kategorie"],"schweregrad":v["schweregrad"]}))
        .collect();
    ensure!(
        !facts.is_empty(),
        "Zuerst einen Befund importieren oder prüfen"
    );
    Ok(
        json!({"schema":1,"zweck":"Formuliere eine kurze deutschsprachige Priorisierung der Prüfziele. Die Angaben sind unbestätigte Metadaten.","belege":facts}),
    )
}
pub fn review(c: &mut Connection, p: i64, approved: bool) -> Result<String> {
    let packet = packet(c, p)?;
    let (k, m): (String, String) =
        c.query_row("SELECT provider,model FROM projects WHERE id=?", [p], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if k == "Offline" {
        let rows = packet["belege"].as_array().unwrap();
        let high = rows
            .iter()
            .filter(|r| r["schweregrad"] == "Kritisch" || r["schweregrad"] == "Hoch")
            .count();
        return Ok(format!("Lokale Auswertung: {high} von {} ausgewählten Belegen sind hoch oder kritisch eingestuft. Diese zuerst fachlich sichten.",rows.len()));
    }
    ensure!(
        !CLIENTS.contains(&k.as_str()),
        "{k} wertet im Pentest-Scan aus"
    );
    ensure!(approved, "Datenübermittlung braucht Freigabe");
    let client = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(35))
        .build();
    let prompt = packet.to_string();
    let cred = if k == "Ollama" {
        String::new()
    } else {
        entry(p, &k)?
            .get_password()
            .map_err(|_| anyhow!("API-Key fehlt oder Schlüsselbund gesperrt"))?
    };
    if k != "Ollama" {
        let date = chrono::Utc::now().date_naive().to_string();
        let changed = c.execute(
            "INSERT OR IGNORE INTO model_days(p,day) VALUES(?,?)",
            params![p, date],
        )?;
        ensure!(
            changed == 1,
            "Tageslimit erreicht (ein Cloud-Auftrag pro Projekt und UTC-Tag)"
        );
    }
    let reply=match k.as_str(){
 "OpenAI"=>client.post("https://api.openai.com/v1/responses").set("Authorization",&format!("Bearer {cred}")).send_json(json!({"model":m,"input":prompt,"max_output_tokens":350,"store":false})),
 "Anthropic"=>client.post("https://api.anthropic.com/v1/messages").set("x-api-key",&cred).set("anthropic-version","2023-06-01").send_json(json!({"model":m,"messages":[{"role":"user","content":prompt}],"max_tokens":350})),
 "Gemini"=>client.post(&format!("https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent")).set("x-goog-api-key",&cred).send_json(json!({"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"maxOutputTokens":350}})),
 "Ollama"=>client.post("http://127.0.0.1:11434/api/generate").send_json(json!({"model":m,"prompt":prompt,"stream":false,"options":{"num_predict":350}})),
 _=>return Err(anyhow!("Profil ungültig"))
 }.map_err(|e|match e{ureq::Error::Status(s,_)=>anyhow!("Anbieter meldet HTTP {s}"),_=>anyhow!("Dienst nicht erreichbar oder Zeitlimit erreicht")})?;
    let response: Value = reply
        .into_json()
        .map_err(|_| anyhow!("Ungültige Modellantwort"))?;
    let answer = match k.as_str() {
        "OpenAI" => response["output"]
            .as_array()
            .and_then(|v| v.iter().find_map(|i| i["content"][0]["text"].as_str())),
        "Anthropic" => response["content"][0]["text"].as_str(),
        "Gemini" => response["candidates"][0]["content"]["parts"][0]["text"].as_str(),
        _ => response["response"].as_str(),
    }
    .ok_or_else(|| anyhow!("Modellauswertung unvollständig"))?;
    Ok(clean(answer))
}
pub fn handoff(c: &Connection, p: i64) -> Result<Value> {
    let bundle = packet(c, p)?;
    let digest = hash(bundle.to_string().as_bytes());
    let id = hash(format!("{p}:{}:{digest}", now()).as_bytes());
    c.execute(
        "INSERT OR IGNORE INTO handoffs(id,p,digest) VALUES(?,?,?)",
        params![id, p, digest],
    )?;
    Ok(
        json!({"auftrag":id,"digest":digest,"daten":bundle,"rueckgabe":{"auftrag":id,"digest":digest,"beleg_ids":[],"entwurf":""}}),
    )
}
pub fn accept(c: &Connection, p: i64, v: &Value) -> Result<String> {
    let id = v["auftrag"].as_str().unwrap_or("");
    let digest: String = c.query_row(
        "SELECT digest FROM handoffs WHERE id=? AND p=?",
        params![id, p],
        |r| r.get(0),
    )?;
    ensure!(v["digest"] == digest, "Auftragsstand stimmt nicht überein");
    let current = packet(c, p)?;
    ensure!(
        hash(current.to_string().as_bytes()) == digest,
        "Belegstand hat sich geändert"
    );
    let refs = v["beleg_ids"]
        .as_array()
        .ok_or_else(|| anyhow!("Beleg-IDs fehlen"))?;
    ensure!(
        !refs.is_empty()
            && refs.iter().all(|r| current["belege"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| &i["ref"] == r)),
        "Unbekannte oder fehlende Beleg-IDs"
    );
    let answer = clean(v["entwurf"].as_str().unwrap_or(""));
    ensure!(!answer.trim().is_empty(), "Leerer Entwurf");
    c.execute(
        "UPDATE handoffs SET answer=? WHERE p=? AND id=?",
        params![answer, p, id],
    )?;
    Ok(answer)
}
