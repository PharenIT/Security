use crate::{
    checks, scanners,
    store::{clean, Issue},
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn packages() -> &'static [Value] {
    checks::CATALOG["tools"].as_array().unwrap()
}
fn id(t: &Value) -> &str {
    t["id"].as_str().unwrap()
}
pub fn key(t: &Value) -> String {
    format!("oss.{}", id(t))
}
pub fn named(name: &str) -> Option<&'static Value> {
    packages().iter().find(|t| t["name"] == name)
}
fn by_id(k: &str) -> Result<&'static Value> {
    packages()
        .iter()
        .find(|t| id(t) == k)
        .context("Unbekanntes Tool-Paket")
}
pub fn skills() -> Vec<Value> {
    packages().iter().map(|t|json!({"id":key(t),"package":id(t),"name":t["name"],"title":t["name"],"engine":t["name"],"detail":t["description"],"available":false})).collect()
}
pub fn installed(c: &Connection) -> Result<BTreeMap<String, String>> {
    let mut q = c.prepare("SELECT tool,image FROM installed_packages")?;
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn accepts(t: &Value, path: &Path) -> bool {
    let file = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
    t["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .any(|s| {
            if s.starts_with('.') {
                file.ends_with(s)
            } else {
                file == s
            }
        })
}
fn docker() -> Result<Command> {
    #[cfg(target_os = "macos")]
    let (cli, endpoint) = {
        let cli = [
            "/Applications/Docker.app/Contents/Resources/bin/docker",
            "/Applications/OrbStack.app/Contents/MacOS/xbin/docker",
            "/usr/local/bin/docker",
            "/opt/homebrew/bin/docker",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file());
        let home = dirs::home_dir().context("Benutzerordner fehlt")?;
        let sock = [
            home.join(".docker/run/docker.sock"),
            home.join(".orbstack/run/docker.sock"),
            PathBuf::from("/var/run/docker.sock"),
        ]
        .into_iter()
        .find(|p| p.exists())
        .context("Bitte Docker Desktop oder OrbStack starten.")?;
        (cli, format!("unix://{}", sock.display()))
    };
    #[cfg(windows)]
    let (cli, endpoint) = {
        let base = std::env::var_os("ProgramW6432")
            .or_else(|| std::env::var_os("ProgramFiles"))
            .map(PathBuf::from);
        let exe = base
            .map(|p| p.join("Docker/Docker/resources/bin/docker.exe"))
            .filter(|p| p.is_file());
        (exe, "npipe:////./pipe/docker_engine".to_owned())
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let (cli, endpoint) = (
        Some(PathBuf::from("/usr/bin/docker")),
        "unix:///var/run/docker.sock".to_string(),
    );
    let mut cmd = Command::new(
        cli.context("Docker Desktop mit Linux-Containern wird für Zusatztools benötigt.")?,
    );
    cmd.args(["--host", &endpoint])
        .env_remove("DOCKER_CONTEXT")
        .env_remove("DOCKER_HOST")
        .env_remove("BUILDX_BUILDER")
        .env_remove("DOCKER_TLS_VERIFY")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}
fn execute(
    mut cmd: Command,
    work: &Path,
    timeout: u64,
    container: Option<&str>,
) -> Result<Vec<u8>> {
    let out = work.join("output");
    let log = work.join("diagnostics");
    cmd.current_dir(work)
        .stdout(fs::File::create(&out)?)
        .stderr(fs::File::create(&log)?);
    let mut child = cmd.spawn().context("Docker konnte nicht starten")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                let mut f = fs::File::open(&log)?;
                let len = f.metadata()?.len();
                f.seek(SeekFrom::Start(len.saturating_sub(1800)))?;
                let mut msg = Vec::new();
                f.take(1800).read_to_end(&mut msg)?;
                let diagnostic = String::from_utf8_lossy(&msg);
                if container.is_some()
                    && (diagnostic.contains("No such image")
                        || diagnostic.contains("Unable to find image"))
                {
                    bail!("Das installierte Paket fehlt in Docker. Unter Tools „Neu installieren“ wählen.");
                }
                bail!("Docker/Scanner ({status}): {}", clean(&diagnostic));
            }
            return checks::bounded(&out, 8_000_000);
        }
        if start.elapsed().as_secs() > timeout
            || [&out, &log]
                .iter()
                .any(|f| fs::metadata(f).is_ok_and(|m| m.len() > 8_000_000))
        {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(name) = container {
                let _ = docker()?
                    .args(["rm", "-f", name])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            bail!("Zeit- oder Ausgabelimit für das Tool erreicht.");
        }
        thread::sleep(Duration::from_millis(80));
    }
}
pub fn install(c: &Connection, k: &str) -> Result<Value> {
    let t = by_id(k)?;
    let temp = tempfile::tempdir()?;
    let ctx = temp.path().join("package");
    fs::create_dir(&ctx)?;
    for (name, body) in [
        ("Dockerfile", include_str!("../addons/Dockerfile")),
        ("install.py", include_str!("../addons/install.py")),
        ("scan.py", include_str!("../addons/scan.py")),
        ("packages.json", include_str!("../addons/packages.json")),
    ] {
        fs::write(ctx.join(name), body)?
    }
    let mut build = docker()?;
    build.args([
        "build",
        "--iidfile",
        "image-id",
        "--build-arg",
        &format!("TOOL={k}"),
        "-t",
        &format!("pharen-security-local/{k}:catalog-v1"),
        "package",
    ]);
    execute(build, temp.path(), 1800, None)?;
    let image = fs::read_to_string(temp.path().join("image-id"))?;
    let image = image.trim();
    ensure!(
        image
            .strip_prefix("sha256:")
            .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        "Docker lieferte keine gültige Paket-ID"
    );
    c.execute("INSERT INTO installed_packages(tool,image) VALUES(?,?) ON CONFLICT(tool) DO UPDATE SET image=excluded.image",params![k,image])?;
    Ok(json!(format!(
        "{} installiert",
        t["name"].as_str().unwrap()
    )))
}
pub struct Outcome {
    pub issues: Vec<Issue>,
    pub files: usize,
    pub skipped: usize,
    pub limited: bool,
    pub sbom: Option<String>,
}
pub fn scan(c: &Connection, root: &Path, t: &Value) -> Result<Outcome> {
    let k = id(t);
    let image: String = c
        .query_row(
            "SELECT image FROM installed_packages WHERE tool=?",
            [k],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            anyhow!(
                "{} zuerst unter Tools installieren.",
                t["name"].as_str().unwrap()
            )
        })?;
    ensure!(
        root.is_dir() && !fs::symlink_metadata(root)?.is_symlink(),
        "Quellordner fehlt oder ist ein Verweis"
    );
    let temp = tempfile::tempdir()?;
    let work = temp.path().canonicalize()?;
    let src = work.join("source");
    fs::create_dir(&src)?;
    let root = root.canonicalize()?;
    let start = Instant::now();
    let mut bytes = 0;
    let mut result = Outcome {
        issues: vec![],
        files: 0,
        skipped: 0,
        limited: false,
        sbom: None,
    };
    for path in checks::project_files(&root) {
        if result.files >= 50_000 || start.elapsed().as_secs() >= 120 {
            result.limited = true;
            break;
        }
        if path.starts_with(&work) || !accepts(t, &path) {
            continue;
        }
        let Ok(data) = checks::bounded(&path, 1_000_000) else {
            result.skipped += 1;
            continue;
        };
        bytes += data.len();
        if bytes > 512_000_000 {
            result.limited = true;
            break;
        }
        let dest = src.join(path.strip_prefix(&root)?);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(dest, data)?;
        result.files += 1;
    }
    if result.files == 0 {
        return Ok(result);
    }
    let name = format!(
        "pharen-{}",
        work.file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
            .to_ascii_lowercase()
    );
    let mut cmd = docker()?;
    cmd.args([
        "run",
        "--rm",
        "--pull=never",
        "--name",
        &name,
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--pids-limit=256",
        "--memory=2g",
        "--cpus=2",
        "--tmpfs",
        "/tmp:rw,nosuid,nodev,size=512m",
        "--network",
        if t["online"] == true {
            "bridge"
        } else {
            "none"
        },
    ]);
    cmd.arg("-v").arg(format!(
        "{}:/src:ro",
        src.to_string_lossy().trim_start_matches(r"\\?\")
    ));
    cmd.args([
        "-v",
        &format!("pharen-security-{k}-cache:/cache"),
        &image,
        k,
    ]);
    let output = execute(
        cmd,
        &work,
        if t["online"] == true { 1200 } else { 240 },
        Some(&name),
    )?;
    result.issues = scanners::sarif(&output, t["name"].as_str().unwrap(), Some(&work))?;
    if k == "syft" {
        let doc: Value = serde_json::from_slice(&output)?;
        ensure!(doc["sbom"]["bomFormat"] == "CycloneDX", "SBOM fehlt");
        result.sbom = Some(serde_json::to_string(&doc["sbom"])?)
    }
    Ok(result)
}
