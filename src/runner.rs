//! Running `dust_pre`, `dust` and `dust_post`: inside WSL, as native
//! executables, or with the built-in demo solver. Output arrives line by line
//! over a channel so the GUI never blocks.

use crate::demo;
use crate::model::{Project, RunMode, RunnerSettings};
use crate::theme::Status;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pre,
    Solver,
    Post,
}

impl Stage {
    pub fn exe(self) -> &'static str {
        match self {
            Stage::Pre => "dust_pre",
            Stage::Solver => "dust",
            Stage::Post => "dust_post",
        }
    }
    pub fn input(self) -> &'static str {
        match self {
            Stage::Pre => "dust_pre.in",
            Stage::Solver => "dust.in",
            Stage::Post => "dust_post.in",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Stage::Pre => "Preprocessor",
            Stage::Solver => "Solver",
            Stage::Post => "Post-processor",
        }
    }
}

pub enum Event {
    Line(String),
    Done { ok: bool, summary: String },
}

/// Called after every event so the GUI repaints.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

const PID_MARK: &str = "__DUSTBENCH_PID__";
const HELPER: &str = ".dustbench_run.sh";

/// Program and argument of a stage. A coupled solver run goes through the
/// script that starts DUST, MBDyn and the preCICE adapter together.
fn program(p: &Project, stage: Stage) -> (String, String) {
    if stage == Stage::Solver && p.coupling.enabled {
        let python = p.coupling.python.trim();
        (if python.is_empty() { "python3".into() } else { python.to_string() }, crate::coupling::RUN_SCRIPT.to_string())
    } else {
        (exe_path(&p.runner, stage), stage.input().to_string())
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(_cmd: &mut Command) {}

fn wsl(settings: &RunnerSettings) -> Command {
    let mut c = Command::new("wsl.exe");
    c.env("WSL_UTF8", "1");
    if !settings.distro.trim().is_empty() {
        c.arg("-d").arg(settings.distro.trim());
    }
    no_window(&mut c);
    c
}

/// Program output is UTF-8; `wsl.exe`'s own messages may be UTF-16.
fn decode(bytes: &[u8]) -> String {
    let zeros = bytes.iter().filter(|b| **b == 0).count();
    if zeros > 0 && zeros * 3 >= bytes.len() {
        let wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&wide).replace('\0', "")
    } else {
        String::from_utf8_lossy(bytes).replace('\0', "")
    }
}

pub struct Job {
    pub stage: Stage,
    pub started: Instant,
    pub mode: RunMode,
    rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
    child: Option<Arc<Mutex<Child>>>,
    linux_pid: Arc<Mutex<Option<u32>>>,
    settings: RunnerSettings,
}

impl Job {
    pub fn poll(&mut self) -> Vec<Event> {
        self.rx.try_iter().collect()
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Ask the run to end. The `Done` event still arrives.
    pub fn stop(&mut self) {
        if self.stop.swap(true, Ordering::Relaxed) {
            return;
        }
        let Some(child) = self.child.clone() else { return };
        let pid = *self.linux_pid.lock().unwrap();
        let settings = self.settings.clone();
        let in_wsl = self.mode == RunMode::Wsl;
        std::thread::spawn(move || {
            if let (true, Some(pid)) = (in_wsl, pid) {
                let _ = wsl(&settings).args(["--exec", "kill", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                std::thread::sleep(Duration::from_millis(400));
            }
            let _ = child.lock().unwrap().kill();
        });
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The command line a stage runs with, for display.
pub fn describe(p: &Project, stage: Stage) -> String {
    let s = &p.runner;
    let (exe, input) = program(p, stage);
    match s.mode {
        RunMode::Wsl => {
            let d = if s.distro.trim().is_empty() { String::new() } else { format!(" -d {}", s.distro.trim()) };
            format!("wsl{d} --cd <case folder> --exec {exe} {input}")
        }
        RunMode::Native => format!("{exe} {input}"),
        RunMode::Demo if stage == Stage::Solver && p.coupling.enabled => "built-in demo solver with a made-up coupled body motion (synthetic data, not DUST or MBDyn)".to_string(),
        RunMode::Demo => format!("built-in demo {} (synthetic data, not DUST)", stage.label().to_lowercase()),
    }
}

fn exe_path(s: &RunnerSettings, stage: Stage) -> String {
    let dir = s.bin_dir.trim();
    let own = s.programs[stage as usize].trim();
    let name = if own.is_empty() { stage.exe() } else { own };
    // the user's own program given with its folder is used exactly as written
    if name.contains('/') || name.contains('\\') {
        return name.to_string();
    }
    match s.mode {
        _ if dir.is_empty() => name.to_string(),
        RunMode::Wsl => format!("{}/{}", dir.trim_end_matches('/'), name),
        _ => Path::new(dir).join(name).to_string_lossy().to_string(),
    }
}

/// The helper every WSL run goes through: it prints its process id (so Stop
/// can end exactly this run), runs the user's set-up line, then becomes the program.
fn helper_text(s: &RunnerSettings) -> String {
    let setup = s.setup.trim();
    let setup = if setup.is_empty() { String::new() } else { format!("{setup}\n") };
    format!("#!/bin/sh\n# Written by Dustbench. Prints the process id so Stop can end exactly this run.\necho \"{PID_MARK} $$\"\n{setup}exec \"$@\"\n")
}

pub fn start(p: &Project, stage: Stage, wake: Wake) -> Result<Job, String> {
    start_paced(p, stage, wake, demo::PACE_MS)
}

/// Like `start`; `demo_pace_ms` is the wall time a demo solver run is stretched to.
pub fn start_paced(p: &Project, stage: Stage, wake: Wake, demo_pace_ms: u64) -> Result<Job, String> {
    let root = p.path.clone().ok_or("Save the project to a folder first.")?;
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let linux_pid = Arc::new(Mutex::new(None));
    let mut job = Job {
        stage,
        started: Instant::now(),
        mode: p.runner.mode,
        rx,
        stop: stop.clone(),
        child: None,
        linux_pid: linux_pid.clone(),
        settings: p.runner.clone(),
    };

    if p.runner.mode == RunMode::Demo {
        let project = p.clone();
        std::thread::spawn(move || {
            let emit = |line: String| {
                let _ = tx.send(Event::Line(line));
                wake();
            };
            let result = demo::run(&project, stage, &emit, &stop, demo_pace_ms);
            let (ok, summary) = match result {
                Ok(s) => (true, s),
                Err(e) => (false, e),
            };
            let _ = tx.send(Event::Done { ok, summary });
            wake();
        });
        return Ok(job);
    }

    let (exe, input) = program(p, stage);
    if stage == Stage::Solver && p.coupling.enabled && p.runner.mode == RunMode::Native {
        return Err("Coupled runs need DUST in WSL: MBDyn and preCICE are Linux programs. Change this on the Project page.".into());
    }
    let mut cmd = match p.runner.mode {
        RunMode::Wsl => {
            std::fs::write(root.join(HELPER), helper_text(&p.runner)).map_err(|e| format!("Cannot write {HELPER}: {e}"))?;
            let mut c = wsl(&p.runner);
            c.arg("--cd").arg(&root).args(["--exec", "env", "GFORTRAN_UNBUFFERED_PRECONNECTED=y"]);
            if p.runner.threads > 0 {
                c.arg(format!("OMP_NUM_THREADS={}", p.runner.threads));
            }
            for (k, v) in p.runner.env.iter().filter(|(k, _)| !k.trim().is_empty()) {
                c.arg(format!("{}={v}", k.trim()));
            }
            // a set-up line may use bash features (source, module); plain runs stay on sh
            let shell = if p.runner.setup.trim().is_empty() { "sh" } else { "bash" };
            c.args([shell, &format!("./{HELPER}"), &exe, &input]);
            c
        }
        _ => {
            let mut c = Command::new(&exe);
            c.arg(&input).current_dir(&root).env("GFORTRAN_UNBUFFERED_PRECONNECTED", "y");
            if p.runner.threads > 0 {
                c.env("OMP_NUM_THREADS", p.runner.threads.to_string());
            }
            for (k, v) in p.runner.env.iter().filter(|(k, _)| !k.trim().is_empty()) {
                c.env(k.trim(), v);
            }
            no_window(&mut c);
            c
        }
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| match p.runner.mode {
        RunMode::Wsl => format!("Could not start wsl.exe ({e}). Is WSL installed? See the Project page."),
        _ => format!("Could not start '{exe}' ({e}). Check the executable folder on the Project page."),
    })?;

    let saw_error = Arc::new(AtomicBool::new(false));
    let mut readers = vec![];
    let streams: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
    ];
    for stream in streams.into_iter().flatten() {
        let (tx, wake, pid, saw_error) = (tx.clone(), wake.clone(), linux_pid.clone(), saw_error.clone());
        readers.push(std::thread::spawn(move || pump(stream, &tx, &wake, &pid, &saw_error)));
    }

    let child = Arc::new(Mutex::new(child));
    job.child = Some(child.clone());
    std::thread::spawn(move || {
        for r in readers {
            let _ = r.join();
        }
        let code = loop {
            match child.lock().unwrap().try_wait() {
                Ok(Some(status)) => break status.code(),
                Ok(None) => {}
                Err(_) => break None,
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        let stopped = stop.load(Ordering::Relaxed);
        let errors = saw_error.load(Ordering::Relaxed);
        let (ok, summary) = match (stopped, code, errors) {
            (true, _, _) => (false, "Stopped.".to_string()),
            (_, Some(0), false) => (true, format!("{} finished.", stage.label())),
            (_, Some(0), true) => (false, format!("{} ended, but its output reports an error.", stage.label())),
            (_, Some(c), _) => (false, format!("{} ended with exit code {c}.", stage.label())),
            (_, None, _) => (false, format!("{} was terminated.", stage.label())),
        };
        let _ = tx.send(Event::Done { ok, summary });
        wake();
    });
    Ok(job)
}

fn pump(stream: Box<dyn Read + Send>, tx: &Sender<Event>, wake: &Wake, pid: &Mutex<Option<u32>>, saw_error: &AtomicBool) {
    let mut reader = BufReader::new(stream);
    let mut buf = vec![];
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = decode(&buf);
        // a carriage return alone redraws a progress line: keep each state
        for piece in text.split(['\r', '\n']) {
            let line = piece.trim_end();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.trim().strip_prefix(PID_MARK) {
                *pid.lock().unwrap() = rest.trim().parse().ok();
                continue;
            }
            if line.trim_start().to_ascii_uppercase().starts_with("ERROR") {
                saw_error.store(true, Ordering::Relaxed);
            }
            if tx.send(Event::Line(line.to_string())).is_err() {
                return;
            }
        }
        wake();
    }
}

/// `--> Step 12 of 100 simulation time: 0.11` -> (12, 100, 0.11)
pub fn parse_step(line: &str) -> Option<(usize, usize, f64)> {
    let rest = line.trim().strip_prefix("-->")?.trim().strip_prefix("Step")?;
    let mut words = rest.split_whitespace();
    let it = words.next()?.parse().ok()?;
    if words.next()? != "of" {
        return None;
    }
    let n = words.next()?.parse().ok()?;
    let t = words.last().and_then(|w| w.replace(['D', 'd'], "e").parse().ok()).unwrap_or(f64::NAN);
    Some((it, n, t))
}

// ---------------------------------------------------------------------------
// WSL connection test
// ---------------------------------------------------------------------------

pub struct CheckLine {
    pub status: Status,
    pub text: String,
}

fn capture(mut cmd: Command) -> Result<(bool, String), String> {
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let mut text = decode(&out.stdout);
    let err = decode(&out.stderr);
    if !err.trim().is_empty() {
        text.push_str(&err);
    }
    Ok((out.status.success(), text.trim().to_string()))
}

/// Test the configured runner in the background; lines arrive as they are known.
pub fn check(settings: RunnerSettings, wake: Wake) -> Receiver<CheckLine> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let say = |status, text: String| {
            let _ = tx.send(CheckLine { status, text });
            wake();
        };
        let stages = [Stage::Pre, Stage::Solver, Stage::Post];
        let names: Vec<String> = stages.iter().map(|s| exe_path(&settings, *s)).collect();
        match settings.mode {
            RunMode::Demo => say(Status::Info, "Demo mode needs nothing installed. It writes synthetic data, not DUST results.".into()),
            RunMode::Native => {
                for exe in &names {
                    let mut c = Command::new(exe);
                    no_window(&mut c);
                    // DUST has no --version; starting it without input and seeing it run is enough
                    match c.arg("__dustgui_missing_input__").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
                        Ok(_) => say(Status::Good, format!("'{exe}' starts.")),
                        Err(e) => say(Status::Bad, format!("'{exe}' could not be started: {e}")),
                    }
                }
            }
            RunMode::Wsl => {
                let mut list = wsl(&RunnerSettings { distro: String::new(), ..settings.clone() });
                list.args(["-l", "-q"]);
                let distros: Vec<String> = match capture(list) {
                    Err(e) => {
                        say(Status::Bad, format!("wsl.exe could not be started ({e}). WSL is not installed: follow step 1 below."));
                        return;
                    }
                    Ok((false, text)) => {
                        say(Status::Bad, format!("WSL is not ready: {}", first_lines(&text, 3)));
                        return;
                    }
                    Ok((true, text)) => text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
                };
                if distros.is_empty() {
                    say(Status::Bad, "WSL is installed but has no Linux distribution: follow step 1 below.".into());
                    return;
                }
                say(Status::Good, format!("WSL is installed. Distributions: {}.", distros.join(", ")));
                let wanted = settings.distro.trim();
                if !wanted.is_empty() && !distros.iter().any(|d| d == wanted) {
                    say(Status::Bad, format!("Distribution '{wanted}' is not in that list."));
                    return;
                }
                // `command -v` finds names on PATH and accepts full paths alike; the
                // set-up line runs first, as it does before a real run
                let setup = settings.setup.trim();
                let prefix = if setup.is_empty() { String::new() } else { format!("{setup} >/dev/null 2>&1; ") };
                let quoted: Vec<String> = names.iter().map(|n| format!("'{}'", n.replace('\'', "'\\''"))).collect();
                let script = format!("{prefix}ok=0; for p in {}; do command -v \"$p\" || ok=1; done; exit $ok", quoted.join(" "));
                let mut probe = wsl(&settings);
                probe.args(["--exec", "bash", "-c", &script]);
                match capture(probe) {
                    Err(e) => say(Status::Bad, format!("Could not run a command in WSL: {e}")),
                    Ok((true, text)) => say(Status::Good, format!("Programs found: {}", text.lines().collect::<Vec<_>>().join(", "))),
                    Ok((false, text)) => {
                        let found: Vec<&str> = text.lines().filter(|l| l.starts_with('/')).collect();
                        let detail = if found.is_empty() { "none of them".to_string() } else { format!("only {}", found.join(", ")) };
                        say(Status::Bad, format!("{} are not all available in WSL (found {detail}). Check the folder and program names above, or set DUST up (step 2 below).", names.join(", ")));
                    }
                }
            }
        }
    });
    rx
}

fn first_lines(text: &str, n: usize) -> String {
    text.lines().filter(|l| !l.trim().is_empty()).take(n).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_lines_are_parsed() {
        assert_eq!(parse_step(" --> Step 12 of 100 simulation time: 0.11"), Some((12, 100, 0.11)));
        assert_eq!(parse_step("--> Step 3 of 40 simulation time:   2.5000E-02").map(|x| x.2), Some(0.025));
        assert_eq!(parse_step("Elapsed wall time: 3.2"), None);
    }

    #[test]
    fn decodes_utf8_and_utf16() {
        assert_eq!(decode(b"Ubuntu\n"), "Ubuntu\n");
        let wide: Vec<u8> = "Ubuntu\n".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(decode(&wide), "Ubuntu\n");
    }

    #[test]
    fn demo_mode_describes_itself_as_synthetic() {
        let mut p = Project::default();
        p.runner.mode = RunMode::Demo;
        assert!(describe(&p, Stage::Solver).contains("synthetic"));
        p.runner.mode = RunMode::Wsl;
        p.runner.bin_dir = "/opt/dust/bin/".into();
        assert!(describe(&p, Stage::Pre).contains("/opt/dust/bin/dust_pre dust_pre.in"));
    }
}
