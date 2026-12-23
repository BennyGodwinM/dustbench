//! Update check against the project's GitHub releases, the per-user settings
//! file, and the launcher for the dependency set-up script.
//!
//! The check is one plain GET to api.github.com, made with the `curl.exe`
//! that ships with Windows; nothing about the user or their projects is sent.
//! An update is only downloaded and started when the user clicks.

use crate::runner::Wake;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// `https://github.com/<owner>/<name>`, from Cargo.toml. Empty = no update source.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// `owner/name` of the repository releases are read from.
pub fn slug() -> Option<String> {
    let rest = REPOSITORY.trim().trim_end_matches('/').trim_end_matches(".git").strip_prefix("https://github.com/")?;
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (parts.next().is_none() && ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

/// The user guide on the repository's GitHub Pages site (published from `docs/`).
pub fn guide_url() -> Option<String> {
    let slug = slug()?;
    let (owner, name) = slug.split_once('/')?;
    Some(format!("https://{}.github.io/{name}/USER_GUIDE.html", owner.to_ascii_lowercase()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// (file name, download address) of the installer, when the release has one
    pub installer: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate(String),
    Available(Release),
    Downloading(Release),
    Downloaded(PathBuf),
    Failed(String),
}

fn numbers(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|x| x.parse().ok()).collect()
}

/// Whether version `a` is newer than `b` ("v0.2.0" vs "0.1.9").
pub fn newer(a: &str, b: &str) -> bool {
    let (x, y) = (numbers(a), numbers(b));
    let n = x.len().max(y.len());
    for i in 0..n {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

/// Read GitHub's "latest release" answer.
pub fn parse_release(json: &str, slug: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("unexpected answer from GitHub ({e})"))?;
    // the tag reads "v0.3.0"; versions are written without the letter, like the program's own
    let version = v["tag_name"].as_str().ok_or("the answer names no release")?.trim().trim_start_matches(['v', 'V']).to_string();
    // only files of this repository's own releases are ever downloaded
    let prefix = format!("https://github.com/{slug}/releases/download/");
    let installer = v["assets"].as_array().into_iter().flatten().find_map(|a| {
        let (name, url) = (a["name"].as_str()?, a["browser_download_url"].as_str()?);
        let lower = name.to_ascii_lowercase();
        (lower.ends_with(".exe") && lower.contains("setup") && url.starts_with(&prefix) && !name.contains(['/', '\\'])).then(|| (name.to_string(), url.to_string()))
    });
    Ok(Release {
        version,
        notes: v["body"].as_str().unwrap_or("").chars().take(4000).collect(),
        page: v["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from).unwrap_or_else(|| format!("https://github.com/{slug}/releases")),
        installer,
    })
}

fn curl() -> Command {
    let mut c = Command::new("curl.exe");
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

fn fetch_latest(slug: &str) -> State {
    let url = format!("https://api.github.com/repos/{slug}/releases/latest");
    let out = curl()
        .args(["-sS", "-L", "--max-time", "20", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: dustbench-update-check", "-w", "\n%{http_code}", &url])
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) => return State::Failed(format!("Could not start curl.exe ({e}).")),
    };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or((text.as_str(), ""));
    match code.trim() {
        "200" => match parse_release(body, slug) {
            Ok(r) if newer(&r.version, VERSION) => State::Available(r),
            Ok(r) => State::UpToDate(r.version),
            Err(e) => State::Failed(e),
        },
        "404" => State::Failed("No published release found. (A private repository's releases cannot be read without signing in.)".into()),
        "403" | "429" => State::Failed("GitHub is limiting requests from this network right now. Try again later.".into()),
        "" | "000" => State::Failed(format!("No connection to GitHub. {}", String::from_utf8_lossy(&out.stderr).trim())),
        other => State::Failed(format!("GitHub answered with status {other}.")),
    }
}

pub struct Updater {
    pub state: State,
    rx: Option<Receiver<State>>,
    /// a check the user did not ask for stays quiet when it finds nothing
    quiet: bool,
}

impl Default for Updater {
    fn default() -> Self {
        Updater { state: State::Idle, rx: None, quiet: false }
    }
}

impl Updater {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn check(&mut self, wake: Wake, quiet: bool) {
        if self.busy() {
            return;
        }
        let Some(slug) = slug() else {
            self.state = State::Failed("This build has no update source: set `repository` in Cargo.toml to the GitHub repository.".into());
            return;
        };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.quiet = quiet;
        if !quiet {
            self.state = State::Checking;
        }
        std::thread::spawn(move || {
            let _ = tx.send(fetch_latest(&slug));
            wake();
        });
    }

    /// Download the installer of the release on offer into the Downloads folder.
    pub fn download(&mut self, wake: Wake) {
        let State::Available(r) = self.state.clone() else { return };
        let Some((name, url)) = r.installer.clone() else { return };
        let dir = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
        let target = dir.join(&name);
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.quiet = false;
        self.state = State::Downloading(r);
        std::thread::spawn(move || {
            let part = target.with_extension("part");
            let status = curl().args(["-sS", "-L", "--fail", "--max-time", "600", "-H", "User-Agent: dustbench-update-check", "-o"]).arg(&part).arg(&url).output();
            let state = match status {
                Ok(o) if o.status.success() => match std::fs::rename(&part, &target) {
                    Ok(()) => State::Downloaded(target),
                    Err(e) => State::Failed(format!("Could not save the installer: {e}")),
                },
                Ok(o) => {
                    let _ = std::fs::remove_file(&part);
                    State::Failed(format!("Download failed. {}", String::from_utf8_lossy(&o.stderr).trim()))
                }
                Err(e) => State::Failed(format!("Could not start curl.exe ({e}).")),
            };
            let _ = tx.send(state);
            wake();
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(state) => {
                self.rx = None;
                let nothing = matches!(state, State::UpToDate(_) | State::Failed(_));
                if !(self.quiet && nothing) {
                    self.state = state;
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.rx = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }
}

/// Start a downloaded installer. The app keeps running; the installer asks to close it.
pub fn run_installer(file: &Path) -> Result<(), String> {
    Command::new(file).spawn().map(|_| ()).map_err(|e| format!("Could not start {}: {e}", file.display()))
}

// ---------------------------------------------------------------------------
// per-user settings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub check_updates_at_start: bool,
    /// Dark palette (the default) or light.
    pub dark: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { check_updates_at_start: true, dark: true }
    }
}

fn settings_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Dustbench").join("settings.json"))
}

impl Settings {
    pub fn load() -> Settings {
        settings_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(f) = settings_file() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, serde_json::to_string_pretty(self).unwrap_or_default());
        }
    }
}

// ---------------------------------------------------------------------------
// dependency set-up
// ---------------------------------------------------------------------------

/// The set-up script: next to the installed program, or in the source tree.
pub fn deps_script() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    [here.join("setup").join("install-deps.ps1"), here.join("installer").join("install-deps.ps1"), PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("installer").join("install-deps.ps1")]
        .into_iter()
        .find(|f| f.is_file())
}

/// Open the dependency set-up in its own PowerShell window. The script
/// explains each step and asks before it downloads or installs anything.
pub fn open_deps_setup() -> Result<(), String> {
    let script = deps_script().ok_or("The set-up script (install-deps.ps1) was not found next to the program.")?;
    let mut c = Command::new("powershell.exe");
    c.args(["-NoLogo", "-NoExit", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0010); // its own console window
    }
    c.spawn().map(|_| ()).map_err(|e| format!("Could not start PowerShell: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("v0.2.0", "0.1.9") && newer("1.0", "0.9.9") && newer("0.1.10", "0.1.9"));
        assert!(!newer("v0.1.0", "0.1.0") && !newer("0.1", "0.1.0") && !newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn release_answer_is_read_and_foreign_downloads_are_refused() {
        let json = r#"{"tag_name":"v0.3.0","html_url":"https://github.com/someone/dustbench/releases/tag/v0.3.0","body":"notes",
            "assets":[{"name":"evil-setup.exe","browser_download_url":"https://example.com/evil-setup.exe"},
                      {"name":"Dustbench-0.3.0-setup.exe","browser_download_url":"https://github.com/someone/dustbench/releases/download/v0.3.0/Dustbench-0.3.0-setup.exe"}]}"#;
        let r = parse_release(json, "someone/dustbench").unwrap();
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.installer.unwrap().0, "Dustbench-0.3.0-setup.exe");
        assert!(parse_release("{}", "a/b").is_err());
    }
}
