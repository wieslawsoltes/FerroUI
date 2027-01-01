//! Mockable host environment abstraction (`ProbeEnv`) with per-command timeouts.
//!
//! Every diagnostic probe runs against `&dyn ProbeEnv`, allowing macOS, Windows,
//! Linux, iOS, Android, Browser, Cross-Compile, and Signing probes to be 100%
//! unit-tested on every CI platform regardless of host OS.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Captured output of a subprocess execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        !self.timed_out && self.status_code == Some(0)
    }

    pub fn first_line(&self) -> Option<String> {
        self.stdout
            .lines()
            .find(|l| !l.trim().is_empty())
            .or_else(|| self.stderr.lines().find(|l| !l.trim().is_empty()))
            .map(|l| l.trim().to_string())
    }
}

/// Abstract host environment for filesystem, env vars, PATH lookup, and command execution.
pub trait ProbeEnv: Send + Sync {
    /// Target OS name (`"macos"`, `"windows"`, `"linux"`).
    fn os(&self) -> &str;
    /// Target CPU architecture (`"aarch64"`, `"x86_64"`, etc.).
    fn arch(&self) -> &str;
    /// Current working directory.
    fn current_dir(&self) -> PathBuf;
    /// Look up an environment variable.
    fn env_var(&self, key: &str) -> Option<String>;
    /// Whether `path` exists as a file.
    fn is_file(&self, path: &Path) -> bool;
    /// Whether `path` exists as a directory.
    fn is_dir(&self, path: &Path) -> bool;
    /// Read a UTF-8 file if present.
    fn read_to_string(&self, path: &Path) -> Option<String>;
    /// List immediate child file/directory names inside `dir`.
    fn list_dir(&self, dir: &Path) -> Vec<String>;
    /// Locate an executable on `PATH`.
    fn find_on_path(&self, program: &str) -> Option<PathBuf>;
    /// Execute a subprocess with a strict timeout.
    fn run_command(&self, program: &str, args: &[&str], timeout: Duration) -> Option<CommandOutput>;
}

/// Production host environment backed by `std::env`, `std::fs`, and `std::process::Command`.
#[derive(Debug, Clone)]
pub struct SystemProbeEnv {
    cwd: PathBuf,
}

impl SystemProbeEnv {
    pub fn new(cwd: PathBuf) -> Self {
        Self { cwd }
    }

    pub fn from_current_dir() -> Self {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self { cwd }
    }
}

impl ProbeEnv for SystemProbeEnv {
    fn os(&self) -> &str {
        env::consts::OS
    }

    fn arch(&self) -> &str {
        env::consts::ARCH
    }

    fn current_dir(&self) -> PathBuf {
        self.cwd.clone()
    }

    fn env_var(&self, key: &str) -> Option<String> {
        env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn read_to_string(&self, path: &Path) -> Option<String> {
        fs::read_to_string(path).ok()
    }

    fn list_dir(&self, dir: &Path) -> Vec<String> {
        let Ok(rd) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for entry in rd.flatten() {
            names.push(entry.file_name().to_string_lossy().to_string());
        }
        names.sort();
        names
    }

    fn find_on_path(&self, program: &str) -> Option<PathBuf> {
        let path_var = env::var_os("PATH")?;
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(program);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
            #[cfg(windows)]
            {
                for ext in ["exe", "cmd", "bat"] {
                    let with_ext = dir.join(format!("{program}.{ext}"));
                    if with_ext.is_file() {
                        return Some(with_ext);
                    }
                }
            }
        }
        None
    }

    fn run_command(&self, program: &str, args: &[&str], timeout: Duration) -> Option<CommandOutput> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;

        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();

        let (out_tx, out_rx) = mpsc::channel();
        let (err_tx, err_rx) = mpsc::channel();

        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut s) = stdout_pipe {
                let _ = s.read_to_end(&mut buf);
            }
            let _ = out_tx.send(String::from_utf8_lossy(&buf).into_owned());
        });
        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut s) = stderr_pipe {
                let _ = s.read_to_end(&mut buf);
            }
            let _ = err_tx.send(String::from_utf8_lossy(&buf).into_owned());
        });

        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let stdout = out_rx.recv_timeout(Duration::from_millis(250)).unwrap_or_default();
                    let stderr = err_rx.recv_timeout(Duration::from_millis(250)).unwrap_or_default();
                    return Some(CommandOutput {
                        status_code: status.code(),
                        stdout,
                        stderr,
                        timed_out: false,
                    });
                }
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        let stdout =
                            out_rx.recv_timeout(Duration::from_millis(100)).unwrap_or_default();
                        let stderr =
                            err_rx.recv_timeout(Duration::from_millis(100)).unwrap_or_default();
                        return Some(CommandOutput {
                            status_code: None,
                            stdout,
                            stderr,
                            timed_out: true,
                        });
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return None,
            }
        }
    }
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Deterministic mock environment for cross-platform unit testing.
#[derive(Debug, Clone)]
pub struct MockProbeEnv {
    pub os: String,
    pub arch: String,
    pub cwd: PathBuf,
    pub env_vars: BTreeMap<String, String>,
    pub files: BTreeMap<PathBuf, String>,
    pub dirs: BTreeMap<PathBuf, Vec<String>>,
    pub path_bins: BTreeMap<String, PathBuf>,
    pub commands: BTreeMap<(String, Vec<String>), CommandOutput>,
}

impl MockProbeEnv {
    pub fn new(os: &str, arch: &str) -> Self {
        Self {
            os: os.to_string(),
            arch: arch.to_string(),
            cwd: PathBuf::from("/workspace"),
            env_vars: BTreeMap::new(),
            files: BTreeMap::new(),
            dirs: BTreeMap::new(),
            path_bins: BTreeMap::new(),
            commands: BTreeMap::new(),
        }
    }

    pub fn with_env(mut self, k: &str, v: &str) -> Self {
        self.env_vars.insert(k.to_string(), v.to_string());
        self
    }

    pub fn with_file(mut self, path: impl Into<PathBuf>, content: &str) -> Self {
        let p = path.into();
        if let Some(parent) = p.parent() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                let entry = self.dirs.entry(parent.to_path_buf()).or_default();
                if !entry.iter().any(|e| e == name) {
                    entry.push(name.to_string());
                }
            }
        }
        self.files.insert(p, content.to_string());
        self
    }

    pub fn with_dir(mut self, path: impl Into<PathBuf>, children: &[&str]) -> Self {
        self.dirs.insert(
            path.into(),
            children.iter().map(|s| (*s).to_string()).collect(),
        );
        self
    }

    pub fn with_bin(mut self, name: &str, path: impl Into<PathBuf>) -> Self {
        self.path_bins.insert(name.to_string(), path.into());
        self
    }

    pub fn with_cmd(
        mut self,
        program: &str,
        args: &[&str],
        status_code: i32,
        stdout: &str,
        stderr: &str,
    ) -> Self {
        self.commands.insert(
            (program.to_string(), args.iter().map(|s| (*s).to_string()).collect()),
            CommandOutput {
                status_code: Some(status_code),
                stdout: stdout.to_string(),
                stderr: stderr.to_string(),
                timed_out: false,
            },
        );
        self
    }
}

impl ProbeEnv for MockProbeEnv {
    fn os(&self) -> &str {
        &self.os
    }

    fn arch(&self) -> &str {
        &self.arch
    }

    fn current_dir(&self) -> PathBuf {
        self.cwd.clone()
    }

    fn env_var(&self, key: &str) -> Option<String> {
        self.env_vars.get(key).cloned().filter(|v| !v.is_empty())
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains_key(path)
    }

    fn read_to_string(&self, path: &Path) -> Option<String> {
        self.files.get(path).cloned()
    }

    fn list_dir(&self, dir: &Path) -> Vec<String> {
        self.dirs.get(dir).cloned().unwrap_or_default()
    }

    fn find_on_path(&self, program: &str) -> Option<PathBuf> {
        self.path_bins.get(program).cloned()
    }

    fn run_command(&self, program: &str, args: &[&str], _timeout: Duration) -> Option<CommandOutput> {
        let key = (program.to_string(), args.iter().map(|s| (*s).to_string()).collect());
        if let Some(out) = self.commands.get(&key) {
            return Some(out.clone());
        }
        // Also allow matching by file stem if caller passed an absolute path to a mocked binary.
        let basename = Path::new(program)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(program);
        let base_key = (basename.to_string(), key.1);
        self.commands.get(&base_key).cloned()
    }
}
