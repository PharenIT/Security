use anyhow::{anyhow, ensure, Result};
use std::process::Command;

// ponytail: only macOS can tell cheaply; on Windows the hint to install stays visible.
pub fn installed() -> bool {
    cfg!(target_os = "macos")
        && dirs::home_dir().is_some_and(|d| {
            d.join("Library/LaunchAgents/de.pharen.pruefwerk.daily.plist")
                .exists()
        })
}
#[cfg(target_os = "macos")]
pub fn install() -> Result<String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let exe = std::env::current_exe()?.canonicalize()?;
    let path = exe
        .to_str()
        .ok_or_else(|| anyhow!("Ungültiger Installationspfad"))?;
    ensure!(
        !path.starts_with("/Volumes/") && !path.contains("/AppTranslocation/"),
        "App zuerst unter Programme installieren"
    );
    let dir = dirs::home_dir()
        .ok_or_else(|| anyhow!("Benutzerordner fehlt"))?
        .join("Library/LaunchAgents");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("de.pharen.pruefwerk.daily.plist");
    let tag = path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let mut output = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&file)
        .map_err(|e| anyhow!("Benutzerauftrag bereits vorhanden oder nicht beschreibbar: {e}"))?;
    writeln!(output,"<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Label</key><string>de.pharen.pruefwerk.daily</string><key>ProgramArguments</key><array><string>{tag}</string><string>--tick</string></array><key>StartInterval</key><integer>60</integer><key>RunAtLoad</key><true/></dict></plist>")?;
    drop(output);
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    let uid = std::str::from_utf8(&uid.stdout)?.trim();
    if !Command::new("/bin/launchctl")
        .args(["bootstrap", &format!("gui/{uid}")])
        .arg(&file)
        .status()?
        .success()
    {
        std::fs::remove_file(file)?;
        return Err(anyhow!("launchd hat den Benutzerauftrag abgelehnt"));
    }
    Ok("Benutzerauftrag installiert".into())
}
#[cfg(target_os = "windows")]
pub fn install() -> Result<String> {
    let exe = std::env::current_exe()?;
    let command = format!("\"{}\" --tick", exe.display());
    let schtasks = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or_else(|| anyhow!("Systemordner fehlt"))?,
    )
    .join("System32/schtasks.exe");
    let status = Command::new(schtasks)
        .args([
            "/Create",
            "/TN",
            "Pruefwerk-Tagesauftrag",
            "/SC",
            "MINUTE",
            "/MO",
            "1",
            "/IT",
            "/TR",
            &command,
        ])
        .stdin(std::process::Stdio::null())
        .status()?;
    ensure!(
        status.success(),
        "Windows hat die Registrierung abgelehnt oder die Aufgabe besteht bereits"
    );
    Ok("Benutzerauftrag installiert".into())
}
