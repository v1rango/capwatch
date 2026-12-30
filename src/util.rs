//! Small platform/network helpers shared by the providers.
//! Nothing here logs or prints secrets.

use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

/// Extra folders where agent CLIs commonly land even when they are not on PATH.
fn extra_bin_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(home) = home() {
        for rel in [
            ".local/bin",
            ".local/share/opencode/bin",
            ".opencode/bin",
            ".claude/local",
            ".grok/bin",
            ".dsh/bin",
            ".bun/bin",
            ".npm-global/bin",
            ".cargo/bin",
        ] {
            out.push(home.join(rel));
        }
    }
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from("/opt/homebrew/bin"));
        out.push(PathBuf::from("/usr/local/bin"));
    }
    out
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Find an executable by name in PATH and the usual per-user install folders.
pub fn find_binary(names: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.extend(extra_bin_dirs());

    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .collect()
    } else {
        Vec::new()
    };

    for dir in &dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for name in names {
            let direct = dir.join(name);
            if is_executable_file(&direct) {
                return Some(direct);
            }
            for ext in &exts {
                let candidate = dir.join(format!("{name}.{ext}"));
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// A JSON value from a file; `None` when the file is missing or unreadable/malformed.
pub fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn non_empty_str(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// RFC3339 timestamp → Unix seconds.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s.trim())
        .ok()
        .map(|d| d.timestamp())
}

/// A reset timestamp that may be an RFC3339 string, Unix seconds, or Unix milliseconds.
pub fn parse_ts_value(v: &Value) -> Option<i64> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
            return Some(t.timestamp());
        }
        // Numeric strings such as "1790585719" or "1790585719000"
        if let Ok(n) = s.parse::<i64>() {
            return normalise_epoch(n);
        }
        return None;
    }
    if let Some(f) = v.as_f64() {
        if !f.is_finite() || f <= 0.0 || f > 1e15 {
            return None;
        }
        return normalise_epoch(f as i64);
    }
    None
}

/// Seconds stay seconds; millisecond epochs are scaled down. Reject out-of-range epochs.
fn normalise_epoch(n: i64) -> Option<i64> {
    if n <= 0 {
        return None;
    }
    let secs = if n > 100_000_000_000 {
        n / 1000
    } else {
        n
    };
    (secs > 86_400 && secs <= 4_102_444_800).then_some(secs)
}

/// Latin digits → Persian digits (for labels built in Rust).
pub fn fa_num(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    if n < 0 {
        out.push('-');
    }
    for ch in s.chars() {
        out.push(match ch {
            '0' => '۰',
            '1' => '۱',
            '2' => '۲',
            '3' => '۳',
            '4' => '۴',
            '5' => '۵',
            '6' => '۶',
            '7' => '۷',
            '8' => '۸',
            '9' => '۹',
            other => other,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Subprocess helper with a hard timeout
// ---------------------------------------------------------------------------

pub struct ExecResult {
    /// Exit status was success (exit code 0).
    pub ok: bool,
    pub timed_out: bool,
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

fn read_capped<R: Read>(mut reader: R, cap: usize, tx: mpsc::Sender<String>) {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if buf.len() < cap {
                    let take = n.min(cap - buf.len());
                    buf.extend_from_slice(&chunk[..take]);
                }
                // keep draining so the child never blocks on a full pipe
            }
        }
    }
    let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
}

fn collect_reader(rx: mpsc::Receiver<String>, wait: Duration) -> String {
    rx.recv_timeout(wait).unwrap_or_default()
}

/// Run a CLI with stdin closed and a hard deadline. Never blocks forever on grandchild processes
/// that inherit stdout/stderr: reader threads are detached after a short grace period.
pub fn run_with_timeout(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    cwd: Option<&Path>,
) -> Result<ExecResult, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", program.display()))?;

    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || read_capped(stdout, 512 * 1024, out_tx));
    } else {
        let _ = out_tx.send(String::new());
    }
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || read_capped(stderr, 128 * 1024, err_tx));
    } else {
        let _ = err_tx.send(String::new());
    }

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => break None,
        }
    };

    let grace = Duration::from_secs(3);
    let stdout = collect_reader(out_rx, grace);
    let stderr = collect_reader(err_rx, grace);

    Ok(ExecResult {
        ok: !timed_out && status.map(|s| s.success()).unwrap_or(false),
        timed_out,
        status: status.and_then(|s| s.code()),
        stdout,
        stderr,
    })
}

// ---------------------------------------------------------------------------
// HTTP helper
// ---------------------------------------------------------------------------

pub enum HttpResult {
    Ok(Value),
    Unauthorized,
    /// 429 with an optional Retry-After in seconds.
    RateLimited(#[allow(dead_code)] Option<u64>),
    /// Non-2xx status code (0 = 2xx body was not valid JSON).
    Http(u16),
    Network(#[allow(dead_code)] String),
}

const MAX_JSON_BYTES: u64 = 4 * 1024 * 1024;

/// GET a JSON document with a bounded timeout and response size. Headers are never echoed into errors.
pub fn http_get_json(url: &str, headers: &[(&str, &str)]) -> HttpResult {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("CapWatch/", env!("CARGO_PKG_VERSION")))
        .build();
    let mut req = agent.get(url).set("Accept", "application/json");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) => {
            let mut body = Vec::new();
            let limited = resp.into_reader().take(MAX_JSON_BYTES + 1);
            if limited.take(MAX_JSON_BYTES + 1).read_to_end(&mut body).is_err()
                || body.len() as u64 > MAX_JSON_BYTES
            {
                return HttpResult::Http(0);
            }
            match serde_json::from_slice::<Value>(&body) {
                Ok(v) => HttpResult::Ok(v),
                Err(_) => HttpResult::Http(0),
            }
        }
        Err(ureq::Error::Status(code, resp)) => match code {
            401 => HttpResult::Unauthorized,
            429 => {
                let retry = resp
                    .header("retry-after")
                    .and_then(|s| s.trim().parse::<u64>().ok());
                HttpResult::RateLimited(retry)
            }
            other => HttpResult::Http(other),
        },
        Err(ureq::Error::Transport(t)) => {
            // Keep only a short, header-free description.
            let kind = t.kind();
            HttpResult::Network(format!("{kind}"))
        }
    }
}

