use serde_json::{json, Value};
fn val<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
const LEVELS: [&str; 4] = ["Kritisch", "Hoch", "Mittel", "Niedrig"];
const STYLE: &str = include_str!("pentest-bericht.css");
fn texts(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}
// Escaped text with `code` spans; every line becomes its own paragraph.
fn inline(s: &str) -> String {
    escape(s)
        .split('`')
        .enumerate()
        .map(|(i, part)| {
            if i % 2 == 1 {
                format!("<code>{part}</code>")
            } else {
                part.into()
            }
        })
        .collect()
}
fn rich(s: &str) -> String {
    s.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| format!("<p>{}</p>", inline(l)))
        .collect()
}
fn items(tag: &str, v: &Value) -> String {
    let rows: String = texts(v)
        .map(|s| format!("<li>{}</li>", inline(s)))
        .collect();
    if rows.is_empty() {
        String::new()
    } else {
        format!("<{tag}>{rows}</{tag}>")
    }
}
/// A number the source already wrote in front of a step or measure is dropped; the report numbers itself.
fn bare(s: &str) -> &str {
    s.split_once(['.', ')'])
        .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .map_or(s, |x| x.1.trim_start())
}
/// A snapshot without a pentest run, in the shape the report template prints.
fn plain(v: &Value) -> Value {
    fn lines(s: &str) -> Vec<&str> {
        s.lines()
            .filter(|l| !l.trim().is_empty())
            .map(bare)
            .collect()
    }
    let mut rows: Vec<Value> = v["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let (state, stage) = (val(r, "zustand"), val(r, "stage"));
            let page = r["detailseite"].as_u64().filter(|n| *n > 0);
            json!({
                "id": r["id"], "titel": r["titel"], "schweregrad": r["schweregrad"],
                "zustand": if state.starts_with("Behoben") || stage == "Nachtest bestanden" { "Behoben" }
                    else if state == "Zur Sichtung" && stage.is_empty() { "Neu" }
                    else if stage.is_empty() { state.trim_end_matches(" laut Quelle") } else { stage },
                "ort": format!("{}{}", val(r, "quelle"), page.map(|n| format!(", S. {n}")).unwrap_or_default()),
                "beschreibung": r["evidenz"],
                "nachweis": lines(val(r, "nachtest")),
                "behebung": lines(val(r, "massnahme")),
            })
        })
        .collect();
    rows.sort_by_key(level);
    json!({ "befunde": rows })
}
// ponytail: the template has four levels; "Hinweis" and anything unknown print as "Niedrig".
/// The colour of an endpoint on the map: red for a finding, amber when something stands out,
/// green only when both verdicts are good, grey when it was listed but not walked.
fn tone(e: &Value) -> &'static str {
    match (val(e, "sicherheit"), val(e, "skalierung")) {
        ("Befund", _) | (_, "Kritisch") => "l0",
        ("Auffällig", _) | (_, "Mittel") => "l1",
        ("In Ordnung", "Gut") => "l3",
        _ => "lx",
    }
}
fn level(f: &Value) -> usize {
    LEVELS
        .iter()
        .position(|l| f["schweregrad"] == *l)
        .unwrap_or(3)
}
/// Every report in one design: cover, contents, summary, distribution, master table, the findings, appendices.
/// A pentest run brings its own texts; any other snapshot is printed from its findings alone.
pub fn html(v: &Value) -> String {
    let audit = v["pentest"].is_object();
    let converted;
    let t = if audit {
        &v["pentest"]
    } else {
        converted = plain(v);
        &converted
    };
    // A review on another topic than security runs like a pentest, but its report is none.
    let topic = escape(val(&v["pentest"], "thema"));
    let security = audit && topic.is_empty();
    let kind = if security {
        "Penetrationstest-Bericht".into()
    } else if audit {
        format!("Prüfbericht {topic}")
    } else {
        "Prüfbericht".to_string()
    };
    let classes = if audit && !security {
        "Punkte"
    } else {
        "Schwachstellenklassen"
    };
    let project = escape(val(v, "project"));
    let at = val(v, "at");
    let day = match (at.get(8..10), at.get(5..7), at.get(0..4)) {
        (Some(d), Some(m), Some(y)) => format!("{d}.{m}.{y}"),
        _ => at.into(),
    };
    let empty = vec![];
    let findings = t["befunde"].as_array().unwrap_or(&empty);
    let fixed = |f: &Value| f["zustand"] == "Behoben";
    let counts: Vec<(usize, usize)> = (0..4)
        .map(|i| {
            let all: Vec<&Value> = findings.iter().filter(|f| level(f) == i).collect();
            (all.len(), all.iter().filter(|f| fixed(f)).count())
        })
        .collect();
    let pill = |i: usize| format!("<span class='pill l{i}'>{}</span>", LEVELS[i]);
    let model = match val(t, "modell") {
        "" => escape(val(t, "anbieter")),
        m => format!("{} · {}", escape(val(t, "anbieter")), escape(m)),
    };
    // What the run did: older reports have no record of it.
    let run = &t["lauf"];
    let model = match run["sekunden"].as_u64() {
        Some(s) => format!(
            "{model} ({} min, {} Schritte, {} Tokens)",
            s.div_ceil(60),
            run["schritte"].as_u64().unwrap_or(0),
            run["tokens"].as_u64().unwrap_or(0)
        ),
        None => model,
    };
    // CSS strings take the footer text; quotes and backslashes would end it.
    let foot: String = format!(
        "   {kind}   |   Vertraulich   |   {} · {day}",
        val(v, "project")
    )
    .chars()
    .filter(|c| !matches!(c, '"' | '\\' | '\n'))
    .collect();
    let mark = include_str!("../../dist/pharen-mark.svg");
    let mark = mark.split_once("?>").map_or(mark, |x| x.1).trim();
    // The same mark as a small image for the page footer.
    let small = mark
        .replacen("<svg ", "<svg width='9' height='9' fill='#77776f' ", 1)
        .replace('"', "'")
        .replace('\n', " ")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace('#', "%23");
    let rings: String = [71.0, 90.0, 108.5, 127.0, 145.5, 164.0, 182.5, 201.0]
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "<circle r='{r}' stroke-opacity='{:.3}'{}/>",
                0.2 - i as f64 * 0.022,
                if i == 0 {
                    " stroke-dasharray='5 3' stroke-opacity='.45'"
                } else {
                    ""
                }
            )
        })
        .collect();
    let mut out = format!("<!doctype html><html lang='de'><meta charset='utf-8'><meta http-equiv='Content-Security-Policy' content=\"default-src 'none';style-src 'unsafe-inline';img-src data:\"><title>{kind} · {project}</title><style>{}</style>\
<header class='cover'><svg class='rings' viewBox='0 0 210 297' fill='none' stroke='#fff' stroke-width='.25'><g transform='translate(105 334)'>{rings}<circle r='58.6' fill='#1d1d1b' stroke-width='5' stroke-opacity='.06'/><circle r='58.6' stroke-width='2' stroke-opacity='.14'/><circle r='58.6' stroke-width='.5' stroke-opacity='.8'/></g></svg>\
<div class='brand'>{mark}Pharen Security</div><span class='date'>{day}</span><h1>{kind}</h1><p>{}</p><p class='for'>Für {project}</p></header><main{}>",
        STYLE
            .replace("MARKE", &format!("url(\"data:image/svg+xml,{small}\")"))
            .replace("FUSSZEILE", &foot),
        if security { format!("White-Box-Sicherheitsprüfung von {project}") } else if audit { format!("Code-Prüfung von {project} zum Thema {topic}") } else { "Befunde und Stand der Behebung".into() },
        // Findings of a pentest get a page each; a plain list of findings runs on.
        if audit { "" } else { " class='flow'" });
    let cover = !t["abdeckung"].as_array().is_none_or(|a| a.is_empty());

    let entry = |id: &str, n: &str, name: &str| {
        format!("<a href='#{id}'><span>{n}</span>{name}<i><!--S:{id}--></i></a>")
    };
    out.push_str(&format!(
        "<nav><h2 class='first'>Inhalt</h2><section><b>1. Zusammenfassung</b><div>{}{}</div></section><section><b>2. Befunde</b><div>{}{}{}</div></section><section><b>Anhang</b><div>{}{}{}</div></section></nav>",
        entry("s11", "1.1", "Vertraulichkeit"),
        entry("s12", "1.2", "Überblick"),
        entry("s21", "2.1", "Verteilung"),
        entry("s22", "2.2", "Übersicht aller Befunde"),
        entry("s23", "2.3", "Befunde im Detail"),
        entry("aa", "A.", "Umfang und Methodik"),
        if cover { entry("ab", "B.", &format!("Geprüfte {classes}")) } else { String::new() },
        entry("ac", if cover { "C." } else { "B." }, "Glossar"),
    ));

    out.push_str(&format!("<h2 id='s1'>1. Zusammenfassung</h2><h3 id='s11'>1.1 Vertraulichkeit</h3><p>Dieser Bericht enthält vertrauliche Angaben zur Sicherheit von <b>{project}</b>. Er ist nur für die Empfänger bestimmt und darf ohne Zustimmung des Auftraggebers nicht weitergegeben werden.</p>\
<h3 id='s12'>1.2 Überblick</h3><p>{}</p>{}",
        if security {
            format!("Am <b>{day}</b> hat Pharen Security eine <b>White-Box</b>-Prüfung des Quellcodes von {project} durchgeführt. Der Code wurde ausschließlich gelesen. Ziel war, Schwachstellen zu finden, am Code zu belegen und nach Auswirkung zu ordnen.")
        } else if audit {
            format!("Am <b>{day}</b> hat Pharen Security den Quellcode von {project} zum Thema <b>{topic}</b> geprüft. Der Code wurde ausschließlich gelesen. Ziel war, Schwächen zu diesem Thema zu finden, am Code zu belegen und nach Auswirkung zu ordnen.")
        } else {
            format!("Dieser Bericht hält den Stand aller Befunde in {project} am <b>{day}</b> fest: aus Prüfungen, übernommenen Berichten und eigenen Einträgen.")
        },
        rich(val(t, "zusammenfassung"))));
    let scope = items("ul", &t["umfang"]);
    if !scope.is_empty() {
        out.push_str(&format!("<p>Geprüft wurden:</p>{scope}"));
    }
    out.push_str(&format!(
        "<p>{} {} {}: {} kritisch, {} hoch, {} mittel, {} niedrig.</p>",
        if audit {
            "Die Prüfung ergab"
        } else {
            "Der Bericht enthält"
        },
        findings.len(),
        if findings.len() == 1 {
            "Befund"
        } else {
            "Befunde"
        },
        counts[0].0,
        counts[1].0,
        counts[2].0,
        counts[3].0
    ));
    // A heading only stands where the report has something to say under it.
    let part = |title: &str, body: String| {
        if body.is_empty() {
            body
        } else {
            format!("<h4>{title}</h4>{body}")
        }
    };
    out.push_str(&part(
        "Wichtigste Verbesserungen",
        texts(&t["verbesserungen"]).map(rich).collect(),
    ));
    out.push_str(&part("Fazit", rich(val(t, "fazit"))));

    // The axis ends on a multiple of three so its two grid lines are whole numbers.
    let top = counts
        .iter()
        .map(|c| c.0)
        .max()
        .unwrap_or(0)
        .div_ceil(3)
        .max(1)
        * 3;
    out.push_str(&format!(
        "<h2 id='s2'>2. Befunde</h2><h3 id='s21'>2.1 Verteilung</h3><div class='chart'><div class='scale'><span>{top}</span><span>{}</span><span>{}</span><span>0</span></div><div class='plot'>",
        top / 3 * 2,
        top / 3
    ));
    for (i, &(all, done)) in counts.iter().enumerate() {
        // The pale cap of a bar is the share already fixed.
        out.push_str(&format!(
            "<div><i class='l{i}' style='height:{}%'><u style='height:{}%'></u></i></div>",
            all * 100 / top,
            done * 100 / all.max(1)
        ));
    }
    out.push_str("</div></div><table class='dist'><thead><tr>");
    for l in LEVELS {
        out.push_str(&format!("<th>{l}</th>"));
    }
    out.push_str("</tr></thead><tbody><tr>");
    for (all, done) in &counts {
        out.push_str(&format!("<td>{done}/{all} behoben</td>"));
    }
    out.push_str(
        "</tr></tbody></table><p>Die Befunde nach Schweregrad und Stand der Behebung:</p><ul>",
    );
    for (i, &(all, done)) in counts.iter().enumerate() {
        let titles: Vec<String> = findings
            .iter()
            .filter(|f| level(f) == i)
            .take(3)
            .map(|f| escape(val(f, "titel")))
            .collect();
        out.push_str(&match all {
            0 => format!("<li><b>{}</b>: keine Befunde.</li>", LEVELS[i]),
            _ => format!(
                "<li><b>{}</b>: {all} {}, davon {done} behoben. {}{}</li>",
                LEVELS[i],
                if all == 1 { "Befund" } else { "Befunde" },
                titles.join(" · "),
                if all > 3 { " und weitere." } else { "" }
            ),
        });
    }
    out.push_str("</ul><h3 id='s22'>2.2 Übersicht aller Befunde</h3><table><thead><tr><th class='c'>ID</th><th>Titel</th><th class='c'>Status</th><th class='c'>Schweregrad</th></tr></thead><tbody>");
    for (n, f) in findings.iter().enumerate() {
        out.push_str(&format!(
            "<tr{}><td class='c'><a href='#f{n}'>{}</a></td><td>{}</td><td class='c'>{}</td><td class='c l{}'>{}</td></tr>",
            if fixed(f) { " class='fixed'" } else { "" },
            escape(val(f, "id")),
            escape(val(f, "titel")),
            escape(val(f, "zustand")),
            level(f),
            pill(level(f))
        ));
    }
    if findings.is_empty() {
        out.push_str("<tr><td colspan='4'>Keine Befunde.</td></tr>");
    }
    out.push_str("</tbody></table><h3 id='s23'>2.3 Befunde im Detail</h3>");
    for (n, f) in findings.iter().enumerate() {
        out.push_str(&format!(
            "<article id='f{n}'><h3>2.3.{} {} – {}</h3>{}<p class='meta'>Festgestellt in: <code>{}</code> · Status: <span>{}</span></p>{}{}",
            n + 1,
            escape(val(f, "id")),
            escape(val(f, "titel")),
            pill(level(f)),
            escape(val(f, "ort")),
            escape(val(f, "zustand")),
            part("Beschreibung", rich(val(f, "beschreibung"))),
            part("Auswirkung", rich(val(f, "auswirkung"))),
        ));
        let mut proof: String = texts(&f["nachweis"])
            .enumerate()
            .map(|(i, s)| format!("<p><b>Schritt {}:</b> {}</p>", i + 1, inline(bare(s))))
            .collect();
        if !val(f, "ausschnitt").trim().is_empty() {
            proof.push_str(&format!("<pre>{}</pre>", escape(val(f, "ausschnitt"))));
        }
        out.push_str(&part("Nachweis", proof));
        out.push_str(&part("Behebung", items("ul", &f["behebung"])));
        if security {
            out.push_str(&format!(
                "<h4>Referenzen</h4><p><b>CVSS 4.0 · {}:</b> <span class='vec'>{}</span></p>",
                f["cvss"]
                    .as_f64()
                    .map(|n| format!("{n:.1}"))
                    .unwrap_or_else(|| "offen".into()),
                escape(val(f, "vektor"))
            ));
        }
        out.push_str("</article>");
    }

    out.push_str("<h2 id='a'>Anhang</h2><h3 id='aa'>A. Umfang und Methodik</h3>");
    let limits = escape(val(v, "grenzen"));
    if audit {
        out.push_str(&format!("<h3>Methodik</h3><p>Der vollständige Quellcode lag vor und wurde nur lesend untersucht. Vor der Prüfung liefen die Agents des Scans; ihre Treffer gingen als unbestätigte Hinweise ein. Die Auswertung lief im Projektordner mit {model}. {limits}</p>\
<ul><li>Überblick über Aufbau und Einstiegspunkte</li><li>Gezielte Prüfung je Punkt des Prüfplans</li><li>Beleg jedes Befunds am Code mit Datei und Zeile</li><li>Bewertung nach Auswirkung{}</li><li>Nachtest der Befunde aus früheren Läufen</li></ul>", if security { " und CVSS 4.0" } else { "" }));
        if security {
            out.push_str("<h3>Arten von Penetrationstests</h3><table class='types'><thead><tr><th></th><th>Black-Box</th><th>Grey-Box</th><th>White-Box<small>dieser Bericht</small></th></tr></thead><tbody>\
<tr><th>Ziel</th><td>Abwehr gegen einen Angriff von außen prüfen</td><td>Abwehr mit Teilwissen prüfen</td><td>Schwachstellen direkt im Code finden</td></tr>\
<tr><th>Vorwissen</th><td>Kein Einblick, nur die Sicht von außen</td><td>Zugangsdaten und Teilwissen</td><td>Vollständiger Quellcode und Konfiguration</td></tr>\
<tr><th>Stärke</th><td>Sehr nah am echten Angriff</td><td>Effizienter als Black-Box</td><td>Größte Abdeckung, Ursachen direkt sichtbar</td></tr>\
<tr><th>Grenze</th><td>Zeitaufwendig, übersieht leichter etwas</td><td>Verborgene Schwachstellen bleiben eher unentdeckt</td><td>Laufzeitverhalten wird nicht geprüft</td></tr></tbody></table>");
        }
        // The plan the model set itself after its overview, with the findings per topic.
        let plan: String = t["lauf"]["plan"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                format!(
                    "<tr><th>{}</th><td>{}</td><td>{}</td></tr>",
                    escape(val(p, "t")),
                    escape(val(p, "d")),
                    p["n"].as_u64().unwrap_or(0)
                )
            })
            .collect();
        if !plan.is_empty() {
            out.push_str(&format!("<h3>Prüfplan</h3><table class='plan'><thead><tr><th>Thema</th><th>Geprüft</th><th>Befunde</th></tr></thead><tbody>{plan}</tbody></table>"));
        }
        // Every endpoint the review saw; the ones with something to say come first, the ones it did not walk last.
        let mut points: Vec<&Value> = t["endpunkte"].as_array().into_iter().flatten().collect();
        points.sort_by_key(|e| tone(e));
        if !points.is_empty() {
            // The picture: one box per area of the API, one tile per endpoint in the colour of its verdict.
            // ponytail: an area is the first path segment the endpoints do not share.
            let paths: Vec<Vec<&str>> = points
                .iter()
                .map(|e| {
                    val(e, "pfad")
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .collect();
            let shared = (0..)
                .take_while(|&i| {
                    paths[0].get(i).is_some() && paths.iter().all(|p| p.get(i) == paths[0].get(i))
                })
                .count();
            let noun = |n: usize| if n == 1 { "Endpunkt" } else { "Endpunkte" };
            let mut areas = std::collections::BTreeMap::<String, Vec<&Value>>::new();
            for (e, p) in points.iter().zip(&paths) {
                areas
                    .entry(format!("/{}", p[..p.len().min(shared + 1)].join("/")))
                    .or_default()
                    .push(e);
            }
            let map: String = areas
                .iter()
                .map(|(name, list)| {
                    let odd = list
                        .iter()
                        .filter(|e| matches!(tone(e), "l0" | "l1"))
                        .count();
                    let tiles: String = list
                        .iter()
                        .map(|e| {
                            format!("<i class='{}'>{}</i>", tone(e), escape(val(e, "methode")))
                        })
                        .collect();
                    format!(
                        "<div class='area'><b>{}</b><span>{} {}{}</span><p>{tiles}</p></div>",
                        escape(name),
                        list.len(),
                        noun(list.len()),
                        if odd > 0 {
                            format!(" · {odd} auffällig")
                        } else {
                            String::new()
                        }
                    )
                })
                .collect();
            // Security against scaling, counted over the endpoints that were walked.
            let grid: String = ["Befund", "Auffällig", "In Ordnung"]
                .iter()
                .map(|s| {
                    let cells: String = ["Kritisch", "Mittel", "Gut"]
                        .iter()
                        .map(|k| {
                            let n = points
                                .iter()
                                .filter(|e| {
                                    val(e, "sicherheit") == *s && val(e, "skalierung") == *k
                                })
                                .count();
                            format!(
                                "<td class='{}'>{n}</td>",
                                if n > 0 {
                                    tone(&json!({"sicherheit": s, "skalierung": k}))
                                } else {
                                    ""
                                }
                            )
                        })
                        .collect();
                    format!("<tr><th>{s}</th>{cells}</tr>")
                })
                .collect();
            let walked = points.iter().filter(|e| tone(e) != "lx").count();
            let intro = if walked == points.len() {
                format!("Jeder Endpunkt wurde einzeln im Code verfolgt, vom Aufruf bis zur Antwort, und nach Sicherheit und Skalierbarkeit bewertet. {walked} {}, nach Bereich:", noun(walked))
            } else {
                format!("{} {} aus den Routing-Dateien, {walked} davon einzeln im Code verfolgt, vom Aufruf bis zur Antwort, und nach Sicherheit und Skalierbarkeit bewertet. Die grauen sind erfasst, aber nicht einzeln geprüft.", points.len(), noun(points.len()))
            };
            out.push_str(&format!("<h3>Endpunkte</h3><p>{intro}</p><div class='map'>{map}</div>\
<p class='key'><i class='l0'></i>Befund oder kritisch<i class='l1'></i>Auffällig<i class='l3'></i>In Ordnung<i class='lx'></i>Nicht geprüft</p>"));
            if walked > 0 {
                out.push_str(&format!("<table class='matrix'><thead><tr><th>Sicherheit</th><th>Skalierung kritisch</th><th>Skalierung mittel</th><th>Skalierung gut</th></tr></thead><tbody>{grid}</tbody></table>"));
            }
            let rows: String = points
                .iter()
                .map(|e| format!("<tr><th>{} <span class='vec'>{}</span>{}</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    escape(val(e, "methode")), escape(val(e, "pfad")),
                    if val(e, "zweck").is_empty() { String::new() } else { format!("<small>{}</small>", escape(val(e, "zweck"))) }, escape(val(e, "zugang")), escape(val(e, "sicherheit")), escape(val(e, "skalierung")), escape(val(e, "hinweis"))))
                .collect();
            out.push_str(&format!("<table class='points'><thead><tr><th>Endpunkt</th><th>Zugang</th><th>Sicherheit</th><th>Skalierung</th><th>Hinweis</th></tr></thead><tbody>{rows}</tbody></table>"));
        }
        // The fixed list of a full pentest; what the code cannot show is named as such.
        let list: String = t["owasp"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| {
                format!(
                    "<tr><th>{} <span class='vec'>{}</span></th><td>{}</td><td>{}</td></tr>",
                    escape(val(o, "bereich")),
                    escape(val(o, "kennung")),
                    escape(val(o, "status")),
                    escape(val(o, "hinweis"))
                )
            })
            .collect();
        if !list.is_empty() {
            out.push_str(&format!("<h3>OWASP-Prüfliste</h3><p>Abgearbeitet am Quellcode nach dem OWASP Web Security Testing Guide 4.2 und den OWASP API Security Top 10 (2023). Was sich nur am laufenden System feststellen lässt, ist so gekennzeichnet und in dieser Prüfung nicht getestet.</p><table class='points'><thead><tr><th>Bereich</th><th>Stand</th><th>Hinweis</th></tr></thead><tbody>{list}</tbody></table>"));
        }
    } else {
        out.push_str(&format!("<p>Der Bericht fasst die Befunde zusammen, die im Projekt erfasst sind, mit Quelle, Beleg, Maßnahme und Stand der Behebung. {limits}</p>"));
        let log: String = v["events"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                format!(
                    "<li>{} · {}</li>",
                    escape(val(e, "at")),
                    escape(val(e, "label"))
                )
            })
            .collect();
        if !log.is_empty() {
            out.push_str(&format!("<h3>Prüfverlauf</h3><ul>{log}</ul>"));
        }
    }
    if cover {
        out.push_str(&format!("<h3 id='ab'>B. Geprüfte {classes}</h3><p>Geprüft wurde ausdrücklich auf diese {classes}:</p><div class='groups'>"));
        for g in t["abdeckung"].as_array().unwrap_or(&empty) {
            out.push_str(&format!(
                "<section><h4>{}</h4>{}</section>",
                escape(val(g, "gruppe")),
                items("ul", &g["klassen"])
            ));
        }
        out.push_str("</div>");
    }
    out.push_str(&format!(
        "<h3 id='ac'>{} Glossar</h3><dl><dt>Befund</dt><dd>Eine belegte Schwachstelle mit Ort, Auswirkung und Behebung.</dd>{}<dt>Kritisch · Hoch</dt><dd>Unmittelbares Risiko für Daten oder Betrieb; vor dem nächsten Release beheben.</dd><dt>Mittel · Niedrig</dt><dd>Begrenzte Auswirkung oder schwer ausnutzbar; geplant beheben.</dd><dt>Nachtest</dt><dd>Erneute Prüfung eines früheren Befunds. Ist die Ursache beseitigt, gilt er als behoben.</dd>{}</dl></main></html>",
        if cover { "C." } else { "B." },
        if security { "<dt>CVSS 4.0</dt><dd>Standard zur Bewertung von Schwachstellen auf einer Skala von 0 bis 10.</dd>" } else { "" },
        if security { "<dt>White-Box</dt><dd>Prüfung mit vollem Einblick in Quellcode und Konfiguration.</dd>" } else { "" },
    ));
    out
}
/// Page numbers of the link targets in a PDF printed by Chromium, read from its named destinations.
pub(crate) fn pages(pdf: &[u8]) -> std::collections::HashMap<String, usize> {
    let s = String::from_utf8_lossy(pdf);
    let find = |pattern: &str, text: &str| -> Vec<(String, String)> {
        regex::Regex::new(pattern)
            .expect("fixed pattern")
            .captures_iter(text)
            .map(|c| {
                (
                    c[1].to_string(),
                    c.get(2).map_or("", |m| m.as_str()).to_string(),
                )
            })
            .collect()
    };
    let object = |n: &str| {
        let body = s.split_once(&format!("\n{n} 0 obj\n"))?.1;
        body.split_once("endobj").map(|x| x.0)
    };
    // The page tree is nested; its leaves in reading order are the pages.
    let mut todo: Vec<String> = find(r"/Type /Catalog\s*/Pages (\d+) 0 R", &s)
        .into_iter()
        .map(|x| x.0)
        .collect();
    let mut order = vec![];
    while let Some(n) = todo.pop() {
        match object(&n).and_then(|body| body.split_once("/Kids [")) {
            Some((_, kids)) => todo.extend(
                find(r"(\d+) 0 R", kids.split(']').next().unwrap_or(""))
                    .into_iter()
                    .rev()
                    .map(|x| x.0),
            ),
            None => order.push(n),
        }
    }
    let targets = find(r"/Dests (\d+) 0 R", &s);
    let Some(body) = targets.first().and_then(|x| object(&x.0)) else {
        return Default::default();
    };
    find(r"/(\w+) \[(\d+) 0 R", body)
        .into_iter()
        .filter_map(|(name, page)| Some((name, order.iter().position(|n| *n == page)? + 1)))
        .collect()
}
/// Prints a report through an installed Chromium browser, which keeps layout, colours and page footers.
pub fn print(html: &str) -> anyhow::Result<Vec<u8>> {
    let pdf = render(html)?;
    // Chromium has no target-counter(), so the contents get their page numbers from a first print.
    let numbers = pages(&pdf);
    if numbers.is_empty() || !html.contains("<!--S:") {
        return Ok(pdf);
    }
    let mut page = html.to_string();
    for (id, n) in numbers {
        page = page.replace(&format!("<!--S:{id}-->"), &n.to_string());
    }
    render(&page)
}
fn render(html: &str) -> anyhow::Result<Vec<u8>> {
    use std::path::PathBuf;
    #[cfg(target_os = "macos")]
    let paths: Vec<PathBuf> = [
        "Google Chrome.app/Contents/MacOS/Google Chrome",
        "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "Brave Browser.app/Contents/MacOS/Brave Browser",
        "Chromium.app/Contents/MacOS/Chromium",
    ]
    .iter()
    .map(|p| PathBuf::from("/Applications").join(p))
    .collect();
    #[cfg(target_os = "windows")]
    let paths: Vec<PathBuf> = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|d| {
            [
                "Microsoft/Edge/Application/msedge.exe",
                "Google/Chrome/Application/chrome.exe",
            ]
            .map(|p| PathBuf::from(&d).join(p))
        })
        .collect();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let paths = vec![
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/google-chrome"),
    ];
    let browser = paths.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        anyhow::anyhow!("Für das PDF wird Chrome, Edge oder Brave benötigt. Alternativ HTML exportieren und im Browser drucken.")
    })?;
    let dir = tempfile::tempdir()?;
    let (page, out) = (
        dir.path().join("bericht.html"),
        dir.path().join("bericht.pdf"),
    );
    std::fs::write(&page, html)?;
    let child = std::process::Command::new(browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-pdf-header-footer",
        ])
        .arg(format!(
            "--user-data-dir={}",
            dir.path().join("profil").display()
        ))
        .arg(format!("--print-to-pdf={}", out.display()))
        .arg(&page)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    crate::pentest::wait(child, std::time::Duration::from_secs(90))?;
    std::fs::read(out).map_err(|_| anyhow::anyhow!("Der Browser hat kein PDF erzeugt"))
}
