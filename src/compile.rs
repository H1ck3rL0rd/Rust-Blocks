use crate::highlight::Lang;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Normal,
    Info,
    Error,
    Warning,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

#[derive(Clone)]
pub struct Diag {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub severity: Severity,
    pub text: String,
}

pub enum Msg {
    Log(String, LogKind),
    Diag(Diag),
    /// Build finished. `exe` is Some when the build succeeded.
    BuildDone { exe: Option<PathBuf>, run_after: bool },
    /// Captured (non-console) run output finished.
    RunDone,
}

#[derive(Clone)]
pub struct BuildRequest {
    pub sources: Vec<PathBuf>,
    pub workdir: PathBuf,
    pub name: String,
    pub release: bool,
    pub std: String,
    pub extra_flags: String,
    pub cxx: String,
    pub cc: String,
    pub run_after: bool,
}

pub type ChildSlot = Arc<Mutex<Option<Child>>>;

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn is_rust(sources: &[PathBuf]) -> bool {
    sources.iter().any(|s| Lang::of(Some(s)) == Lang::Rust)
}

pub fn output_path(req: &BuildRequest) -> PathBuf {
    let sub = if req.release { "Release" } else { "Debug" };
    req.workdir.join("bin").join(sub).join(exe_name(&req.name))
}

pub fn start_build(req: BuildRequest, tx: Sender<Msg>, slot: ChildSlot) {
    std::thread::spawn(move || {
        let started = Instant::now();
        let out = output_path(&req);
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }

        let (prog, args): (String, Vec<String>) = if is_rust(&req.sources) {
            let mut a = vec![
                req.sources[0].to_string_lossy().to_string(),
                "--edition".into(),
                "2021".into(),
                "-o".into(),
                out.to_string_lossy().to_string(),
            ];
            if req.release {
                a.push("-O".into());
            } else {
                a.push("-g".into());
            }
            ("rustc".into(), a)
        } else {
            let has_cpp = req
                .sources
                .iter()
                .any(|s| Lang::of(Some(s)) == Lang::Cpp && s.extension().map_or(true, |e| e != "c"));
            let only_c = !has_cpp;
            let mut a: Vec<String> = vec!["-Wall".into()];
            if !only_c {
                a.push(format!("-std={}", req.std));
            }
            if req.release {
                a.push("-O2".into());
                a.push("-s".into());
            } else {
                a.push("-g".into());
            }
            a.extend(req.extra_flags.split_whitespace().map(String::from));
            for s in &req.sources {
                a.push(s.to_string_lossy().to_string());
            }
            a.push("-o".into());
            a.push(out.to_string_lossy().to_string());
            (if only_c { req.cc.clone() } else { req.cxx.clone() }, a)
        };

        let _ = tx.send(Msg::Log(
            format!("{} {}", prog, args.join(" ")),
            LogKind::Normal,
        ));

        let mut cmd = Command::new(&prog);
        cmd.args(&args)
            .current_dir(&req.workdir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        no_window(&mut cmd);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Msg::Log(
                    format!("Cannot start '{prog}': {e}. Is the compiler installed and on PATH?"),
                    LogKind::Error,
                ));
                let _ = tx.send(Msg::BuildDone { exe: None, run_after: false });
                return;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *slot.lock().unwrap() = Some(child);

        let mut readers = vec![];
        if let Some(o) = stdout {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                for l in BufReader::new(o).lines().map_while(Result::ok) {
                    emit_line(&tx, l);
                }
            }));
        }
        if let Some(e) = stderr {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                let mut rust_msg: Option<(Severity, String)> = None;
                for l in BufReader::new(e).lines().map_while(Result::ok) {
                    emit_stderr_line(&tx, l, &mut rust_msg);
                }
            }));
        }

        // wait (the Stop button can take the child out of the slot and kill it)
        let status = loop {
            {
                let mut g = slot.lock().unwrap();
                match g.as_mut() {
                    Some(c) => {
                        if let Ok(Some(st)) = c.try_wait() {
                            break st.code().unwrap_or(-1);
                        }
                    }
                    None => break -2, // stopped by user
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        *slot.lock().unwrap() = None;
        for r in readers {
            let _ = r.join();
        }

        let secs = started.elapsed().as_secs();
        let msg = if status == -2 {
            "Build stopped by user.".to_string()
        } else {
            format!(
                "Process terminated with status {} ({} minute(s), {} second(s))",
                status,
                secs / 60,
                secs % 60
            )
        };
        let _ = tx.send(Msg::Log(msg, LogKind::Info));
        let ok = status == 0;
        let _ = tx.send(Msg::BuildDone {
            exe: if ok { Some(out) } else { None },
            run_after: req.run_after && ok,
        });
    });
}

fn emit_line(tx: &Sender<Msg>, l: String) {
    let kind = classify(&l);
    if let Some(d) = parse_gcc(&l) {
        let _ = tx.send(Msg::Diag(d));
    }
    let _ = tx.send(Msg::Log(l, kind));
}

fn emit_stderr_line(tx: &Sender<Msg>, l: String, rust_msg: &mut Option<(Severity, String)>) {
    // Rust: "error[E0425]: text" followed by " --> file:line:col"
    let t = l.trim_start();
    if t.starts_with("error") && t.contains(':') && !t.contains(".rs:") {
        *rust_msg = Some((
            Severity::Error,
            t.splitn(2, ':').nth(1).unwrap_or("").trim().to_string(),
        ));
    } else if t.starts_with("warning") && t.contains(':') && !t.contains(".rs:") {
        *rust_msg = Some((
            Severity::Warning,
            t.splitn(2, ':').nth(1).unwrap_or("").trim().to_string(),
        ));
    } else if let Some(loc) = t.strip_prefix("--> ") {
        if let Some((sev, text)) = rust_msg.take() {
            let mut parts = loc.rsplitn(3, ':');
            let col = parts.next().and_then(|x| x.trim().parse().ok()).unwrap_or(1);
            let line = parts.next().and_then(|x| x.trim().parse().ok()).unwrap_or(1);
            let file = parts.next().unwrap_or("").to_string();
            let _ = tx.send(Msg::Diag(Diag { file, line, col, severity: sev, text }));
        }
    }
    emit_line(tx, l);
}

fn classify(l: &str) -> LogKind {
    if l.contains(": error") || l.contains("fatal error") || l.starts_with("error") || l.contains("undefined reference") {
        LogKind::Error
    } else if l.contains(": warning") || l.starts_with("warning") {
        LogKind::Warning
    } else {
        LogKind::Normal
    }
}

/// Parse `path:line:col: error: message` (path may contain a `C:\` drive colon).
fn parse_gcc(l: &str) -> Option<Diag> {
    let (sev, marker) = [
        (Severity::Error, ": fatal error:"),
        (Severity::Error, ": error:"),
        (Severity::Warning, ": warning:"),
        (Severity::Note, ": note:"),
    ]
    .into_iter()
    .find(|(_, m)| l.contains(m))?;
    let idx = l.find(marker)?;
    let head = &l[..idx];
    let text = l[idx + marker.len()..].trim().to_string();
    let mut parts = head.rsplitn(3, ':');
    let a = parts.next()?;
    let b = parts.next()?;
    let (file, line, col) = match (a.trim().parse::<usize>(), b.trim().parse::<usize>(), parts.next()) {
        (Ok(col), Ok(line), Some(file)) => (file.to_string(), line, col),
        (Ok(line), Err(_), _) => {
            // "path:line" form: b was part of the path
            let file = head.rsplitn(2, ':').nth(1)?.to_string();
            (file, line, 1)
        }
        _ => return None,
    };
    Some(Diag { file, line, col, severity: sev, text })
}

/// Run the executable in a real console window (so stdin works), like Code::Blocks' console runner.
pub fn run_exe(exe: &Path, workdir: &Path, tx: Sender<Msg>, slot: ChildSlot) {
    let exe = exe.to_path_buf();
    let workdir = workdir.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(Msg::Log(
            format!("Executing: \"{}\" (in {})", exe.display(), workdir.display()),
            LogKind::Normal,
        ));
        let started = Instant::now();

        #[cfg(windows)]
        {
            let bat = std::env::temp_dir().join("rustblocks_run.bat");
            let script = format!(
                "@echo off\r\ncd /d \"{}\"\r\n\"{}\"\r\necho.\r\necho Process returned %errorlevel%\r\npause\r\n",
                workdir.display(),
                exe.display()
            );
            if std::fs::write(&bat, script).is_ok() {
                let r = Command::new("cmd")
                    .args(["/C", "start", "RustBlocksConsole"])
                    .arg(&bat)
                    .spawn();
                match r {
                    Ok(_) => {
                        let _ = tx.send(Msg::Log("Console started.".into(), LogKind::Info));
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::Log(format!("Cannot start console: {e}"), LogKind::Error));
                    }
                }
                let _ = tx.send(Msg::RunDone);
                let _ = &slot;
                return;
            }
        }

        #[cfg(not(windows))]
        {
            let quoted = format!(
                "cd '{}' && '{}'; echo; echo \"Process returned $?\"; read -p 'Press Enter to close...' _",
                workdir.display(),
                exe.display()
            );
            let terms: [(&str, &[&str]); 5] = [
                ("x-terminal-emulator", &["-e"]),
                ("gnome-terminal", &["--"]),
                ("konsole", &["-e"]),
                ("xfce4-terminal", &["-x"]),
                ("xterm", &["-e"]),
            ];
            for (t, pre) in terms {
                let mut c = Command::new(t);
                c.args(pre).arg("bash").arg("-c").arg(&quoted);
                if c.spawn().is_ok() {
                    let _ = tx.send(Msg::Log(format!("Console started ({t})."), LogKind::Info));
                    let _ = tx.send(Msg::RunDone);
                    return;
                }
            }
        }

        // Fallback: capture output into the log (stdin closed).
        let mut cmd = Command::new(&exe);
        cmd.current_dir(&workdir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        no_window(&mut cmd);
        match cmd.spawn() {
            Ok(mut child) => {
                let so = child.stdout.take();
                let se = child.stderr.take();
                *slot.lock().unwrap() = Some(child);
                let mut hs = vec![];
                for stream in [so.map(|x| Box::new(x) as Box<dyn std::io::Read + Send>), se.map(|x| Box::new(x) as Box<dyn std::io::Read + Send>)]
                    .into_iter()
                    .flatten()
                {
                    let tx = tx.clone();
                    hs.push(std::thread::spawn(move || {
                        for l in BufReader::new(stream).lines().map_while(Result::ok) {
                            let _ = tx.send(Msg::Log(l, LogKind::Normal));
                        }
                    }));
                }
                let code = loop {
                    {
                        let mut g = slot.lock().unwrap();
                        match g.as_mut() {
                            Some(c) => {
                                if let Ok(Some(st)) = c.try_wait() {
                                    break st.code().unwrap_or(-1);
                                }
                            }
                            None => break -2,
                        }
                    }
                    std::thread::sleep(Duration::from_millis(25));
                };
                *slot.lock().unwrap() = None;
                for h in hs {
                    let _ = h.join();
                }
                let secs = started.elapsed().as_secs();
                let _ = tx.send(Msg::Log(
                    format!(
                        "Process terminated with status {} ({} minute(s), {} second(s))",
                        code,
                        secs / 60,
                        secs % 60
                    ),
                    LogKind::Info,
                ));
            }
            Err(e) => {
                let _ = tx.send(Msg::Log(format!("Cannot run program: {e}"), LogKind::Error));
            }
        }
        let _ = tx.send(Msg::RunDone);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gcc_error_with_windows_path() {
        let d = parse_gcc(r"C:\Users\x\main.cpp:15:5: error: 'cinn' was not declared in this scope").unwrap();
        assert_eq!(d.file, r"C:\Users\x\main.cpp");
        assert_eq!((d.line, d.col), (15, 5));
        assert!(d.severity == Severity::Error);
    }

    #[test]
    fn parses_gcc_warning_unix() {
        let d = parse_gcc("src/a.cpp:3:9: warning: unused variable 'x' [-Wunused-variable]").unwrap();
        assert_eq!(d.file, "src/a.cpp");
        assert_eq!((d.line, d.col), (3, 9));
        assert!(d.severity == Severity::Warning);
    }

    #[test]
    fn ignores_plain_lines() {
        assert!(parse_gcc("Process terminated with status 0").is_none());
    }
}

#[cfg(test)]
mod build_tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn builds_and_reports_errors_with_gpp() {
        if Command::new("g++").arg("--version").output().is_err() {
            return; // g++ not installed here
        }
        let dir = std::env::temp_dir().join(format!("rb_build_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.cpp");
        std::fs::write(&good, "#include <iostream>\nint main(){int n;std::cin>>n;std::cout<<n+1;}\n").unwrap();
        let bad = dir.join("bad.cpp");
        std::fs::write(&bad, "int main(){ undefined_thing(); }\n").unwrap();

        let run = |src: &PathBuf, name: &str| {
            let (tx, rx) = channel();
            let req = BuildRequest {
                sources: vec![src.clone()], workdir: dir.clone(), name: name.into(), release: false,
                std: "c++17".into(), extra_flags: String::new(), cxx: "g++".into(), cc: "gcc".into(), run_after: false,
            };
            start_build(req, tx, Arc::new(Mutex::new(None)));
            let (mut diags, mut ok) = (0, false);
            while let Ok(m) = rx.recv_timeout(Duration::from_secs(60)) {
                match m {
                    Msg::Diag(d) if d.severity == Severity::Error => diags += 1,
                    Msg::BuildDone { exe, .. } => { ok = exe.is_some(); break; }
                    _ => {}
                }
            }
            (ok, diags)
        };
        let (ok, d) = run(&good, "good");
        assert!(ok && d == 0);
        let out = Command::new(dir.join("bin/Debug/good")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        out.stdin.as_ref().map(|_| ());
        let mut out = out;
        out.stdin.take().unwrap().write_all(b"41").unwrap();
        let o = out.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout), "42");
        let (ok, d) = run(&bad, "bad");
        assert!(!ok && d >= 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
