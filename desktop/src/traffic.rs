use crate::{
    checks::bounded,
    store::{clean, hash, log},
};
use anyhow::{anyhow, ensure, Result};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Archive {
    log: HarLog,
}
#[derive(Deserialize)]
struct HarLog {
    entries: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "startedDateTime")]
    at: String,
    request: Request,
    response: Response,
    time: f64,
}
#[derive(Deserialize)]
struct Request {
    method: String,
    url: String,
}
#[derive(Deserialize)]
struct Response {
    status: u16,
}

pub fn import(c: &mut Connection, p: i64) -> Result<Value> {
    let Some(file) = rfd::FileDialog::new()
        .add_filter("HTTP Archive", &["har"])
        .pick_file()
    else {
        return Ok(Value::Null);
    };
    let n = ingest(c, p, &bounded(&file, 16_000_000)?)?;
    Ok(json!(format!("{n} neue Requests")))
}
pub fn ingest(c: &mut Connection, p: i64, bytes: &[u8]) -> Result<usize> {
    let har: Archive = serde_json::from_slice(bytes)?;
    ensure!(
        har.log.entries.len() <= 20000,
        "Maximal 20.000 Requests je Datei"
    );
    let file_id = hash(bytes);
    let tx = c.transaction()?;
    let mut count = 0;
    for (index, e) in har.log.entries.iter().enumerate() {
        let url = tauri::Url::parse(&e.request.url)?;
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        ensure!(
            e.response.status <= 599
                && !e.request.method.is_empty()
                && e.request.method.len() <= 24
                && e.request
                    .method
                    .bytes()
                    .all(|b| b.is_ascii_alphabetic() || b == b'-'),
            "Ungültige HAR-Metadaten"
        );
        let at = chrono::DateTime::parse_from_rfc3339(&e.at)
            .map_err(|_| anyhow!("Ungültiger HAR-Zeitstempel"))?
            .to_utc()
            .to_rfc3339();
        let row = json!({"at":at,"origin":url.origin().ascii_serialization(),"path":clean(url.path()),"method":e.request.method.to_uppercase(),"status":e.response.status,"ms":e.time.max(0.0).round() as u64});
        count += tx.execute(
            "INSERT OR IGNORE INTO traffic(p,source,position,entry) VALUES(?,?,?,?)",
            params![p, file_id, index, row.to_string()],
        )?;
    }
    if count > 0 {
        log(&tx, p, &format!("{count} Requests importiert"))?
    }
    tx.commit()?;
    Ok(count)
}

/// A path with its record numbers taken out, so every call of one endpoint counts together.
/// ponytail: numbers, UUIDs and long hex values only; slugs stay paths of their own.
fn shape(path: &str) -> String {
    let id = |s: &str| {
        !s.is_empty()
            && (s.bytes().all(|b| b.is_ascii_digit())
                || s.len() >= 16 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
    };
    path.split('/')
        .map(|s| if id(s) { ":id" } else { s })
        .collect::<Vec<_>>()
        .join("/")
}
/// The recorded traffic per endpoint, the one with the largest share of the total time first:
/// calls, median and 95th percentile of the duration, errors, and the rhythm when it is called at a steady interval.
pub fn load(c: &Connection, p: i64) -> Result<Vec<Value>> {
    let mut q = c.prepare("SELECT json_extract(entry,'$.method'),json_extract(entry,'$.origin'),json_extract(entry,'$.path'),json_extract(entry,'$.at'),json_extract(entry,'$.ms'),json_extract(entry,'$.status') FROM traffic WHERE p=?")?;
    let mut groups = std::collections::BTreeMap::<_, Vec<(i64, i64, i64)>>::new();
    for row in q.query_map([p], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get(4)?,
            r.get(5)?,
        ))
    })? {
        let (method, origin, path, at, ms, status) = row?;
        let at = chrono::DateTime::parse_from_rfc3339(&at).map_or(0, |t| t.timestamp_millis());
        groups
            .entry((method, origin, shape(&path)))
            .or_default()
            .push((at, ms, status));
    }
    let total = groups.values().flatten().map(|r| r.1).sum::<i64>().max(1);
    let mid = |v: &[i64]| v[v.len() / 2];
    let mut rows: Vec<Value> = groups
        .into_iter()
        .map(|((method, origin, path), mut calls)| {
            calls.sort();
            let mut gaps: Vec<i64> = calls.windows(2).map(|w| w[1].0 - w[0].0).collect();
            gaps.sort();
            let mut ms: Vec<i64> = calls.iter().map(|r| r.1).collect();
            ms.sort();
            let sum: i64 = ms.iter().sum();
            // Steady means: at least five calls, and half of the gaps within a quarter of the median gap.
            let every = (calls.len() >= 5).then(|| mid(&gaps)).filter(|m| *m > 0 && gaps.iter().filter(|g| (*g - m).abs() * 4 <= *m).count() * 2 >= gaps.len());
            json!({"method":method,"origin":origin,"path":path,"n":calls.len(),"ms":mid(&ms),"p95":ms[(ms.len() * 95).div_ceil(100) - 1],
                "errors":calls.iter().filter(|r| r.2 >= 400 || r.2 == 0).count(),"sum":sum,"share":sum * 100 / total,"every":every})
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r["sum"].as_i64()));
    Ok(rows)
}

pub fn page(c: &Connection, p: i64, query: &str, offset: u32) -> Result<Value> {
    ensure!(query.chars().count() <= 180, "Suchtext zu lang");
    let filter=" FROM traffic WHERE p=?1 AND (?2='' OR instr(lower(json_extract(entry,'$.method')||' '||json_extract(entry,'$.origin')||json_extract(entry,'$.path')||' '||json_extract(entry,'$.status')),lower(?2))>0)";
    let total: u32 = c.query_row(
        &format!("SELECT count(*){filter}"),
        params![p, query],
        |r| r.get(0),
    )?;
    let offset = offset.min(total.saturating_sub(1) / 100 * 100);
    let mut q = c.prepare(&format!(
        "SELECT json_set(entry,'$.id',id){filter} ORDER BY id DESC LIMIT 100 OFFSET ?3"
    ))?;
    let rows = q
        .query_map(params![p, query, offset], |r| r.get::<_, String>(0))?
        .map(|r| Ok(serde_json::from_str::<Value>(&r?)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"rows":rows,"total":total,"offset":offset}))
}
