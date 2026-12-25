//! Only negotiate the official stdio protocol and account login. No tools or agent turns.
use anyhow::{anyhow, ensure, Result};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
pub fn executable() -> Result<PathBuf> {
    #[cfg(target_os="macos")]
 let paths=vec![PathBuf::from("/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex"),PathBuf::from("/opt/homebrew/bin/codex"),PathBuf::from("/usr/local/bin/codex")];
    #[cfg(target_os = "windows")]
    let paths = vec![
        PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default())
            .join("OpenAI/Codex/codex.exe"),
        dirs::data_local_dir()
            .unwrap_or_default()
            .join("Programs/Codex/codex.exe"),
    ];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let paths = vec![PathBuf::from("/usr/bin/codex")];
    let path = paths
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file());
    #[cfg(windows)]
    let path = path.or_else(store_executable);
    path.ok_or_else(|| anyhow!("Offizieller Codex-Client am unterstützten Installationsort fehlt"))
}
#[cfg(windows)]
fn store_executable() -> Option<PathBuf> {
    use windows::{core::HSTRING, Management::Deployment::PackageManager};
    // The Store changes the versioned directory with every update. Ask for the
    // current user's registered package, never a program from the project path.
    let packages = PackageManager::new()
        .ok()?
        .FindPackagesByUserSecurityIdPackageFamilyName(
            &HSTRING::new(),
            &HSTRING::from("OpenAI.Codex_2p2nqsd0c76g0"),
        )
        .ok()?;
    packages
        .into_iter()
        .filter_map(|package| package.InstalledPath().ok())
        .map(|dir| PathBuf::from(dir.to_os_string()).join("app/resources/codex.exe"))
        .find(|path| path.is_absolute() && path.is_file())
}
/// The model Codex runs when a project names none, as its own settings say.
pub fn model() -> Option<String> {
    let text = std::fs::read_to_string(dirs::home_dir()?.join(".codex/config.toml")).ok()?;
    // Only the keys before the first table are global.
    text.lines()
        .take_while(|l| !l.trim_start().starts_with('['))
        .find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == "model").then(|| v.trim().trim_matches('"').to_string())
        })
}
pub fn account(login: bool) -> Result<String> {
    let mut child = Command::new(executable()?)
        .args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(32);
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(|r| r.ok()) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if tx.send(v).is_err() {
                    break;
                }
            }
        }
    });
    let end = Instant::now() + Duration::from_secs(if login { 150 } else { 12 });
    let next = || {
        rx.recv_timeout(end.saturating_duration_since(Instant::now()))
            .map_err(|_| anyhow!("Codex-Verbindung beendet oder Zeitlimit erreicht"))
    };
    let response = |id: i64| -> Result<Value> {
        loop {
            let v = next()?;
            if v["id"] == id {
                ensure!(v.get("error").is_none(), "Codex hat die Anfrage abgelehnt");
                return Ok(v["result"].clone());
            }
        }
    };
    let mut send = |value: Value| -> Result<()> {
        writeln!(input, "{value}")?;
        input.flush()?;
        Ok(())
    };
    let result = (|| -> Result<String> {
        send(
            json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"pharen-security","version":"0.1.0"},"capabilities":{}}}),
        )?;
        response(1)?;
        send(json!({"method":"initialized"}))?;
        send(json!({"id":2,"method":"account/read","params":{"refreshToken":false}}))?;
        let account = response(2)?;
        if !login || !account["account"].is_null() {
            return Ok(if account["account"].is_null() {
                "Codex benötigt Anmeldung"
            } else {
                "Codex-Konto angemeldet"
            }
            .into());
        }
        send(json!({"id":3,"method":"account/login/start","params":{"type":"chatgpt"}}))?;
        let res = response(3)?;
        let url = res["authUrl"]
            .as_str()
            .ok_or_else(|| anyhow!("Codex lieferte keine Anmelde-URL"))?;
        ensure!(
            url.starts_with("https://auth.openai.com/") || url.starts_with("https://chatgpt.com/"),
            "Anmeldehost nicht zugelassen"
        );
        #[cfg(target_os = "macos")]
        Command::new("/usr/bin/open").arg(url).status()?;
        #[cfg(target_os = "windows")]
        Command::new(
            std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .ok_or_else(|| anyhow!("Windows-Systemordner fehlt"))?
                .join("System32/rundll32.exe"),
        )
        .args(["url.dll,FileProtocolHandler", url])
        .status()?;
        loop {
            let v = next()?;
            if v["method"] == "account/login/completed" {
                ensure!(v["params"]["success"] == true, "Anmeldung abgebrochen");
                return Ok("Codex-Konto angemeldet".into());
            }
        }
    })();
    drop(input);
    let _ = child.kill();
    let _ = child.wait();
    result
}
