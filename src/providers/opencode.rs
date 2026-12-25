//! OpenCode Go quota adapter.
//!
//! Borrows OpenCode's own sign-in (read-only, never written) and asks the Go usage endpoint:
//!   {"usage":{"rolling":{"status":"ok","percent":12,"resetsAt":"…"},
//!             "weekly":{…},"monthly":{…}}}
//! `percent` is *used*. A console key (`oc_sk_…`, or any non-OAuth API key) goes to
//! `/zen/go/v1/usage`; an OAuth sign-in goes to `/inference/go/v1/usage` and carries
//! `x-opencode-org-id`. Credential lookup order follows Codenotch's `opencode.rs` (MIT).

use crate::model::{ProviderSnapshot, QuotaWindow, FIVE_HOURS_SECS, SEVEN_DAYS_SECS};
use crate::util::{self, HttpResult};
use rusqlite::OpenFlags;
use serde_json::Value;
use std::path::{Path, PathBuf};

const API_KEY_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";
const OAUTH_USAGE_URL: &str = "https://opencode.ai/inference/go/v1/usage";

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading(
        "opencode",
        "OpenCode",
        "OC",
        "#38bdf8",
        "سهمیهٔ OpenCode Go",
    )
}

/// OpenCode's data dirs: $XDG_DATA_HOME/opencode, ~/.local/share/opencode, and on Windows
/// %APPDATA%/opencode and %LOCALAPPDATA%/opencode.
fn data_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
        push(PathBuf::from(x).join("opencode"));
    }
    if let Some(home) = util::home() {
        push(home.join(".local").join("share").join("opencode"));
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|x| !x.is_empty()) {
            push(PathBuf::from(appdata).join("opencode"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|x| !x.is_empty()) {
            push(PathBuf::from(local).join("opencode"));
        }
    }
    out
}

fn config_dir_exists() -> bool {
    util::home()
        .map(|h| h.join(".config").join("opencode").is_dir())
        .unwrap_or(false)
}

pub fn detect() -> Option<ProviderSnapshot> {
    let has_files = data_dirs()
        .iter()
        .any(|d| d.join("auth.json").is_file() || d.join("opencode.db").is_file());
    if has_files || config_dir_exists() || util::find_binary(&["opencode"]).is_some() {
        Some(info())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Credentials (borrowed, never written, never logged)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Credential {
    token: String,
    oauth: bool,
    org: Option<String>,
}

fn credential_from(entry: &Value) -> Option<Credential> {
    if let Some(token) = util::non_empty_str(Some(entry)) {
        return Some(Credential {
            token,
            oauth: false,
            org: None,
        });
    }
    let obj = entry.as_object()?;
    if obj.get("type").and_then(|t| t.as_str()) == Some("oauth") {
        let token = util::non_empty_str(obj.get("access"))?;
        let meta = obj.get("metadata");
        let org = util::non_empty_str(meta.and_then(|m| m.get("orgID")));
        return Some(Credential {
            token,
            oauth: true,
            org,
        });
    }
    let token = ["key", "apiKey", "api_key", "token", "accessToken"]
        .iter()
        .find_map(|f| util::non_empty_str(obj.get(*f)))?;
    Some(Credential {
        token,
        oauth: false,
        org: None,
    })
}

fn read_auth_json(dir: &Path) -> Option<Value> {
    util::read_json(&dir.join("auth.json"))
}

/// Open the database strictly read-only; fall back to `immutable=1` when the live DB is locked.
fn open_ro(path: &Path) -> Option<rusqlite::Connection> {
    if !path.is_file() {
        return None;
    }
    let works = |c: &rusqlite::Connection| {
        c.prepare("SELECT 1 FROM credential LIMIT 1")
            .and_then(|mut s| s.query([]).map(|_| ()))
            .is_ok()
    };
    if let Ok(c) = rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        if works(&c) {
            return Some(c);
        }
    }
    let mut uri = String::from("file:///");
    uri.push_str(
        &path
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
            .replace('#', "%23")
            .replace('?', "%3F"),
    );
    uri.push_str("?immutable=1");
    rusqlite::Connection::open_with_flags(
        &uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
    .filter(works)
}

/// Active rows for OpenCode's own integrations, newest first.
fn credential_rows(conn: &rusqlite::Connection) -> Vec<(String, String)> {
    conn.prepare(
        "SELECT integration_id, value FROM credential \
         WHERE integration_id IN ('opencode-go', 'opencode') AND COALESCE(active, 1) != 0 \
         ORDER BY time_updated DESC",
    )
    .and_then(|mut s| {
        s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

fn credential_for(rows: &[(String, String)], id: &str) -> Option<Credential> {
    rows.iter().filter(|(i, _)| i == id).find_map(|(_, raw)| {
        serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|v| credential_from(&v))
    })
}

fn is_console_key(cred: &Credential) -> bool {
    !cred.oauth && cred.token.starts_with("oc_sk_")
}

fn console_for(rows: &[(String, String)], id: &str) -> Option<Credential> {
    rows.iter().filter(|(i, _)| i == id).find_map(|(_, raw)| {
        let cred = serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|v| credential_from(&v))?;
        is_console_key(&cred).then_some(cred)
    })
}

#[derive(Default)]
struct DirCreds {
    file_go: Option<Credential>,
    file_opencode: Option<Credential>,
    db_rows: Vec<(String, String)>,
}

fn creds_in(dir: &Path) -> DirCreds {
    let root = read_auth_json(dir);
    DirCreds {
        file_go: root.as_ref().and_then(|r| r.get("opencode-go")).and_then(credential_from),
        file_opencode: root.as_ref().and_then(|r| r.get("opencode")).and_then(credential_from),
        db_rows: open_ro(&dir.join("opencode.db"))
            .map(|c| credential_rows(&c))
            .unwrap_or_default(),
    }
}

fn load_credential() -> Option<Credential> {
    let found: Vec<DirCreds> = data_dirs().iter().map(|d| creds_in(d)).collect();

    // An `oc_sk_` console key always wins: db `opencode`, db `opencode-go`, auth.json `opencode`,
    // auth.json `opencode-go`.
    for d in &found {
        if let Some(c) = console_for(&d.db_rows, "opencode") {
            return Some(c);
        }
    }
    for d in &found {
        if let Some(c) = console_for(&d.db_rows, "opencode-go") {
            return Some(c);
        }
    }
    for d in &found {
        if let Some(c) = d.file_opencode.clone().filter(is_console_key) {
            return Some(c);
        }
    }
    for d in &found {
        if let Some(c) = d.file_go.clone().filter(is_console_key) {
            return Some(c);
        }
    }
    // Before 1.18: auth.json `opencode-go`, then the database, then auth.json `opencode` (OAuth).
    for d in &found {
        if let Some(c) = d.file_go.clone() {
            return Some(c);
        }
    }
    for d in &found {
        if let Some(c) = credential_for(&d.db_rows, "opencode-go")
            .or_else(|| credential_for(&d.db_rows, "opencode"))
        {
            return Some(c);
        }
    }
    for d in &found {
        if let Some(c) = d.file_opencode.clone().filter(|c| c.oauth) {
            return Some(c);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Probe
// ---------------------------------------------------------------------------

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let Some(cred) = load_credential() else {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("برای دیدن سهمیهٔ OpenCode Go وارد شوید: «opencode auth login»."),
        ));
    };

    let url = if cred.oauth {
        OAUTH_USAGE_URL
    } else {
        API_KEY_USAGE_URL
    };
    let auth = format!("Bearer {}", cred.token);
    let mut headers: Vec<(&str, &str)> = vec![("Authorization", &auth)];
    if let Some(org) = cred.org.as_deref() {
        headers.push(("x-opencode-org-id", org));
    }

    Some(match util::http_get_json(url, &headers) {
        HttpResult::Ok(v) => {
            let windows = windows_from(&v);
            if windows.is_empty() {
                snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("اشتراک OpenCode Go روی این حساب پنجرهٔ سهمیه‌ای ندارد."),
                )
            } else {
                snap.finish("ok", "official", windows, None)
            }
        }
        HttpResult::Unauthorized => snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("کلید یا نشست OpenCode پذیرفته نشد؛ در کنسول OpenCode کلید تازه بسازید یا دوباره وارد شوید."),
        ),
        HttpResult::RateLimited(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("OpenCode: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        ),
        HttpResult::Http(403) => snap.finish(
            "unavailable",
            "official",
            vec![],
            Some("این حساب اشتراک OpenCode Go فعال ندارد."),
        ),
        HttpResult::Http(0) => snap.finish(
            "error",
            "official",
            vec![],
            Some("OpenCode: پاسخ سرور قابل خواندن نبود."),
        ),
        HttpResult::Http(code) => {
            let note = format!("OpenCode: سرور با کد {code} پاسخ داد.");
            snap.finish("error", "official", vec![], Some(&note))
        }
        HttpResult::Network(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("OpenCode: اتصال به سرور برقرار نشد."),
        ),
    })
}

/// `percent` is already *used*; reset times arrive as RFC3339.
fn windows_from(v: &Value) -> Vec<QuotaWindow> {
    let Some(usage) = v.get("usage") else {
        return vec![];
    };
    let mut out: Vec<QuotaWindow> = Vec::new();
    for (id, label, duration) in [
        ("rolling", "۵ ساعته", Some(FIVE_HOURS_SECS)),
        ("weekly", "هفتگی", Some(SEVEN_DAYS_SECS)),
        ("monthly", "ماهانه", None),
    ] {
        let Some(entry) = usage.get(id) else {
            continue;
        };
        let Some(pct) = entry.get("percent").and_then(|x| x.as_f64()) else {
            continue;
        };
        if !pct.is_finite() {
            continue;
        }
        let resets_at = entry.get("resetsAt").and_then(util::parse_ts_value);
        out.push(
            QuotaWindow::new(id, label, Some(pct / 100.0)).reset(resets_at, duration),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_go_usage_reply() {
        let v: Value = serde_json::json!({
            "usage": {
                "rolling": {"status": "ok", "percent": 12, "resetsAt": "2026-09-06T12:31:06.611Z"},
                "weekly": {"status": "ok", "percent": 40, "resetsAt": "2026-09-10T00:00:00Z"},
                "monthly": null
            }
        });
        let windows = windows_from(&v);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, "rolling");
        assert!((windows[0].used.unwrap() - 0.12).abs() < 1e-9);
        assert!(windows[0].resets_at.is_some());
        assert_eq!(windows[1].id, "weekly");
        assert_eq!(windows[1].duration_secs, Some(SEVEN_DAYS_SECS));
    }

    #[test]
    fn reads_both_auth_json_shapes() {
        let api = credential_from(&serde_json::json!({"type": "api", "key": "oc_sk_test"}));
        assert!(!api.unwrap().oauth);
        let oauth = credential_from(&serde_json::json!({
            "type": "oauth", "access": "tok", "metadata": {"orgID": "org_1"}
        }))
        .unwrap();
        assert!(oauth.oauth);
        assert_eq!(oauth.org.as_deref(), Some("org_1"));
        let bare = credential_from(&serde_json::json!("plain-key")).unwrap();
        assert_eq!(bare.token, "plain-key");
    }
}
