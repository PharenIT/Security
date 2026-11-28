//! Evaluate a recorded normal user journey. Accept only allowlisted metadata, never request bodies.
use anyhow::{ensure, Result};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub role: String,
    pub revision: String,
    pub login_status: u16,
    pub http_only: Option<bool>,
    pub allowed_documents: Vec<String>,
    pub returned_documents: Vec<String>,
    pub tool_budget: u32,
    pub tool_calls: u32,
}
pub fn evaluate(t: &Trace) -> Result<Vec<(&'static str, &'static str)>> {
    ensure!(
        !t.role.trim().is_empty()
            && !t.revision.trim().is_empty()
            && t.role.len() < 80
            && t.revision.len() < 100,
        "Rolle und Revision werden benötigt"
    );
    ensure!(
        (100..600).contains(&t.login_status)
            && t.allowed_documents.len() <= 2000
            && t.returned_documents.len() <= 2000,
        "Ungültige Ablaufmetadaten"
    );
    if !(200..300).contains(&t.login_status) {
        return Ok(vec![
            ("Login", "fehlgeschlagen"),
            ("HttpOnly", "blockiert"),
            ("Dokumentfreigabe", "blockiert"),
            ("Werkzeugbudget", "blockiert"),
        ]);
    }
    let allowed = t
        .allowed_documents
        .iter()
        .collect::<std::collections::HashSet<_>>();
    Ok(vec![
        ("Login", "bestanden"),
        (
            "HttpOnly",
            match t.http_only {
                Some(true) => "bestanden",
                Some(false) => "abweichend",
                None => "unbelegt",
            },
        ),
        (
            "Dokumentfreigabe",
            if t.returned_documents.is_empty() {
                "unbelegt"
            } else if t.returned_documents.iter().all(|d| allowed.contains(d)) {
                "bestanden"
            } else {
                "abweichend"
            },
        ),
        (
            "Werkzeugbudget",
            if t.tool_calls <= t.tool_budget {
                "bestanden"
            } else {
                "abweichend"
            },
        ),
    ])
}
pub fn describe(t: &Trace) -> Result<String> {
    let steps = evaluate(t)?
        .into_iter()
        .map(|(k, v)| format!("{k} {v}"))
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(format!(
        "{} / {} · {steps}",
        crate::store::clean(&t.role),
        crate::store::clean(&t.revision)
    ))
}
