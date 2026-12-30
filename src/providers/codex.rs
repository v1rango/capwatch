//! Codex (OpenAI) quota adapter.
//!
//! 1. Live: borrows the session Codex keeps in `~/.codex/auth.json`
//!    (`tokens.access_token` + `tokens.account_id`) and GETs
//!    https://chatgpt.com/backend-api/wham/usage. The reply carries
//!    `rate_limit.primary_window` / `secondary_window` with
//!    `used_percent`, `limit_window_seconds`, `reset_at` / `reset_after_seconds`.
//! 2. Fallback: the newest local rollout log under `~/.codex/sessions/**/rollout-*.jsonl`
//!    contains the last `token_count` snapshot (`rate_limits.primary/secondary` with
//!    `used_percent`, `window_minutes`, `resets_at`). Shown as `stale` + `local`.
//! Credentials are read-only here; Codex renews them itself.
//! Wire format cross-checked against Codenotch's `codex.rs` (MIT).

use crate::model::{ProviderSnapshot, QuotaWindow};
use crate::util::{self, HttpResult};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{SystemTime};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading("codex", "Codex", "CX", "#10a37f", "سهمیهٔ Codex")
}

fn codex_home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("CODEX_HOME").filter(|x| !x.is_empty()) {
        return Some(PathBuf::from(h));
    }
    util::home().map(|h| h.join(".codex"))
}

fn auth_path() -> Option<PathBuf> {
    codex_home().map(|h| h.join("auth.json"))
}

fn sessions_dir() -> Option<PathBuf> {
    codex_home().map(|h| h.join("sessions"))
}

pub fn detect() -> Option<ProviderSnapshot> {
    let has_auth = auth_path().map(|p| p.is_file()).unwrap_or(false);
    let has_sessions = sessions_dir().map(|p| p.is_dir()).unwrap_or(false);
    if has_auth || has_sessions || util::find_binary(&["codex"]).is_some() {
        Some(info())
    } else {
        None
    }
}

struct Cred {
    access_token: String,
    account_id: Option<String>,
}

fn read_cred() -> Option<Cred> {
    let v = util::read_json(&auth_path()?)?;
    let tokens = v.get("tokens")?;
    let access_token = util::non_empty_str(tokens.get("access_token"))?;
    let account_id = util::non_empty_str(tokens.get("account_id"));
    Some(Cred {
        access_token,
        account_id,
    })
}

fn fetch_live(cred: &Cred, now: i64) -> Result<Vec<QuotaWindow>, HttpResult> {
    let auth = format!("Bearer {}", cred.access_token);
    let mut headers: Vec<(&str, &str)> = vec![("Authorization", &auth)];
    if let Some(id) = cred.account_id.as_deref() {
        headers.push(("ChatGPT-Account-Id", id));
    }
    match util::http_get_json(USAGE_URL, &headers) {
        HttpResult::Ok(v) => Ok(windows_from_usage(&v, now)),
        other => Err(other),
    }
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let now = util::now_secs();
    let cred = read_cred();
    let fallback = || -> Option<Rollout> {
        let dir = sessions_dir()?;
        let file = newest_rollout(&dir)?;
        rollout_snapshot(&file, now)
    };

    let live_err: Option<HttpResult> = match cred.as_ref() {
        Some(cred) => match fetch_live(cred, now) {
            Ok(windows) if !windows.is_empty() => {
                return Some(snap.finish("ok", "official", windows, None));
            }
            Ok(_) => None,
            Err(e) => Some(e),
        },
        None => None,
    };

    // A local rollout snapshot is better than an empty row: prefer it when live failed,
    // was missing, or had no windows to show.
    if let Some(r) = fallback() {
        if !r.windows.is_empty() {
            let note = match &live_err {
                Some(HttpResult::Unauthorized) => {
                    "نشست زندهٔ Codex پذیرفته نشد؛ نمایش از آخرین نشست محلی."
                }
                Some(HttpResult::RateLimited(_)) => {
                    "Codex فعلاً محدودیت نرخ دارد؛ نمایش از آخرین نشست محلی."
                }
                Some(_) => "اتصال زنده به Codex ممکن نشد؛ نمایش از آخرین نشست محلی.",
                None if cred.is_none() => "برای Codex وارد نشده‌اید؛ نمایش از آخرین نشست محلی.",
                None => "پاسخ زندهٔ Codex پنجره‌ای نداشت؛ نمایش از آخرین نشست محلی.",
            };
            let mut out = snap.finish("stale", "local", r.windows, Some(note));
            if let Some(plan) = r.plan.as_deref() {
                out = out.with_tagline(&format!("Codex · طرح {plan}"));
            }
            return Some(out);
        }
    }

    match live_err {
        Some(HttpResult::Unauthorized) => Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("نشست Codex منقضی یا نامعتبر است؛ «codex» را دوباره اجرا کنید."),
        )),
        Some(HttpResult::RateLimited(_)) => Some(snap.finish(
            "error",
            "official",
            vec![],
            Some("Codex: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        )),
        Some(HttpResult::Http(0)) => Some(snap.finish(
            "error",
            "official",
            vec![],
            Some("Codex: پاسخ سرور قابل خواندن نبود."),
        )),
        Some(HttpResult::Http(code)) => {
            let note = format!("Codex: سرور با کد {code} پاسخ داد.");
            Some(snap.finish("error", "official", vec![], Some(&note)))
        }
        Some(HttpResult::Network(_)) => Some(snap.finish(
            "error",
            "official",
            vec![],
            Some("Codex: اتصال به سرور برقرار نشد."),
        )),
        Some(HttpResult::Ok(_)) => None,
        None => {
            if cred.is_none() {
                Some(snap.finish(
                    "needs_auth",
                    "none",
                    vec![],
                    Some("برای Codex وارد نشده‌اید؛ «codex» را اجرا و وارد شوید."),
                ))
            } else {
                Some(snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("پاسخ Codex پنجرهٔ سهمیه‌ای نداشت."),
                ))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Label by window length: "5h limit" says more than "primary" (free plans have shown 30 days).
fn label_for(window_secs: Option<i64>, fallback_id: &str) -> String {
    match window_secs {
        Some(s) if s > 0 => {
            let mins = s as f64 / 60.0;
            if mins < 55.0 {
                let rounded = ((mins / 10.0).round() as i64 * 10).max(1);
                format!("{} دقیقه", util::fa_num(rounded))
            } else if mins < 60.0 * 23.5 {
                let h = (mins / 60.0).round().max(1.0) as i64;
                format!("{} ساعته", util::fa_num(h))
            } else {
                let days = (mins / (60.0 * 24.0)).round().max(1.0) as i64;
                match days {
                    7 => "هفتگی".to_string(),
                    30 => "ماهانه".to_string(),
                    d => format!("{} روزه", util::fa_num(d)),
                }
            }
        }
        _ => {
            if fallback_id == "primary" {
                "نشست فعلی".to_string()
            } else {
                "بازهٔ بلندتر".to_string()
            }
        }
    }
}

fn reset_of(w: &Value, now: i64, epoch_key: &str, delay_key: &str) -> Option<i64> {
    w.get(epoch_key).and_then(util::parse_ts_value).or_else(|| {
        w.get(delay_key)
            .and_then(|x| x.as_f64())
            .filter(|f| f.is_finite() && *f >= 0.0 && *f <= 366.0 * 86_400.0)
            .and_then(|f| now.checked_add(f.round() as i64))
    })
}

fn window_from(w: &Value, id: &str, now: i64) -> Option<QuotaWindow> {
    if !w.is_object() {
        return None;
    }
    let pct = w
        .get("used_percent")
        .and_then(|x| x.as_f64())
        .filter(|f| f.is_finite())?;
    let window_secs = w
        .get("limit_window_seconds")
        .and_then(|x| x.as_f64())
        .filter(|f| f.is_finite() && *f > 0.0)
        .map(|f| f as i64)
        .or_else(|| {
            w.get("window_minutes")
                .and_then(|x| x.as_f64())
                .filter(|f| f.is_finite() && *f > 0.0)
                .map(|f| (f * 60.0) as i64)
        });
    let resets_at = reset_of(w, now, "reset_at", "reset_after_seconds")
        .or_else(|| reset_of(w, now, "resets_at", "resets_in_seconds"));
    Some(
        QuotaWindow::new(id, &label_for(window_secs, id), Some(pct / 100.0))
            .reset(resets_at, window_secs),
    )
}

fn windows_from_usage(v: &Value, now: i64) -> Vec<QuotaWindow> {
    let mut out = Vec::new();
    let Some(rl) = v.get("rate_limit") else {
        return out;
    };
    for (id, key) in [("primary", "primary_window"), ("secondary", "secondary_window")] {
        if let Some(w) = rl.get(key).and_then(|x| window_from(x, id, now)) {
            out.push(w);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Local rollout fallback
// ---------------------------------------------------------------------------

struct Rollout {
    windows: Vec<QuotaWindow>,
    plan: Option<String>,
}

fn newest_rollout(dir: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: u8, best: &mut Option<(SystemTime, PathBuf)>) {
        if depth > 6 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                walk(&path, depth + 1, best);
            } else if ft.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("rollout-") && name.ends_with(".jsonl") {
                    if let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) {
                        let better = best
                            .as_ref()
                            .map(|(t, _)| mtime > *t)
                            .unwrap_or(true);
                        if better {
                            *best = Some((mtime, path));
                        }
                    }
                }
            }
        }
    }
    let mut best = None;
    walk(dir, 0, &mut best);
    best.map(|(_, p)| p)
}

/// Read at most the last `max_bytes` of a file (rollout logs grow large).
fn read_tail(path: &Path, max_bytes: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.take(max_bytes).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn rollout_snapshot(path: &Path, now: i64) -> Option<Rollout> {
    let text = read_tail(path, 2 * 1024 * 1024)?;
    for line in text.lines().rev() {
        if !line.contains("rate_limits") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(rl) = v
            .get("rate_limits")
            .or_else(|| v.pointer("/payload/rate_limits"))
            .filter(|x| x.is_object())
        else {
            continue;
        };
        // Additional buckets (Spark, etc.) must never stand in for core Codex.
        if let Some(limit_id) = rl
            .get("limit_id")
            .or_else(|| rl.get("limitId"))
            .and_then(|x| x.as_str())
        {
            if limit_id != "codex" {
                continue;
            }
        }
        let mut windows = Vec::new();
        for id in ["primary", "secondary"] {
            if let Some(w) = rl.get(id).and_then(|x| window_from(x, id, now)) {
                windows.push(w);
            }
        }
        if windows.is_empty() {
            continue;
        }
        let plan = rl
            .get("plan_type")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string());
        return Some(Rollout { windows, plan });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_primary_and_secondary() {
        let v: Value = serde_json::json!({
            "rate_limit": {
                "primary_window": {"used_percent": 12.5, "limit_window_seconds": 18000, "reset_after_seconds": 600},
                "secondary_window": {"used_percent": 40.0, "limit_window_seconds": 604800, "reset_at": 1790585719}
            }
        });
        let now = 1_790_000_000;
        let windows = windows_from_usage(&v, now);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, "primary");
        assert_eq!(windows[0].label, "۵ ساعته");
        assert_eq!(windows[0].resets_at, Some(now + 600));
        assert_eq!(windows[1].id, "secondary");
        assert_eq!(windows[1].label, "هفتگی");
        assert_eq!(windows[1].resets_at, Some(1790585719));
        assert!((windows[1].used.unwrap() - 0.40).abs() < 1e-9);
    }

    #[test]
    fn parses_rollout_snapshot_and_skips_other_buckets() {
        let dir = std::env::temp_dir().join(format!("capwatch-codex-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("rollout-test.jsonl");
        let lines = [
            r#"{"timestamp":"2026-12-25T10:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"spark","primary":{"used_percent":99.0,"window_minutes":300,"resets_at":1790585719}}}}"#,
            r#"{"timestamp":"2026-12-25T10:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":10.0,"window_minutes":300,"resets_at":1790585719},"secondary":{"used_percent":55.0,"window_minutes":10080,"resets_at":1791000000},"plan_type":"plus"}}}"#,
        ];
        std::fs::write(&file, lines.join("\n")).unwrap();
        let r = rollout_snapshot(&file, 1_790_000_000).unwrap();
        assert_eq!(r.windows.len(), 2);
        assert_eq!(r.windows[0].label, "۵ ساعته");
        assert_eq!(r.windows[1].label, "هفتگی");
        assert!((r.windows[1].used.unwrap() - 0.55).abs() < 1e-9);
        assert_eq!(r.plan.as_deref(), Some("plus"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
