use super::*;
fn setup() -> Connection {
    let c = open(std::path::Path::new(":memory:")).unwrap();
    c.execute("INSERT INTO projects(name) VALUES('Test')", [])
        .unwrap();
    c
}
#[test]
fn catalog_and_repeat_import() {
    let c = setup();
    assert_eq!(CATS.len(), 72);
    assert_eq!(
        CATS.iter()
            .map(|v| v["id"].as_str().unwrap())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        72
    );
    let mut rows = parse(DEMO, "csv", "demo").unwrap();
    upsert(&c, 1, &rows).unwrap();
    rows.reverse();
    upsert(&c, 1, &rows).unwrap();
    let all = issues(&c, 1).unwrap();
    assert_eq!(all.len(), 10);
    assert_eq!(
        all.iter()
            .filter(|v| v["zustand"] == "Behoben laut Quelle")
            .count(),
        2
    );
    assert_eq!(
        all.iter()
            .filter(|v| v["schweregrad"] == "Kritisch")
            .count(),
        2
    );
}
#[test]
fn project_setup_rating_rename_and_delete() {
    let mut c = setup();
    let setup = || Cmd::Setup {
        provider: "Claude Code".into(),
        zone: "Europe/Berlin".into(),
    };
    assert!(execute(&mut c, 1, setup()).is_err(), "needs a folder");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("a.py"), "x = 1\nprint(x)\n").unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [root.to_string_lossy()],
    )
    .unwrap();
    // Twice: the second run adds nothing.
    execute(&mut c, 1, setup()).unwrap();
    execute(&mut c, 1, setup()).unwrap();
    let s = state(&c, 1).unwrap();
    assert_eq!(s["agents"].as_array().unwrap().len(), 5);
    assert_eq!(s["scans"].as_array().unwrap().len(), 2);
    assert_eq!(s["project"]["provider"], "Claude Code");
    // Who carries a pentest out is kept with the check; a code review has no one to choose.
    assert!(s["scans"].as_array().unwrap().iter().all(|x| x["client"]
        == if x["kind"] == "pentest" {
            "Claude Code"
        } else {
            ""
        }));
    let scan = |kind: &str, client: &str| Cmd::SaveScan {
        id: None,
        name: "X".into(),
        agents: vec![s["agents"][0]["id"].as_i64().unwrap()],
        days: String::new(),
        at: "07:00".into(),
        zone: "UTC".into(),
        kind: kind.into(),
        client: client.into(),
        focus: if client == "Eigene" {
            "Nur die API".into()
        } else {
            String::new()
        },
        topic: String::new(),
        deep: client == "Tief",
        team: 0,
        model: String::new(),
    };
    assert!(execute(&mut c, 1, scan("pentest", "GPT")).is_err());
    assert!(execute(&mut c, 1, scan("", "Codex")).is_err());
    // An own brief belongs to a pentest; a code review runs its agents and has none.
    assert!(execute(&mut c, 1, scan("", "Eigene")).is_err());
    // So does a deep scan.
    assert!(execute(&mut c, 1, scan("", "Tief")).is_err());
    let id = execute(&mut c, 1, scan("pentest", "Codex")).unwrap();
    execute(
        &mut c,
        1,
        Cmd::DeleteScan {
            id: id.as_i64().unwrap(),
        },
    )
    .unwrap();
    // Models are kept per program; a name that could pass as an option is refused, a repeat adds nothing.
    let model = |client: &str, name: &str| Cmd::SaveModel {
        client: client.into(),
        name: name.into(),
    };
    assert!(execute(&mut c, 1, model("Codex", "--yolo")).is_err());
    assert!(execute(&mut c, 1, model("GPT", "x")).is_err());
    execute(&mut c, 1, model("Codex", " gpt-x ")).unwrap();
    execute(&mut c, 1, model("Codex", "gpt-x")).unwrap();
    let saved = |c: &Connection| state(c, 1).unwrap()["models"].as_array().unwrap().clone();
    assert!(saved(&c).contains(&json!({"client":"Codex","name":"gpt-6.3-astra"})));
    assert_eq!(saved(&c).len(), 6);
    assert!(saved(&c).contains(&json!({"client":"Codex","name":"gpt-x"})));
    // Only a pentest takes a model, and the run is handed the one of its check.
    let with_model = |kind: &str| {
        let mut cmd = scan(kind, "Codex");
        if let Cmd::SaveScan { model, .. } = &mut cmd {
            *model = "gpt-x".into();
        }
        cmd
    };
    assert!(execute(&mut c, 1, with_model("")).is_err());
    let id = execute(&mut c, 1, with_model("pentest"))
        .unwrap()
        .as_i64()
        .unwrap();
    assert_eq!(pentest::claim(&c, 1, id, true).unwrap().model, "gpt-x");
    // What a failed run left is taken up by a start by hand: not by a scheduled run, another program or a run without a saved thread.
    // Claimed as Codex on purpose: a claim for Claude Code asks the keychain for the token and waits for the user.
    let left = |c: &Connection, client: &str, deep: bool, resume: bool| {
        c.execute(
            "UPDATE scans SET running=NULL,deep=?,progress=? WHERE id=?",
            params![
                deep,
                json!({"client":client,"session":"faden-1"}).to_string(),
                id
            ],
        )
        .unwrap();
        pentest::claim(c, 1, id, resume).unwrap().resume.is_some()
    };
    assert!(left(&c, "Codex", true, true));
    assert!(
        !left(&c, "Codex", true, false)
            && !left(&c, "Claude Code", true, true)
            && !left(&c, "Codex", false, true)
    );
    // A deep scan with finished areas goes on without a thread; a new start drops the areas.
    let parts = |c: &Connection, resume: bool| {
        c.execute(
            "UPDATE scans SET running=NULL,deep=1,parts='[{}]',progress=? WHERE id=?",
            params![json!({"client":"Codex","session":""}).to_string(), id],
        )
        .unwrap();
        let goes_on = pentest::claim(c, 1, id, resume).unwrap().resume.is_some();
        (
            goes_on,
            c.query_row(
                "SELECT parts IS NOT NULL FROM scans WHERE id=?",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .unwrap(),
        )
    };
    assert_eq!(
        (parts(&c, true), parts(&c, false)),
        ((true, true), (false, false))
    );
    // A topic is saved by its key and reaches the run as its brief; an unknown key, a topic beside an own brief or on a code review is refused.
    let themed = |kind: &str, key: &str, brief: &str| {
        let mut cmd = scan(kind, if kind.is_empty() { "" } else { "Codex" });
        if let Cmd::SaveScan {
            id: i,
            topic,
            focus,
            ..
        } = &mut cmd
        {
            (*i, *topic, *focus) = (Some(id), key.into(), brief.into());
        }
        cmd
    };
    assert!(
        execute(&mut c, 1, themed("pentest", "tempo", "")).is_err()
            && execute(&mut c, 1, themed("pentest", "slop", "Nur die API")).is_err()
            && execute(&mut c, 1, themed("", "slop", "")).is_err()
    );
    execute(&mut c, 1, themed("pentest", "slop", "")).unwrap();
    assert!(state(&c, 1).unwrap()["scans"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["topic"] == "slop"));
    c.execute("UPDATE scans SET running=NULL WHERE id=?", [id])
        .unwrap();
    let job = pentest::claim(&c, 1, id, false).unwrap();
    assert!(
        job.topic == "slop"
            && job.focus.contains("sondern: AI-Slop.")
            && job.focus.contains("endpunkte bleibt leer")
    );
    // The audit is a security review: its brief comes without the words that turn a topic away from security.
    execute(&mut c, 1, themed("pentest", "audit", "")).unwrap();
    c.execute("UPDATE scans SET running=NULL WHERE id=?", [id])
        .unwrap();
    let job = pentest::claim(&c, 1, id, false).unwrap();
    assert!(
        job.focus
            .starts_with("Diese Prüfung ist ein Security-Audit")
            && !job.focus.contains("nicht die Sicherheit")
    );
    execute(&mut c, 1, Cmd::DeleteScan { id }).unwrap();
    execute(
        &mut c,
        1,
        Cmd::DeleteModel {
            client: "Codex".into(),
            name: "gpt-x".into(),
        },
    )
    .unwrap();
    assert_eq!(saved(&c).len(), 5);
    let mut add = |source: &str| {
        execute(
            &mut c,
            1,
            Cmd::AddIssue {
                title: "Gleiche Regel".into(),
                severity: "Mittel".into(),
                source: source.into(),
                evidence: "Regel · Zeile 2".into(),
                remedy: String::new(),
                retest: String::new(),
            },
        )
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
    };
    let outside = tempfile::NamedTempFile::new().unwrap();
    let (inside, other) = (add("a.py"), add(&outside.path().to_string_lossy()));
    let code = execute(
        &mut c,
        1,
        Cmd::Finding {
            key: inside.clone(),
        },
    )
    .unwrap();
    assert_eq!(code["zeilen"], json!([[1, "x = 1"], [2, "print(x)"]]));
    assert_eq!(
        execute(&mut c, 1, Cmd::Finding { key: other }).unwrap(),
        Value::Null,
        "a file outside the project folder is not read"
    );
    execute(
        &mut c,
        1,
        Cmd::Stage {
            key: inside,
            stage: "Fehlalarm".into(),
            note: "Testdaten".into(),
            all: true,
        },
    )
    .unwrap();
    assert!(state(&c, 1).unwrap()["issues"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["stage"] == "Fehlalarm"));
    c.execute("INSERT INTO projects(name) VALUES('Zwei')", [])
        .unwrap();
    execute(
        &mut c,
        1,
        Cmd::Rename {
            name: " Hub ".into(),
        },
    )
    .unwrap();
    assert!(execute(&mut c, 2, Cmd::Rename { name: "Hub".into() }).is_err());
    assert_eq!(state(&c, 1).unwrap()["project"]["name"], "Hub");
    execute(&mut c, 1, Cmd::Delete).unwrap();
    assert_eq!(
        state(&c, 1).unwrap()["projects"],
        json!([{"id":2,"name":"Zwei"}])
    );
    for t in ["issues", "agents", "scans", "skills", "events"] {
        let n: i64 = c
            .query_row(&format!("SELECT count(*) FROM {t} WHERE p=1"), [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 0, "{t}");
    }
}
#[test]
fn project_views_do_not_share_findings_or_reports() {
    let mut c = setup();
    c.execute("INSERT INTO projects(name) VALUES('Mobile')", [])
        .unwrap();
    execute(&mut c, 1, Cmd::Demo).unwrap();
    execute(&mut c, 1, Cmd::Freeze).unwrap();
    let first = state(&c, 1).unwrap();
    let second = state(&c, 2).unwrap();
    assert_eq!(second["project"]["name"], "Mobile");
    assert_eq!(second["projects"][0], json!({"id":1,"name":"Test"}));
    for key in ["issues", "events", "reports"] {
        assert!(!first[key].as_array().unwrap().is_empty());
        assert_eq!(second[key], json!([]));
    }
    let export = Cmd::Export {
        id: first["reports"][0]["id"].as_i64().unwrap(),
        format: "pdf".into(),
    };
    assert!(execute(&mut c, 2, export).is_err());
}
#[test]
fn reject_malformed_import() {
    assert!(parse(b"[]", "json", "empty").is_err());
    assert!(parse(b"oops", "csv", "bad").is_err());
    let mut row = parse(DEMO, "csv", "ok").unwrap().remove(0);
    row.evidenz.clear();
    assert!(row.validate().is_err());
}
#[test]
fn sarif_and_clean() {
    let d = json!({"version":"2.1.0","runs":[{"results":[{"ruleId":"ABC","message":{"text":"sk-testmarker111222333444"},"level":"warning","locations":[{"physicalLocation":{"artifactLocation":{"uri":"app.rs"},"region":{"startLine":9}}}]}]}]});
    let rows = parse(d.to_string().as_bytes(), "sarif", "example.sarif").unwrap();
    assert_eq!(rows[0].titel, "[redigiert]");
    assert_eq!(rows[0].schweregrad, "Mittel");
}
#[test]
fn evidence_snapshot_is_immutable() {
    let mut c = setup();
    execute(&mut c, 1, Cmd::Demo).unwrap();
    let id = snapshot(&c, 1).unwrap();
    let fetch = |c: &Connection| -> String {
        c.query_row("SELECT data FROM reports WHERE id=?", [id], |r| r.get(0))
            .unwrap()
    };
    let before = fetch(&c);
    let key = issues(&c, 1).unwrap()[0]["key"]
        .as_str()
        .unwrap()
        .to_string();
    execute(
        &mut c,
        1,
        Cmd::Stage {
            key,
            stage: "In Prüfung".into(),
            note: "Review".into(),
            all: false,
        },
    )
    .unwrap();
    assert_eq!(before, fetch(&c));
    let v = serde_json::from_str(&before).unwrap();
    // A snapshot without a pentest run prints in the same design, without the pentest chapters.
    let page = reports::html(&v);
    assert!(
        page.contains("T-1")
            && page.contains("<h1>Prüfbericht</h1>")
            && page.contains("B. Glossar")
    );
    assert!(!page.contains("White-Box") && !page.contains("CVSS"));
}
#[test]
fn local_checks_and_retest() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let f = root.join("app.js");
    std::fs::write(&f, "eval(value);  \nconst t='sk-syntheticmarker123456789';").unwrap();
    let list = checks::scan(root).unwrap().0;
    assert_eq!(list.len(), 3);
    assert!(!serde_json::to_string(&list)
        .unwrap()
        .contains("syntheticmarker"));
    std::fs::write(&f, "\nlet value=2;  \n").unwrap();
    let second = checks::scan(root).unwrap().0;
    assert_eq!(second.len(), 1);
    assert!(list.iter().any(|r| r.key() == second[0].key()));
}
#[test]
fn vue_components_and_git_ignore_rules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let vue = "<template>\n<p v-html=\"x\" />\n</template>\n<script setup>\neval(x)\n</script>";
    assert_eq!(checks::vue_script(vue), "\n\n\n\neval(x)\n");
    fs::create_dir(root.join("tmp")).unwrap();
    for file in ["Panel.vue", "tmp/Panel.vue"] {
        fs::write(root.join(file), vue).unwrap();
    }
    let ids = |root| {
        let list = checks::scan(root).unwrap().0;
        list.into_iter().map(|i| i.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(root), ["js.eval", "js.eval", "vue.html", "vue.html"]);
    fs::write(root.join(".gitignore"), "tmp/\n").unwrap();
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(root)
        .status();
    if git.is_ok_and(|s| s.success()) {
        assert_eq!(ids(root), ["js.eval", "vue.html"]);
    }
}
#[test]
fn mobile_network_and_ai_inputs() {
    let dir = tempfile::tempdir().unwrap();
    for (file, s) in [
        (
            "AndroidManifest.xml",
            "<application android:usesCleartextTraffic=\"true\" />",
        ),
        ("inventory.json", r#"{"services":[{"protocol":"telnet"}]}"#),
        ("tool-manifest.json", r#"{"allowed_tools":["*"]}"#),
    ] {
        fs::write(dir.path().join(file), s).unwrap()
    }
    assert_eq!(checks::scan(dir.path()).unwrap().0.len(), 3);
}
#[test]
fn dst_once_and_gap() {
    use chrono::{NaiveDate, NaiveTime};
    let tz = chrono_tz::Europe::Berlin;
    let t = NaiveTime::from_hms_opt(2, 30, 0).unwrap();
    for (d, expect) in [
        ((2026, 3, 29), "2026-03-29T01:00:00+00:00"),
        ((2026, 10, 25), "2026-10-25T00:30:00+00:00"),
    ] {
        assert_eq!(
            checks::instant(NaiveDate::from_ymd_opt(d.0, d.1, d.2).unwrap(), t, tz)
                .unwrap()
                .to_rfc3339(),
            expect
        )
    }
}
#[test]
fn once_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.sqlite");
    {
        let mut c = open(&db).unwrap();
        c.execute(
            "INSERT INTO projects(name,root) VALUES('local',?)",
            [dir.path().to_str()],
        )
        .unwrap();
        checks::run(&mut c, 1, Some("2026-11-24".into())).unwrap();
    }
    let mut c = open(&db).unwrap();
    checks::run(&mut c, 1, Some("2026-11-24".into())).unwrap();
    assert_eq!(
        state(&c, 1).unwrap()["reports"].as_array().unwrap().len(),
        1
    );
}
#[test]
fn crash_before_commit_and_retry() {
    let mut c = setup();
    {
        let tx = c.transaction().unwrap();
        tx.execute("INSERT INTO occurrences VALUES(1,'t')", [])
            .unwrap();
        snapshot(&tx, 1).unwrap();
    }
    assert_eq!(state(&c, 1).unwrap()["reports"], json!([]));
    assert_eq!(
        c.query_row("SELECT count(*) FROM occurrences", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
}
#[test]
fn model_handoff_scope() {
    let mut c = setup();
    execute(&mut c, 1, Cmd::Demo).unwrap();
    let p = models::handoff(&c, 1).unwrap();
    let mut v = p["rueckgabe"].clone();
    v["entwurf"] = json!("Sichtung empfohlen");
    v["beleg_ids"] = json!(["invalid"]);
    assert!(models::accept(&c, 1, &v).is_err());
    v["beleg_ids"] = json!([p["daten"]["belege"][0]["ref"]]);
    assert!(models::accept(&c, 1, &v).is_ok());
    assert!(models::accept(&c, 2, &v).is_err());
    assert!(models::review(&mut c, 1, false)
        .unwrap()
        .contains("Lokale Auswertung"));
}

#[test]
fn har_evidence_is_project_scoped() {
    let mut c = setup();
    let raw=br#"{"log":{"entries":[{"startedDateTime":"2026-01-01T00:00:00Z","time":8.6,"request":{"method":"GET","url":"https://user:password@portal.invalid/a?q=excluded","headers":[{"name":"Cookie","value":"excluded"}]},"response":{"status":200,"content":{"text":"excluded"}}}]}}"#;
    assert_eq!(traffic::ingest(&mut c, 1, raw).unwrap(), 1);
    assert_eq!(traffic::ingest(&mut c, 1, raw).unwrap(), 0);
    let page = traffic::page(&c, 1, "portal", 0).unwrap();
    assert_eq!(page["rows"][0]["ms"], 9);
    assert!(!page.to_string().contains("excluded") && !page.to_string().contains("password"));
    assert_eq!(traffic::page(&c, 2, "", 0).unwrap()["total"], 0);
    // The load per endpoint: record numbers fold into one path, a steady interval is told apart from single calls.
    let entry = |s: u32, url: &str, ms: u32, status: u32| json!({"startedDateTime":format!("2026-01-01T00:01:{s:02}Z"),"time":ms,"request":{"method":"GET","url":url},"response":{"status":status}});
    let mut entries: Vec<Value> = (0..6)
        .map(|i| entry(i * 3, "https://portal.invalid/api/status/", 40, 200))
        .collect();
    entries.push(entry(1, "https://portal.invalid/api/items/12/", 900, 200));
    entries.push(entry(20, "https://portal.invalid/api/items/97/", 300, 500));
    traffic::ingest(
        &mut c,
        1,
        json!({"log":{"entries":entries}}).to_string().as_bytes(),
    )
    .unwrap();
    let load = traffic::load(&c, 1).unwrap();
    assert_eq!(
        load[0],
        json!({"method":"GET","origin":"https://portal.invalid","path":"/api/items/:id/","n":2,"ms":900,"p95":900,"errors":1,"sum":1200,"share":82,"every":null})
    );
    assert_eq!(
        (&load[1]["path"], &load[1]["n"], &load[1]["every"]),
        (&json!("/api/status/"), &json!(6), &json!(3000))
    );
    assert!(traffic::load(&c, 2).unwrap().is_empty());
}
#[test]
fn project_agent_runs_only_its_selected_skill() {
    let mut c = setup();
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("app.js"), "eval(value);  ").unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [temp.path().to_str().unwrap()],
    )
    .unwrap();
    let skills = vec!["quality.trailing".to_string()];
    execute(
        &mut c,
        1,
        Cmd::AddSkill {
            key: skills[0].clone(),
        },
    )
    .unwrap();
    let id = execute(
        &mut c,
        1,
        Cmd::SaveAgent {
            id: None,
            name: "Review".into(),
            skills,
        },
    )
    .unwrap()
    .as_i64()
    .unwrap();
    execute(&mut c, 1, Cmd::RunAgent { id }).unwrap();
    let v = state(&c, 1).unwrap();
    assert_eq!(v["issues"].as_array().unwrap().len(), 1);
    assert_eq!(v["issues"][0]["id"], "quality.trailing");
    assert_eq!(v["agents"][0]["hits"], 1);
}

#[test]
#[ignore = "runs real Semgrep, Ruff and Gitleaks on temporary source files"]
fn local_scanner_profiles_end_to_end() {
    let mut c = setup();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("review.py"),
        "import pickle\npickle.loads(data)\n",
    )
    .unwrap();
    fs::write(
        root.join("review.js"),
        "function render(node) { node.innerHTML = location.hash; }\nconst opts = { rejectUnauthorized: false };\nres.cookie(key, value, {httpOnly: false});\n",
    )
    .unwrap();
    fs::write(
        root.join("clean.js"),
        "function render(node) { node.innerHTML = DOMPurify.sanitize(location.hash); }",
    )
    .unwrap();
    for (name,body) in [
        ("Dockerfile","FROM alpine:latest\nUSER root\n"),
        ("Panel.vue","<template>\n  <p>{{ text }}</p>\n</template>\n<script setup lang=\"ts\">\nfunction render(node: HTMLElement) { node.innerHTML = location.hash }\n</script>\n"),
        ("views.py","from django.views.decorators.csrf import csrf_exempt\n@csrf_exempt\ndef hook(request):\n    return None\n"),
        ("test_review.py","import pickle\npickle.loads(data)\n"),
    ] {fs::write(root.join(name),body).unwrap();}
    let workflow = root.join(".github/workflows");
    fs::create_dir_all(&workflow).unwrap();
    fs::write(workflow.join("review.yml"),"name: review\non: push\npermissions: write-all\njobs:\n  test:\n    runs-on: test-unknown-runner\n    steps:\n      - uses: actions/checkout@v4\n").unwrap();
    let marker = format!("ghp_{}", "123456789aBcDefGhI".repeat(2));
    fs::write(
        root.join("credentials.txt"),
        format!("github_token = \"{marker}\"\n"),
    )
    .unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [root.to_str().unwrap()],
    )
    .unwrap();
    let skills = scanners::SKILLS
        .iter()
        .map(|s| s.0.to_string())
        .collect::<Vec<_>>();
    let id = execute(
        &mut c,
        1,
        Cmd::SaveAgent {
            id: None,
            name: "Statisches Review".into(),
            skills,
        },
    )
    .unwrap()
    .as_i64()
    .unwrap();
    for _ in 0..2 {
        execute(&mut c, 1, Cmd::RunAgent { id }).unwrap();
    }
    let v = state(&c, 1).unwrap();
    let rows = v["issues"].as_array().unwrap();
    for (engine, path) in [
        ("Ruff", "review.py"),
        ("Hadolint", "Dockerfile"),
        ("actionlint", ".github/workflows/review.yml"),
        ("Semgrep", "Panel.vue"),
        ("Semgrep", "views.py"),
        ("Semgrep", "review.js"),
        ("Semgrep", ".github/workflows/review.yml"),
        ("zizmor", ".github/workflows/review.yml"),
        ("Gitleaks", "credentials.txt"),
    ] {
        assert!(
            rows.iter()
                .any(|r| r["bericht"].as_str().unwrap().starts_with(engine)
                    && r["quelle"] == path
                    && r["evidenz"]
                        .as_str()
                        .unwrap()
                        .contains(if path == "Panel.vue" {
                            "Zeile 5"
                        } else {
                            "Zeile"
                        })),
            "expected {engine} in {path}: {:?}",
            rows.iter()
                .map(|r| (&r["bericht"], &r["quelle"]))
                .collect::<Vec<_>>()
        );
    }
    for rule in [
        "untrusted-html",
        "tls-validation",
        "cookie-flags",
        "csrf-exempt",
        "mutable-action-ref",
        "token-permissions",
    ] {
        assert!(
            rows.iter()
                .any(|r| r["bericht"].as_str().unwrap().ends_with(rule)),
            "missing {rule}"
        );
    }
    assert!(!rows
        .iter()
        .any(|r| r["quelle"] == "clean.js" || r["quelle"] == "test_review.py"));
    assert!(!v.to_string().contains(".script.ts"));
    assert_eq!(
        v["agents"][0]["hits"].as_u64().unwrap() as usize,
        rows.len()
    );
    assert!(!v.to_string().contains(&marker));
    for key in ["skill:ruff.deserialize", "profile:Container-Review"] {
        execute(&mut c, 1, Cmd::RunTool { name: key.into() }).unwrap();
    }
    let done = state(&c, 1).unwrap();
    for key in ["skill:ruff.deserialize", "profile:Container-Review"] {
        assert!(done["toolRuns"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == key && r["hits"].as_u64().unwrap_or_default() > 0));
    }
    assert_eq!(
        v["issues"].as_array().unwrap().len(),
        done["issues"].as_array().unwrap().len()
    );
    let recommended = checks::recommendations(root.to_str().unwrap());
    assert!(scanners::tools()
        .iter()
        .all(|t| recommended.iter().any(|name| t["name"] == *name)));
    assert!(recommended.iter().any(|name| name == "Bandit"));
    assert_eq!(
        v["skills"].as_array().unwrap().len(),
        scanners::SKILLS.len()
    );
}

#[test]
fn tool_runs_are_scoped_even_without_agent() {
    let mut c = setup();
    c.execute("INSERT INTO projects(name) VALUES('Zweites Projekt')", [])
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [dir.path().to_str()],
    )
    .unwrap();
    assert!(execute(
        &mut c,
        1,
        Cmd::RunTool {
            name: "unknown".into()
        }
    )
    .is_err());
    execute(
        &mut c,
        1,
        Cmd::RunTool {
            name: "Ruff".into(),
        },
    )
    .unwrap();
    let v = state(&c, 1).unwrap();
    assert_eq!(v["toolRuns"][0]["name"], "Ruff");
    assert_eq!(v["toolRuns"][0]["hits"], 0);
    assert_eq!(v["agents"], json!([]));
    assert_eq!(state(&c, 2).unwrap()["toolRuns"], json!([]));
    assert!(execute(
        &mut c,
        2,
        Cmd::RunTool {
            name: "Ruff".into()
        }
    )
    .is_err());
    assert!(state(&c, 2).unwrap()["toolRuns"][0]["hits"].is_null());
}

#[test]
fn osv_gate_reports_import_into_issues() {
    let mut c = setup();
    let pkg = json!({"package":{"name":"example","version":"1","ecosystem":"npm"},
        "vulnerabilities":[{"id":"TEST-1","summary":"Fixture"}],"groups":[{"ids":["TEST-1"],"max_severity":"8.1"}]});
    let report =
        json!({"results":[{"source":{"path":"package-lock.json"},"packages":[pkg.clone(),pkg]}]});
    let rows = parse(report.to_string().as_bytes(), "json", "osv.json").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].schweregrad, "Hoch");
    upsert(&c, 1, &rows).unwrap();
    assert_eq!(
        state(&c, 1).unwrap()["issues"][0]["quelle"],
        "package-lock.json"
    );
    let empty = execute(&mut c, 1, Cmd::State).unwrap();
    assert_eq!(empty["agents"], json!([]));
}

#[test]
fn every_bundled_profile_resolves_to_real_skills() {
    let skills = checks::skills();
    let c = &*checks::CATALOG;
    assert_eq!(skills.len(), c["inputs"].as_object().unwrap().len());
    for s in &skills {
        let key = s["id"].as_str().unwrap();
        assert!(c["inputs"][key].is_string());
        assert_eq!(
            checks::selection(&format!("skill:{key}"), &[]).unwrap(),
            [key]
        );
    }
    for name in c["profiles"].as_object().unwrap().keys() {
        let keys = checks::selection(&format!("profile:{name}"), &[]).unwrap();
        assert!(!keys.is_empty());
        assert!(keys
            .iter()
            .all(|key| skills.iter().any(|s| s["id"] == *key)));
    }
    assert!(checks::selection("skill:missing", &[]).is_err());
    assert!(checks::selection("profile:missing", &[]).is_err());
}

#[test]
fn structural_rules_are_local_editable_project_skills() {
    let mut c = setup();
    c.execute("INSERT INTO projects(name) VALUES('Anderes Projekt')", [])
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    c.execute("UPDATE projects SET root=?", [root.to_str()])
        .unwrap();
    fs::write(
        root.join("example.js"),
        "// console.log(0)\nconsole.log(42);\nwindow.postMessage(x, \"*\");\nwindow.postMessage(y, '*');\nwindow.postMessage(z, \"https://example.invalid\");",
    )
    .unwrap();
    fs::write(root.join("example.py"), "print(42)\ntempfile.mktemp()\n").unwrap();
    let rule = |id, lang: &str, pat: &str| Cmd::SaveRule {
        id,
        name: "Ausgaben prüfen".into(),
        language: lang.into(),
        pattern: pat.into(),
    };
    assert!(execute(&mut c, 1, rule(None, "JavaScript", "x(); y()")).is_err());
    let key = execute(&mut c, 1, rule(None, "JavaScript", "console.log($X)"))
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let id = state(&c, 1).unwrap()["library"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == key)
        .unwrap()["ruleId"]
        .as_i64();
    let run = || Cmd::RunTool {
        name: format!("skill:{key}"),
    };
    execute(&mut c, 1, run()).unwrap();
    let issues = store::issues(&c, 1).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["quelle"], "example.js");
    assert_eq!(issues[0]["schweregrad"], "Hinweis");
    assert!(issues[0]["evidenz"].as_str().unwrap().contains("Zeile 2"));
    assert!(!state(&c, 2).unwrap()["library"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"] == key));
    assert!(execute(&mut c, 2, run()).is_err());
    assert!(execute(&mut c, 2, rule(id, "Python", "print($X)")).is_err());
    let agent = || Cmd::SaveAgent {
        id: None,
        name: "Projektprüfung".into(),
        skills: vec![key.clone()],
    };
    assert!(execute(&mut c, 2, agent()).is_err());
    let aid = execute(&mut c, 1, agent()).unwrap().as_i64().unwrap();
    execute(&mut c, 1, Cmd::RunAgent { id: aid }).unwrap();
    assert_eq!(store::issues(&c, 1).unwrap().len(), 1);
    assert_eq!(
        execute(&mut c, 1, rule(id, "Python", "print($X)")).unwrap(),
        key
    );
    execute(
        &mut c,
        1,
        Cmd::RunTool {
            name: "ast-grep".into(),
        },
    )
    .unwrap();
    let issues = store::issues(&c, 1).unwrap();
    assert_eq!(issues.len(), 5);
    assert!(issues
        .iter()
        .any(|i| i["quelle"] == "example.py" && i["titel"] == "Ausgaben prüfen"));
}

#[test]
fn oss_catalog_installation_controls_project_agents() {
    let mut c = setup();
    let catalog = addons::packages();
    assert_eq!(catalog.len(), 8);
    let recipes: Value = serde_json::from_str(include_str!("../addons/packages.json")).unwrap();
    for t in catalog {
        assert_eq!(recipes[t["id"].as_str().unwrap()]["version"], t["version"]);
        assert_eq!(
            checks::selection(t["name"].as_str().unwrap(), &[]).unwrap(),
            [addons::key(t)]
        );
    }
    assert!(execute(
        &mut c,
        1,
        Cmd::InstallTool {
            id: "../elsewhere".into()
        }
    )
    .is_err());
    let dir = tempfile::tempdir().unwrap();
    c.execute("UPDATE projects SET root=?", [dir.path().to_str()])
        .unwrap();
    assert!(execute(
        &mut c,
        1,
        Cmd::RunTool {
            name: "Bandit".into()
        }
    )
    .unwrap_err()
    .to_string()
    .contains("installieren"));
    c.execute(
        "INSERT INTO projects(name,root) VALUES('Anderes Projekt',?)",
        [dir.path().to_str()],
    )
    .unwrap();
    assert!(execute(
        &mut c,
        1,
        Cmd::SaveAgent {
            id: None,
            name: "Fehlt".into(),
            skills: vec!["oss.bandit".into()]
        }
    )
    .is_err());
    if std::env::var_os("PHAREN_TEST_OSS_PACKAGES").is_none() {
        return;
    }
    let list = std::env::var("PHAREN_TEST_OSS_PACKAGES").unwrap();
    for k in list.split(',') {
        execute(&mut c, 1, Cmd::InstallTool { id: k.into() }).unwrap();
        let s = state(&c, 2).unwrap();
        assert!(s["installed"].as_array().unwrap().contains(&json!(k)));
    }
    fs::write(dir.path().join("example.py"), "assert 42 != 0\n").unwrap();
    fs::write(dir.path().join("example.sh"), "#!/bin/sh\necho $1\n").unwrap();
    fs::write(dir.path().join("package-lock.json"),r#"{"name":"sample","version":"1.0.0","lockfileVersion":3,"packages":{"node_modules/sample-lib":{"name":"sample-lib","version":"1.0.0"}}}"#).unwrap();
    let skills = list.split(',').map(|k| format!("oss.{k}")).collect();
    let agent = execute(
        &mut c,
        1,
        Cmd::SaveAgent {
            id: None,
            name: "Projektprüfung".into(),
            skills,
        },
    )
    .unwrap()
    .as_i64()
    .unwrap();
    execute(&mut c, 1, Cmd::RunAgent { id: agent }).unwrap();
    let s = state(&c, 1).unwrap();
    for (k, name, file) in [
        ("bandit", "Bandit", "example.py"),
        ("shellcheck", "ShellCheck", "example.sh"),
    ] {
        if list.split(',').any(|v| v == k) {
            assert!(s["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["quelle"] == file && i["bericht"].as_str().unwrap().starts_with(name)));
        }
    }
    if list.split(',').any(|k| k == "syft") {
        assert_eq!(s["hasSbom"], true);
    }
    assert_eq!(state(&c, 2).unwrap()["issues"], json!([]));
    assert_eq!(state(&c, 2).unwrap()["hasSbom"], false);
}
#[test]
fn weekly_scan_runs_once_and_catches_up() {
    use chrono::TimeZone;
    let at = |d, h| Utc.with_ymd_and_hms(2026, 11, d, h, 0, 0).unwrap();
    // 2026-11-23 is a Monday. 07:00 in Berlin is 06:00 UTC.
    let plan = |when| checks::occurrence(when, "07:00", "Europe/Berlin", "1", 168).unwrap();
    assert_eq!(
        plan(at(23, 5)),
        (
            Some("2026-11-16".into()),
            "2026-11-23T06:00:00+00:00".into()
        )
    );
    assert_eq!(
        plan(at(23, 7)),
        (
            Some("2026-11-23".into()),
            "2026-11-30T06:00:00+00:00".into()
        )
    );
    assert_eq!(plan(at(26, 12)).0, Some("2026-11-23".into()));
    assert_eq!(
        checks::calendar(at(26, 12), "07:00", "Europe/Berlin")
            .unwrap()
            .0,
        Some("2026-11-26".into())
    );

    let mut c = setup();
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("app.js"), "eval(value);  ").unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [temp.path().to_str().unwrap()],
    )
    .unwrap();
    let agent = |c: &mut Connection, name: &str, skill: &str| {
        execute(
            c,
            1,
            Cmd::SaveAgent {
                id: None,
                name: name.into(),
                skills: vec![skill.into()],
            },
        )
        .unwrap()
        .as_i64()
        .unwrap()
    };
    let agents = vec![
        agent(&mut c, "Stil", "quality.trailing"),
        agent(&mut c, "Code", "js.eval"),
    ];
    let save = |c: &mut Connection, id, agents: Vec<i64>| {
        execute(
            c,
            1,
            Cmd::SaveScan {
                id,
                name: "Woche".into(),
                agents,
                days: "1234567".into(),
                at: "00:00".into(),
                zone: "UTC".into(),
                kind: String::new(),
                client: String::new(),
                focus: String::new(),
                topic: String::new(),
                deep: false,
                team: 0,
                model: String::new(),
            },
        )
    };
    assert!(save(&mut c, None, vec![99]).is_err());
    let id = save(&mut c, None, agents.clone())
        .unwrap()
        .as_i64()
        .unwrap();
    checks::tick(&mut c).unwrap();
    assert_eq!(state(&c, 1).unwrap()["scans"][0]["last_run"], Value::Null);
    // A missed start is caught up exactly once, with the skills of both agents in one report.
    c.execute("UPDATE scans SET done='2000-01-01'", []).unwrap();
    checks::tick(&mut c).unwrap();
    checks::tick(&mut c).unwrap();
    let v = state(&c, 1).unwrap();
    assert_eq!(v["scans"][0]["hits"], 2);
    assert_eq!(v["reports"].as_array().unwrap().len(), 1);
    assert!(v["events"][0]["label"]
        .as_str()
        .unwrap()
        .starts_with("Woche · 1 Dateien"));
    assert!(v["scans"][0]["next"].as_str().unwrap() > v["scans"][0]["last_run"].as_str().unwrap());
    execute(&mut c, 1, Cmd::RunScan { id, fresh: false }).unwrap();
    execute(&mut c, 1, Cmd::DeleteScan { id }).unwrap();
    assert_eq!(state(&c, 1).unwrap()["scans"], json!([]));
}

#[cfg(unix)]
#[test]
fn pentest_keeps_numbers_closes_retested_findings_and_renders_the_report() {
    use std::os::unix::fs::PermissionsExt;
    let mut c = setup();
    let dir = tempfile::tempdir().unwrap();
    // Stands in for Claude Code: prints the prepared answer, whatever it is asked.
    // It counts its calls and keeps what each one got: arguments, standard input and the brief a goal names.
    let exe = dir.path().join("claude");
    // Like the real one it names its model, then writes its plan and a step, then the answer.
    let events = [
        json!({"type":"system","subtype":"init","model":"claude-test-1","session_id":"sitzung-1"}),
        json!({"type":"assistant","message":{"id":"m1","usage":{"input_tokens":5,"output_tokens":7},"content":[
            {"type":"text","text":"PLAN: Zugriff | Objektberechtigungen\nSCHRITT: Zugriff\nBEFUND: Hoch | Fremde Bestellungen lesbar | app/views.py:12"},
            {"type":"tool_use","name":"Read","input":{"file_path":"app/views.py"}}]}}),
    ];
    let script = r#"#!/bin/sh
d="$(dirname "$0")"
n=$(($(cat "$d/n.txt" 2>/dev/null || echo 0) + 1))
echo $n > "$d/n.txt"
printf '%s\n' "$@" | tee "$d/args-$n.txt" > "$d/args.txt"
for a in "$@"; do if [ -d "$a/methode" ]; then ls "$a/methode" > "$d/methode.txt"; fi; done
for a in "$@"; do case "$a" in "/goal "*) f="${a#*in der Datei }"; cp "${f%% ist vollständig*}" "$d/brief-$n.txt";; esac; done
# With the file zugleich an area's pass waits until a second one runs, and says so when none comes.
if [ -f "$d/zugleich" ]; then case "$*" in *"/goal "*) touch "$d/da-$$"; i=0; while [ "$(ls "$d"/da-* | wc -l)" -lt 2 ] && [ $i -lt 100 ]; do sleep 0.05; i=$((i+1)); done; [ $i -lt 100 ] || touch "$d/allein";; esac; fi
cat | tee "$d/auftrag-$n.txt" > "$d/auftrag.txt"
printf '%s\n' 'EV0' 'EV1'
cat "$d/antwort-$n.json" 2>/dev/null || cat "$d/antwort.json"
"#
    .replace("EV0", &events[0].to_string())
    .replace("EV1", &events[1].to_string());
    fs::write(&exe, &script).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    c.execute(
        "UPDATE projects SET root=? WHERE id=1",
        [dir.path().to_str().unwrap()],
    )
    .unwrap();
    c.execute(
        "INSERT INTO scans(p,name,agents,kind) VALUES(1,'Pentest','[]','pentest')",
        [],
    )
    .unwrap();
    // Without Claude Code or Codex as provider there is nothing to run the review.
    assert!(pentest::claim(&c, 1, 1, true).is_err());
    let finding = |id: &str, title: &str, level: &str, state: &str| {
        json!({"id":id,"titel":title,"schweregrad":level,"zustand":state,"ort":"app/views.py:12",
            "beschreibung":"Die Prüfung in `get_object` fehlt.","auswirkung":"Fremde Daten lesbar.",
            "nachweis":["Aufruf von `detail` ansehen","Fehlende Prüfung bestätigen"],
            "ausschnitt":"def detail(request, pk):\n\treturn Order.objects.get(pk=pk)",
            "behebung":["Nach Besitzer filtern"],"cvss":8.7,"vektor":"CVSS:4.0/AV:N/AC:L"})
    };
    let deep = std::cell::Cell::new(false);
    let team = std::cell::Cell::new(3);
    let own = std::cell::Cell::new(true);
    let topic = std::cell::Cell::new("");
    let model = std::cell::Cell::new("");
    let resume = std::cell::RefCell::new(None);
    // The scan is held under 'lauf'; a job with another stamp has been stopped.
    let run_as = |c: &mut Connection, reply: Value, stamp: &str| {
        fs::write(dir.path().join("antwort.json"), reply.to_string()).unwrap();
        pentest::execute(
            c,
            pentest::Job {
                p: 1,
                id: 1,
                name: "Pentest".into(),
                root: dir.path().to_str().unwrap().into(),
                client: "Claude Code".into(),
                model: model.get().into(),
                // A topic's brief reaches the run as the claim hands it over.
                focus: if own.get() {
                    "Nur die Bestellungen prüfen"
                } else {
                    pentest::topic(topic.get()).map_or("", |t| t.1)
                }
                .into(),
                topic: topic.get().into(),
                deep: deep.get(),
                team: team.get(),
                exe: exe.clone(),
                token: None,
                limit: std::time::Duration::from_secs(20),
                stamp: stamp.into(),
                resume: resume.borrow().clone(),
            },
        )
    };
    let run = |c: &mut Connection, reply: Value| {
        c.execute("UPDATE scans SET running='lauf'", []).unwrap();
        run_as(c, reply, "lauf")
    };
    let answer = |findings: Value| {
        json!({"is_error":false,"structured_output":{"zusammenfassung":"Gesamtbild.","verbesserungen":["Eins","Zwei","Drei"],
            "fazit":"Fazit.","umfang":["app"],"endpunkte":[{"methode":"GET","pfad":"/api/orders/","ort":"app/views.py:12","zugang":"Angemeldet","sicherheit":"Befund","skalierung":"Mittel","hinweis":"Keine Seitenbegrenzung."}],
            "abdeckung":[{"gruppe":"Zugriffskontrolle","klassen":["IDOR"]}],"befunde":findings}})
    };
    let state = |c: &Connection, id: &str| -> String {
        issues(c, 1)
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .map(|r| r["zustand"].as_str().unwrap().to_string())
            .unwrap_or_default()
    };
    let hits = |c: &Connection| -> Option<i64> {
        c.query_row(
            "SELECT hits FROM scans WHERE id=1 AND running IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };

    run(
        &mut c,
        answer(json!([
            finding("", "Fremde Bestellungen <script>lesbar", "Hoch", "Behoben"),
            finding("PT-9", "Debug aktiv", "Niedrig", "Offen")
        ])),
    )
    .unwrap();
    // New findings are numbered here; a made-up number or an early "Behoben" does not count.
    assert_eq!(state(&c, "PT-1"), "Offen laut Quelle");
    assert_eq!(state(&c, "PT-2"), "Offen laut Quelle");
    assert_eq!(hits(&c), Some(2));
    // The own brief reaches the model; a finding keeps the time it was first found.
    assert!(fs::read_to_string(dir.path().join("auftrag.txt"))
        .unwrap()
        .contains("\nNur die Bestellungen prüfen\n"));
    assert!(issues(&c, 1).unwrap()[0]["gefunden"]
        .as_str()
        .unwrap()
        .starts_with("20"));
    c.execute("UPDATE issues SET found='2000-01-01T00:00:00Z'", [])
        .unwrap();

    run(
        &mut c,
        answer(json!([
            finding(
                "PT-1",
                "Fremde Bestellungen <script>lesbar",
                "Hoch",
                "Behoben"
            ),
            finding("", "Schwacher Zufall", "Mittel", "Offen")
        ])),
    )
    .unwrap();
    assert_eq!(state(&c, "PT-1"), "Behoben laut Quelle");
    assert_eq!(state(&c, "PT-2"), "Offen laut Quelle");
    assert_eq!(state(&c, "PT-3"), "Offen laut Quelle");
    let rows = issues(&c, 1).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows.iter()
            .filter(|r| r["gefunden"] == "2000-01-01T00:00:00Z")
            .count(),
        2
    );
    assert_eq!(hits(&c), Some(2));

    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let report: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(report["pentest"]["befunde"][1]["id"], "PT-3");
    // The run records the model that answered, its tokens and the plan with findings per topic.
    assert_eq!(report["pentest"]["modell"], "claude-test-1");
    assert_eq!(report["pentest"]["lauf"]["tokens"], 12);
    assert_eq!(
        report["pentest"]["lauf"]["plan"],
        json!([{"t":"Zugriff","d":"Objektberechtigungen","s":"läuft","n":1}])
    );
    // An own brief has no fixed list. The full pentest gets every point: what the model reported, the rest as not checked.
    assert_eq!(report["pentest"]["owasp"], json!([]));
    let list = pentest::checklist(
        &json!([{"kennung":"API1:2023","status":"Befund","hinweis":"Siehe PT-1."},{"kennung":"Erfunden","status":"Geprüft","hinweis":""}]),
    );
    assert_eq!(list.as_array().unwrap().len(), 22);
    assert_eq!(
        list[0],
        json!({"kennung":"WSTG-INFO","bereich":"Informationsgewinnung","status":"Nicht geprüft","hinweis":""})
    );
    assert_eq!(list[12]["status"], "Befund");
    let mut full = report.clone();
    full["pentest"]["owasp"] = list;
    assert!(reports::html(&full).contains("<tr><th>Berechtigung auf Objektebene <span class='vec'>API1:2023</span></th><td>Befund</td><td>Siehe PT-1.</td></tr>"));
    let page = reports::html(&report);
    for part in [
        "Penetrationstest-Bericht",
        "1.2 Überblick",
        "2.3.1 PT-1 – Fremde Bestellungen &lt;script&gt;lesbar",
        "<code>get_object</code>",
        "1/1 behoben",
        "<b>CVSS 4.0 · 8.7:</b>",
        "<b>Schritt 1:</b>",
        "B. Geprüfte Schwachstellenklassen",
        "<th>GET <span class='vec'>/api/orders/</span></th><td>Angemeldet</td><td>Befund</td><td>Mittel</td><td>Keine Seitenbegrenzung.</td>",
        "<div class='area'><b>/api/orders</b><span>1 Endpunkt · 1 auffällig</span><p><i class='l0'>GET</i></p></div>",
        "<tr><th>Befund</th><td class=''>0</td><td class='l0'>1</td><td class=''>0</td></tr>",
    ] {
        assert!(page.contains(part), "{part}");
    }
    assert!(!page.contains("<script>"));
    // The app reads the report as a page and shows a finding with what the report says about it.
    let id: i64 = c
        .query_row("SELECT max(id) FROM reports", [], |r| r.get(0))
        .unwrap();
    assert_eq!(execute(&mut c, 1, Cmd::Report { id }).unwrap(), json!(page));
    let key: String = c
        .query_row(
            "SELECT key FROM issues WHERE json_extract(data,'$.id')='PT-3'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    // Which check reported a finding is on record: the list of findings filters by it.
    let seen = |c: &Connection| {
        c.query_row(
            "SELECT count(*) FROM sightings WHERE p=1 AND scan=1 AND key=?",
            [&key],
            |r| r.get::<_, i64>(0),
        )
    };
    assert_eq!(seen(&c).unwrap(), 1);
    assert_eq!(
        execute(&mut c, 1, Cmd::Finding { key: key.clone() }).unwrap(),
        report["pentest"]["befunde"][1]
    );
    // Manual look at the layout: PHAREN_REPORT=/tmp/bericht.html writes the page, its PDF and the same findings as a plain report.
    if let Ok(p) = std::env::var("PHAREN_REPORT") {
        fs::write(&p, &page).unwrap();
        fs::write(format!("{p}.pdf"), reports::print(&page).unwrap()).unwrap();
        let mut plain = report.clone();
        plain.as_object_mut().unwrap().remove("pentest");
        fs::write(format!("{p}.plain.html"), reports::html(&plain)).unwrap();
        fs::write(
            format!("{p}.plain.pdf"),
            reports::print(&reports::html(&plain)).unwrap(),
        )
        .unwrap();
    }

    // A second start while one runs changes nothing on the scan.
    c.execute("UPDATE projects SET provider='Codex' WHERE id=1", [])
        .unwrap();
    c.execute("UPDATE scans SET running=?", [now()]).unwrap();
    if codex::executable().is_ok() {
        assert_eq!(
            checks::run_scan(&mut c, 1, 1).unwrap_err().to_string(),
            pentest::BUSY
        );
        assert_eq!(
            c.query_row("SELECT hits FROM scans", [], |r| r.get::<_, Option<i64>>(0))
                .unwrap(),
            Some(2)
        );
    }
    c.execute("UPDATE scans SET running=NULL", []).unwrap();

    // A missing login fails the scan with the way out and frees it for the next start.
    let e = run(
        &mut c,
        json!({"is_error":true,"result":"Not logged in · Please run /login"}),
    )
    .unwrap_err();
    assert!(e.to_string().contains("setup-token"), "{e}");
    assert_eq!(hits(&c), None);

    // The report records what the run did.
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&data).unwrap()["pentest"]["lauf"]["schritte"],
        1
    );

    // A deep scan runs in passes: the model splits the project into areas, every area gets its own pass in goal mode,
    // the app counts the files the pass opened and asks once more for the rest, and a closing pass writes the overall report.
    let args = || fs::read_to_string(dir.path().join("args.txt")).unwrap();
    assert!(!args().contains("/goal "));
    let got = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    // Every scenario counts its calls from one and brings its own answers per call.
    let calls = |answers: &[(usize, Value)]| {
        let _ = fs::remove_file(dir.path().join("n.txt"));
        for n in 1..=4 {
            let _ = fs::remove_file(dir.path().join(format!("antwort-{n}.json")));
        }
        for (n, v) in answers {
            fs::write(dir.path().join(format!("antwort-{n}.json")), v.to_string()).unwrap();
        }
    };
    fs::create_dir_all(dir.path().join("app/tests")).unwrap();
    for f in ["app/views.py", "app/urls.py", "app/tests/test_x.py"] {
        fs::write(dir.path().join(f), "x = 1\n").unwrap();
    }
    // The model may name anything: only source files inside the project become mandatory, and an area without any is dropped.
    let areas = json!({"is_error":false,"structured_output":{"bereiche":[
        {"name":"Bestellungen","zweck":"Views und Routen","pfade":["app","../etc","/etc/passwd"]},
        {"name":"Leer","zweck":"Nichts","pfade":["gibtsnicht"]}]}});
    let stored = |c: &Connection| {
        c.query_row(
            "SELECT json_array_length(parts) FROM scans WHERE id=1",
            [],
            |r| r.get::<_, Option<i64>>(0),
        )
        .unwrap()
    };
    deep.set(true);
    calls(&[
        (1, areas.clone()),
        (
            4,
            answer(json!([finding("", "Übergreifend", "Hoch", "Offen")])),
        ),
    ]);
    run(
        &mut c,
        answer(json!([finding("", "Im Bereich", "Mittel", "Offen")])),
    )
    .unwrap();
    assert_eq!(
        got("n.txt").trim(),
        "4",
        "split, area, one more round for the unread file, closing pass"
    );
    assert!(
        got("auftrag-1.txt")
            .starts_with("Du bereitest eine beauftragte White-Box-Sicherheitsprüfung")
            && !got("args-1.txt").contains("/goal ")
    );
    assert!(
        got("args-2.txt").contains("\n/goal Die Prüfung nach dem Auftrag in der Datei /")
            && got("args-2.txt").contains("\n--add-dir\n")
    );
    let brief = got("brief-2.txt");
    assert!(
        brief.contains("Bereich dieses Durchgangs (1 von 1): Bestellungen. Views und Routen\n")
            && brief.contains("\n- app/urls.py\n- app/views.py\n"),
        "{brief}"
    );
    assert!(!brief.contains("test_x") && !brief.contains("passwd") && !brief.contains("WSTG-INFO"));
    // The stand-in only opened app/views.py: the other file is asked for in the same session, without a new goal.
    assert!(
        got("args-3.txt").contains("\n--resume\nsitzung-1\n")
            && !got("args-3.txt").contains("/goal ")
    );
    assert!(
        got("auftrag-3.txt").contains("\n- app/urls.py\n")
            && !got("auftrag-3.txt").contains("- app/views.py")
    );
    assert!(!got("args-4.txt").contains("--resume") && got("auftrag-4.txt").contains("\nBestellungen: 1 von 2 Pflichtdateien gelesen, 1 Endpunkte. Gesamtbild.\n- [Mittel] Im Bereich · app/views.py:12\n"), "{}", got("auftrag-4.txt"));
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let deep_report = serde_json::from_str::<Value>(&data).unwrap()["pentest"].take();
    assert_eq!(deep_report["lauf"]["tief"], true);
    assert_eq!(deep_report["umfang"][0], "Tiefenprüfung in Bereichen: 1 · Pflichtdateien gelesen: 1 von 2 · Quelldateien im Projekt: 2 · Endpunkte durchgegangen: 1, nicht durchgegangen: 0");
    assert_eq!(deep_report["umfang"][1], "Bestellungen: 1 von 2 Pflichtdateien gelesen, 1 Endpunkte. app Nicht gelesen: app/urls.py.");
    assert_eq!(
        deep_report["endpunkte"].as_array().unwrap().len(),
        1,
        "the same endpoint from the area and the closing pass counts once"
    );
    let titles: Vec<&str> = deep_report["befunde"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["titel"].as_str())
        .collect();
    assert_eq!(
        titles,
        ["Übergreifend", "Im Bereich"],
        "the areas' findings and the closing pass's, most severe first"
    );
    assert_eq!(
        (
            deep_report["lauf"]["plan"][0]["t"].as_str(),
            deep_report["lauf"]["plan"][0]["s"].as_str(),
            deep_report["lauf"]["plan"][0]["d"].as_str()
        ),
        (
            Some("Bestellungen"),
            Some("fertig"),
            Some("Views und Routen · 1 von 2 Dateien gelesen · 1 Endpunkte")
        )
    );
    assert_eq!(
        (
            deep_report["lauf"]["plan"][1]["t"].as_str(),
            deep_report["lauf"]["plan"].as_array().map(Vec::len)
        ),
        (Some("Abschluss"), Some(2))
    );
    assert_eq!(stored(&c), None, "a finished run leaves no parts");
    // A deep scan that fails in an area keeps its split; the next start goes on in that area instead of splitting again.
    // A run an older version left names one session and where its routes began; it goes on the same way.
    for old in [false, true] {
        calls(&[
            (1, areas.clone()),
            (
                2,
                json!({"is_error":true,"result":"API Error: Your computer went to sleep mid-response."}),
            ),
        ]);
        assert!(run(&mut c, answer(json!([]))).is_err());
        assert_eq!(stored(&c), Some(1));
        let mut kept: Value = serde_json::from_str(
            &c.query_row(
                "SELECT progress FROM scans WHERE id=1 AND running IS NULL",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            (
                kept["sessions"]["0"].as_str(),
                kept["teile"].as_u64(),
                kept["plan"][0]["s"].as_str()
            ),
            (Some("sitzung-1"), Some(1), Some("läuft"))
        );
        if old {
            kept["session"] = kept["sessions"]["0"].take();
            kept["from"] = json!(0);
            kept.as_object_mut().unwrap().remove("sessions");
        }
        // A stop keeps the split as well, a stop of a standard run keeps nothing (below).
        c.execute("UPDATE scans SET running='lauf'", []).unwrap();
        execute(&mut c, 1, Cmd::StopScan { id: 1 }).unwrap();
        assert!(c
            .query_row(
                "SELECT progress IS NOT NULL FROM scans WHERE id=1",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        *resume.borrow_mut() = Some(kept);
        calls(&[]);
        run(&mut c, answer(json!([]))).unwrap();
        *resume.borrow_mut() = None;
        assert_eq!(
            got("n.txt").trim(),
            "3",
            "area, one more round, closing pass: no second split"
        );
        assert!(
            got("args-1.txt").contains("\n/goal Fortsetzung eines unterbrochenen Laufs")
                && got("args-1.txt").contains("\n--resume\nsitzung-1\n")
        );
        assert_eq!(stored(&c), None);
    }
    // Several areas are in work at the same time; the report lists them in the plan's order, whichever finished first.
    fs::create_dir_all(dir.path().join("lib")).unwrap();
    fs::write(dir.path().join("lib/x.py"), "x = 1\n").unwrap();
    fs::write(dir.path().join("zugleich"), "").unwrap();
    let two = json!({"is_error":false,"structured_output":{"bereiche":[
        {"name":"Bestellungen","zweck":"Views und Routen","pfade":["app"]},
        {"name":"Bibliothek","zweck":"Hilfen","pfade":["lib"]}]}});
    calls(&[(1, two.clone())]);
    run(&mut c, answer(json!([]))).unwrap();
    assert!(
        !dir.path().join("allein").exists(),
        "the second area started while the first was still in work"
    );
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let both = serde_json::from_str::<Value>(&data).unwrap()["pentest"].take();
    let scope: Vec<&str> = both["umfang"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        scope[0].starts_with("Tiefenprüfung in Bereichen: 2 · Pflichtdateien gelesen: 1 von 3 ")
            && scope[1].starts_with("Bestellungen: 1 von 2 ")
            && scope[2].starts_with("Bibliothek: 0 von 1 "),
        "{scope:?}"
    );
    assert!(both["lauf"]["plan"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["s"] == "fertig"));
    assert_eq!(stored(&c), None);
    fs::remove_file(dir.path().join("zugleich")).unwrap();
    // One area at a time, and the second fails: the first one's result makes an interim report, and the scan can still go on.
    team.set(1);
    let count = |c: &Connection, sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    let (reports, issues) = (
        "SELECT count(*) FROM reports",
        "SELECT count(*) FROM issues WHERE p=1",
    );
    assert!(
        execute(&mut c, 1, Cmd::PartReport { id: 1 }).is_err(),
        "nothing to report before an area is done"
    );
    calls(&[
        (1, two),
        (
            4,
            json!({"is_error":true,"result":"API Error: Your computer went to sleep mid-response."}),
        ),
    ]);
    assert!(run(
        &mut c,
        answer(json!([finding("", "Nur im Bereich", "Mittel", "Offen")]))
    )
    .is_err());
    assert_eq!(stored(&c), Some(2));
    let (r0, i0) = (count(&c, reports), count(&c, issues));
    let label = execute(&mut c, 1, Cmd::PartReport { id: 1 }).unwrap();
    assert!(
        label
            .as_str()
            .unwrap()
            .starts_with("Pentest · Zwischenbericht · ")
            && label.as_str().unwrap().contains(" · 1 Befunde, "),
        "{label}"
    );
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let part: Value = serde_json::from_str(&data).unwrap();
    assert!(
        part["title"]
            .as_str()
            .unwrap()
            .ends_with(" · Zwischenbericht")
            && part["pentest"]["zusammenfassung"]
                .as_str()
                .unwrap()
                .starts_with("Zwischenbericht: 1 von 2 Bereichen")
    );
    assert_eq!(
        (
            part["pentest"]["befunde"][0]["titel"].as_str(),
            part["pentest"]["abdeckung"][0]["gruppe"].as_str()
        ),
        (Some("Nur im Bereich"), Some("Zugriffskontrolle"))
    );
    assert_eq!(
        (count(&c, reports), count(&c, issues), stored(&c)),
        (r0 + 1, i0 + 1, Some(2)),
        "one report and one finding more, the areas stay"
    );
    // The run goes on and ends: the finding the interim report filed keeps its number instead of being filed again.
    *resume.borrow_mut() = Some(
        serde_json::from_str(
            &c.query_row("SELECT progress FROM scans WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
        )
        .unwrap(),
    );
    calls(&[]);
    run(&mut c, answer(json!([]))).unwrap();
    *resume.borrow_mut() = None;
    assert_eq!(
        (count(&c, reports), count(&c, issues), stored(&c)),
        (r0 + 2, i0 + 1, None)
    );
    team.set(3);
    fs::remove_dir_all(dir.path().join("lib")).unwrap();
    calls(&[]);
    deep.set(false);

    // A run that fails keeps its state and its session; the next start goes on there instead of starting over.
    c.execute("UPDATE scans SET running='lauf'", []).unwrap();
    let left = |c: &Connection| {
        c.query_row(
            "SELECT progress FROM scans WHERE id=1 AND running IS NULL",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .unwrap()
    };
    assert!(run_as(
        &mut c,
        json!({"is_error":true,"result":"API Error: Your computer went to sleep mid-response."}),
        "lauf"
    )
    .is_err());
    let kept: Value = serde_json::from_str(&left(&c).unwrap()).unwrap();
    assert_eq!(
        (
            kept["session"].as_str(),
            kept["plan"][0]["t"].as_str(),
            kept["found"].as_array().map(Vec::len)
        ),
        (Some("sitzung-1"), Some("Zugriff"), Some(1))
    );
    // The next run takes the session up, with a short note instead of the brief.
    *resume.borrow_mut() = Some(kept);
    run(&mut c, answer(json!([]))).unwrap();
    *resume.borrow_mut() = None;
    assert!(
        args().contains("\n--resume\nsitzung-1\n") && !args().contains("--no-session-persistence"),
        "{}",
        args()
    );
    assert!(fs::read_to_string(dir.path().join("auftrag.txt"))
        .unwrap()
        .starts_with("Der Lauf wurde durch einen technischen Fehler unterbrochen."));
    assert_eq!(
        left(&c),
        None,
        "a finished run leaves nothing to go on with"
    );
    // A failure before the program names a session leaves nothing either.
    fs::write(
        &exe,
        "#!/bin/sh\ncat > /dev/null\necho kaputt >&2\nexit 1\n",
    )
    .unwrap();
    assert!(run(&mut c, json!({})).is_err());
    assert_eq!(left(&c), None);
    fs::write(&exe, &script).unwrap();

    // The model of the check reaches the program; without one it runs its own.
    assert!(!args().contains("--model"));
    model.set("opus");
    run(&mut c, answer(json!([]))).unwrap();
    model.set("");
    assert!(args().contains("\n--model\nopus\n"));

    // Without an own brief the list goes to the model, and every point it left out is stored as not checked.
    own.set(false);
    run(&mut c, answer(json!([]))).unwrap();
    own.set(true);
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let full_report: Value = serde_json::from_str(&data).unwrap();
    assert!(fs::read_to_string(dir.path().join("auftrag.txt"))
        .unwrap()
        .contains("\n- WSTG-INFO · Informationsgewinnung\n"));
    assert_eq!(
        full_report["pentest"]["owasp"].as_array().unwrap().len(),
        22
    );
    assert_eq!(
        full_report["pentest"]["owasp"][21]["status"],
        "Nicht geprüft"
    );

    // A review of scalability: the measured load goes into the brief; the report is no penetration test and scores nothing by CVSS.
    let calls: Vec<Value> = (0..6).map(|i| json!({"startedDateTime":format!("2026-01-01T00:00:{:02}Z", i * 3),"time":40,"request":{"method":"GET","url":"https://portal.invalid/api/status/"},"response":{"status":200}})).collect();
    traffic::ingest(
        &mut c,
        1,
        json!({"log":{"entries":calls}}).to_string().as_bytes(),
    )
    .unwrap();
    topic.set("skalierung");
    run(
        &mut c,
        answer(json!([finding("", "Liste ohne Seiten", "Hoch", "Offen")])),
    )
    .unwrap();
    topic.set("");
    assert!(fs::read_to_string(dir.path().join("auftrag.txt")).unwrap().contains("\n- GET https://portal.invalid/api/status/ · 6 Aufrufe · regelmäßig alle 3 s · Median 40 ms · p95 40 ms · 0 Fehler · 100 % der Gesamtzeit\n"));
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let themed: Value = serde_json::from_str(&data).unwrap();
    assert!(
        themed["pentest"]["thema"] == "Skalierung"
            && themed["pentest"]["befunde"][0].get("cvss").is_none()
    );
    let page = reports::html(&themed);
    assert!(
        page.contains("<h1>Prüfbericht Skalierung</h1>")
            && !page.contains("CVSS")
            && !page.contains("Penetrationstest")
    );
    assert!(reports::html(&full_report).contains("<h1>Penetrationstest-Bericht</h1>"));

    // An audit lays the method of the skill beside its brief and names the folder there; its report stays a penetration test with CVSS scores.
    own.set(false);
    topic.set("audit");
    run(
        &mut c,
        answer(json!([finding(
            "",
            "Fremde Bestellungen lesbar",
            "Hoch",
            "Offen"
        )])),
    )
    .unwrap();
    own.set(true);
    topic.set("");
    assert!(fs::read_to_string(dir.path().join("methode.txt"))
        .unwrap()
        .starts_with("AI-AND-LLM.md\nATTACK-CLASSES.md\n"));
    let brief = fs::read_to_string(dir.path().join("auftrag.txt")).unwrap();
    assert!(
        brief.contains("/methode. Sie bestimmt") && !brief.contains("{methode}"),
        "{brief}"
    );
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let audit: Value = serde_json::from_str(&data).unwrap();
    assert!(audit["pentest"]["thema"].is_null() && audit["pentest"]["befunde"][0]["cvss"] == 8.7);

    // A stopped scan ends its run: nothing is stored and it does not count as failed.
    c.execute("UPDATE scans SET running='lauf',hits=7", [])
        .unwrap();
    execute(&mut c, 1, Cmd::StopScan { id: 1 }).unwrap();
    assert!(execute(&mut c, 1, Cmd::StopScan { id: 1 }).is_err());
    let e = run_as(&mut c, answer(json!([])), "alt").unwrap_err();
    assert_eq!(e.to_string(), "Abgebrochen");
    assert_eq!(
        c.query_row("SELECT hits FROM scans", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
    let label: String = c
        .query_row(
            "SELECT label FROM events ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(label, "Pentest · Abgebrochen");
}

// ponytail: Codex only; Claude Code would read the setup token of real project 1 from the keychain.
#[test]
fn contents_take_page_numbers_from_the_printed_pdf() {
    // The shape Chromium writes: a nested page tree and one dictionary of named destinations.
    let pdf = b"%PDF\n2 0 obj\n<</Type /Page>>\nendobj\n9 0 obj\n<</Type /Page>>\nendobj\n5 0 obj\n<</Type /Page>>\nendobj\n\
6 0 obj\n<</Type /Pages\n/Kids [2 0 R 9 0 R]\n/Parent 8 0 R>>\nendobj\n7 0 obj\n<</Type /Pages\n/Kids [5 0 R]>>\nendobj\n\
8 0 obj\n<</Type /Pages\n/Count 3\n/Kids [6 0 R 7 0 R]>>\nendobj\n3 0 obj\n<</s11 [9 0 R /XYZ 26 792 0]\n/ac [5 0 R /XYZ 26 841 0]>>\nendobj\n\
4 0 obj\n<</Type /Catalog\n/Pages 8 0 R\n/Dests 3 0 R>>\nendobj\n";
    let pages = reports::pages(pdf);
    assert_eq!((pages["s11"], pages["ac"], pages.len()), (2, 3, 2));
    assert!(reports::pages(b"kein PDF").is_empty());
}

#[test]
fn codex_failures_are_read_from_its_stream() {
    assert_eq!(
        pentest::error(&json!({"type":"turn.failed","error":{"message":"Limit"}})),
        Some("Limit")
    );
    assert_eq!(
        pentest::error(&json!({"type":"error","message":"Netz"})),
        Some("Netz")
    );
    assert_eq!(
        pentest::error(&json!({"type":"item.completed","item":{"error":{"message":"x"}}})),
        None
    );
}
// PHAREN_PENTEST_ROOT=<repo> PHAREN_REPORT=<file>.html [PHAREN_PENTEST_NAME=<project>]
#[test]
#[ignore = "runs a real read-only review with Codex on PHAREN_PENTEST_ROOT"]
fn pentest_with_the_real_codex() {
    let mut c = setup();
    let root = std::env::var("PHAREN_PENTEST_ROOT").unwrap();
    let name = std::env::var("PHAREN_PENTEST_NAME").unwrap_or_else(|_| "Test".into());
    c.execute(
        "UPDATE projects SET name=?,root=?,provider='Codex' WHERE id=1",
        [&name, &root],
    )
    .unwrap();
    c.execute(
        "INSERT INTO scans(p,name,agents,kind) VALUES(1,'Pentest','[]','pentest')",
        [],
    )
    .unwrap();
    let job = pentest::claim(&c, 1, 1, true).unwrap();
    println!("{}", pentest::execute(&mut c, job).unwrap());
    let data: String = c
        .query_row(
            "SELECT data FROM reports ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let report: Value = serde_json::from_str(&data).unwrap();
    for f in report["pentest"]["befunde"].as_array().unwrap() {
        println!("{} · {} · {}", f["id"], f["schweregrad"], f["titel"]);
    }
    let page = reports::html(&report);
    let p = std::env::var("PHAREN_REPORT").unwrap();
    fs::write(&p, &page).unwrap();
    fs::write(format!("{p}.pdf"), reports::print(&page).unwrap()).unwrap();
}
#[test]
fn fix_brief_reaches_the_program_as_text() {
    // A folder name with a quote and a brief full of shell syntax: the program gets the brief unchanged.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("it's here");
    std::fs::create_dir(&root).unwrap();
    let brief = "# Auftrag\n$(touch treffer) `touch treffer` 'x' \"y\" ; touch treffer";
    let script = pentest::launcher(
        &dir.path().join("beheben-1"),
        root.to_str().unwrap(),
        std::path::Path::new("/bin/echo"),
        brief,
    )
    .unwrap();
    let out = std::process::Command::new(&script).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), brief);
    assert!(!root.join("treffer").exists());
    // Without a folder, with an unknown program or with an option instead of a brief nothing starts.
    let c = setup();
    let base = dir.path().join("b");
    assert_eq!(
        pentest::fix(&c, 1, "Codex", brief, &base)
            .unwrap_err()
            .to_string(),
        "Zuerst Prüfbereich wählen"
    );
    c.execute("UPDATE projects SET root=?", [root.to_str().unwrap()])
        .unwrap();
    assert_eq!(
        pentest::fix(&c, 1, "GPT", brief, &base)
            .unwrap_err()
            .to_string(),
        "Durchführung braucht Claude Code oder Codex"
    );
    for bad in ["", " \n", "--dangerously-skip-permissions"] {
        assert_eq!(
            pentest::fix(&c, 1, "Codex", bad, &base)
                .unwrap_err()
                .to_string(),
            "Fix-Auftrag fehlt oder ist zu groß"
        );
    }
    assert!(!base.with_extension("command").exists());
}
#[test]
#[cfg(windows)]
fn brief_folder_has_no_short_name() {
    // TEMP names the user folder like this once it has more than eight characters.
    use std::os::windows::process::CommandExt;
    let dir = tempfile::tempdir().unwrap();
    let long = dir.path().join("Ordner mit langem Namen");
    fs::create_dir(&long).unwrap();
    let out = std::process::Command::new("cmd")
        .raw_arg(format!(
            "/d /c for %I in (\"{}\") do @echo %~sI",
            long.display()
        ))
        .output()
        .unwrap();
    let short = String::from_utf8(out.stdout).unwrap();
    let full = pentest::full(std::path::Path::new(short.trim())).unwrap();
    assert!(full.is_dir());
    assert!(full.ends_with("Ordner mit langem Namen"), "{full:?}");
    let text = full.to_str().unwrap();
    assert!(!text.contains('~') && !text.starts_with(r"\\?\"), "{text}");
}
#[test]
fn hadolint_runs_in_the_empty_scan_profile() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().canonicalize().unwrap();
    fs::create_dir(work.join("source")).unwrap();
    fs::write(work.join("source/Dockerfile"), "FROM alpine:latest\n").unwrap();
    let hits = scanners::analyze(&["hadolint.docker".into()], &work, &[]).unwrap();
    assert!(hits.iter().any(|i| i.quelle == "Dockerfile"));
}
#[test]
fn live_state_follows_the_plan_the_model_writes() {
    let say = |id: &str, text: &str| json!({"type":"assistant","message":{"id":id,"model":"claude-x","usage":{"input_tokens":10,"output_tokens":1},"content":[{"type":"text","text":text}]}});
    let v = pentest::replay(
        &[
            say("a", "Überblick steht.\n- **PLAN:** Anmeldung | Sitzungen und Passwörter\n- PLAN: Zugriff | Objektberechtigungen"),
            say("a", "noch dieselbe Nachricht"),
            say("b", "SCHRITT: anmeldung\nROUTE: GET /api/orders/ | Listet Bestellungen\nROUTE: POST /api/login/ | Meldet an"),
            json!({"type":"item.completed","item":{"type":"agent_message","text":"`BEFUND: Hoch | Sitzung läuft nie ab | /repo/app/settings.py:40`\nSCHRITT: Zugriff"}}),
            say("c", "ENDPUNKT: GET /api/orders/ | In Ordnung | Mittel"),
        ],
        "/repo",
    );
    assert_eq!(v["model"], "claude-x");
    assert_eq!(v["tokens"], 33);
    assert_eq!(v["endpoints"], 1);
    // The map knows every listed route with what it does and the area that listed it; the walked one carries its verdicts.
    assert_eq!(
        v["routes"],
        json!([{"e":"GET /api/orders/","a":0,"z":"Listet Bestellungen","s":"In Ordnung","k":"Mittel"},{"e":"POST /api/login/","a":0,"z":"Meldet an"}])
    );
    assert_eq!(
        v["plan"],
        json!([{"t":"Anmeldung","d":"Sitzungen und Passwörter","s":"fertig","n":1},{"t":"Zugriff","d":"Objektberechtigungen","s":"läuft","n":0}])
    );
    assert_eq!(v["found"][0]["title"], "Sitzung läuft nie ab");
    assert_eq!(v["found"][0]["step"], "Anmeldung");
    // The plan lines themselves are no activity; what the model says beside them is.
    let lines: Vec<&str> = v["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["x"].as_str().unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "Überblick steht.",
            "noch dieselbe Nachricht",
            "Prüft: anmeldung",
            "Befund: Sitzung läuft nie ab",
            "Prüft: Zugriff",
            "Endpunkt: GET /api/orders/"
        ]
    );
}
#[test]
fn pasted_token_loses_its_line_wrap() {
    assert_eq!(
        models::tidy(" sk-ant-oat01-abc\n def-GH_1 \r\n"),
        "sk-ant-oat01-abcdef-GH_1"
    );
    assert_eq!(models::tidy(" \n"), "");
}
