//! Claude Code quota adapter.
//!
//! Borrows the OAuth session Claude Code stores in `~/.claude/.credentials.json`
//! (`claudeAiOauth.accessToken` / `expiresAt`) and calls the same usage endpoint the CLI uses:
//!   GET https://api.anthropic.com/api/oauth/usage
//!   Authorization: Bearer <token>
//!   anthropic-beta: oauth-2025-04-20
//! The reply carries `limits[]` (`kind`, `percent` = used, `resets_at`) and/or the older
//! `five_hour` / `seven_day` objects (`utilization` = used %, `resets_at`).
//! The credential is read-only here; renewing it is the CLI's job (run `claude`).
//! Wire format cross-checked against Codenotch's `usage.rs` (MIT).

use crate::model::{ProviderSnapshot, QuotaWindow, FIVE_HOURS_SECS, SEVEN_DAYS_SECS};
use crate::util::{self, HttpResult};
use serde_json::Value;
use std::path::PathBuf;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading(
        "claude",
        "Claude Code",
        "CC",
        "#d97757",
        "سهمیهٔ Claude Code",
    )
}

fn credentials_path() -> Option<PathBuf> {
    util::home().map(|h| h.join(".claude").join(".credentials.json"))
}

pub fn detect() -> Option<ProviderSnapshot> {
    let has_creds = credentials_path().map(|p| p.is_file()).unwrap_or(false);
    // A bare ~/.claude folder is not an installed CLI, so it is deliberately not enough.
    if has_creds || util::find_binary(&["claude"]).is_some() {
        Some(info())
    } else {
        None
    }
}

struct OAuth {
    token: String,
    expires_at_ms: i64,
}

fn read_oauth() -> Option<OAuth> {
    let v = util::read_json(&credentials_path()?)?;
    let oauth = v.get("claudeAiOauth")?;
    let token = util::non_empty_str(oauth.get("accessToken"))?;
    let raw = oauth
        .get("expiresAt")
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
        .unwrap_or(0);
    // Normally milliseconds; accept seconds as a courtesy.
    let expires_at_ms = if raw > 0 && raw < 100_000_000_000 {
        raw * 1000
    } else {
        raw
    };
    Some(OAuth {
        token,
        expires_at_ms,
    })
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let Some(oauth) = read_oauth() else {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("وارد Claude Code نشده‌اید؛ در ترمینال «claude» را اجرا کنید و وارد شوید."),
        ));
    };

    if oauth.expires_at_ms > 0 && oauth.expires_at_ms <= util::now_millis() {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("نشست Claude Code منقضی شده؛ «claude» را یک‌بار اجرا کنید تا تازه شود."),
        ));
    }

    let auth = format!("Bearer {}", oauth.token);
    let headers = [("Authorization", auth.as_str()), ("anthropic-beta", OAUTH_BETA)];

    Some(match util::http_get_json(USAGE_URL, &headers) {
        HttpResult::Ok(v) => {
            let windows = parse_response(&v);
            if windows.is_empty() {
                snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("پاسخ Anthropic پنجرهٔ سهمیه‌ای نداشت (شاید طرح Enterprise باشد)."),
                )
            } else {
                snap.finish("ok", "official", windows, None)
            }
        }
        HttpResult::Unauthorized => snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("توکن Claude Code پذیرفته نشد؛ «claude» را اجرا کنید و دوباره وارد شوید."),
        ),
        HttpResult::RateLimited(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Anthropic: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        ),
        HttpResult::Http(0) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Anthropic: پاسخ سرور قابل خواندن نبود."),
        ),
        HttpResult::Http(code) => {
            let note = format!("Anthropic: سرور با کد {code} پاسخ داد.");
            snap.finish("error", "official", vec![], Some(&note))
        }
        HttpResult::Network(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Anthropic: اتصال به سرور برقرار نشد."),
        ),
    })
}

fn label_for(kind: &str) -> (String, Option<i64>) {
    match kind {
        "session" | "five_hour" => ("۵ ساعته".to_string(), Some(FIVE_HOURS_SECS)),
        "seven_day" | "weekly_all" => ("هفتگی".to_string(), Some(SEVEN_DAYS_SECS)),
        "seven_day_opus" | "weekly_opus" => ("هفتگی Opus".to_string(), Some(SEVEN_DAYS_SECS)),
        "weekly_scoped" => ("هفتگی (محدود به مدل)".to_string(), Some(SEVEN_DAYS_SECS)),
        other => {
            let label = other.replace('_', " ");
            let duration = if other.contains("weekly") || other.contains("seven_day") {
                Some(SEVEN_DAYS_SECS)
            } else if other.contains("session") || other.contains("five_hour") {
                Some(FIVE_HOURS_SECS)
            } else {
                None
            };
            (label, duration)
        }
    }
}

fn parse_response(v: &Value) -> Vec<QuotaWindow> {
    let mut out: Vec<QuotaWindow> = Vec::new();

    if let Some(arr) = v.get("limits").and_then(|x| x.as_array()) {
        for l in arr {
            if l.get("is_active").and_then(|x| x.as_bool()) == Some(false) {
                continue;
            }
            let Some(kind) = l.get("kind").and_then(|x| x.as_str()) else {
                continue;
            };
            let Some(pct) = l.get("percent").and_then(|x| x.as_f64()) else {
                continue;
            };
            if !pct.is_finite() {
                continue;
            }
            // A window without a reset time is not shown (same rule as the CLI/Codenotch).
            let Some(resets_at) = l.get("resets_at").and_then(util::parse_ts_value) else {
                continue;
            };
            let (label, duration) = label_for(kind);
            let base = kind.to_string();
            let mut id = base.clone();
            let mut n = 2;
            while out.iter().any(|w| w.id == id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            out.push(
                QuotaWindow::new(&id, &label, Some(pct / 100.0)).reset(Some(resets_at), duration),
            );
        }
    }

    if out.is_empty() {
        for (key, label, duration) in [
            ("five_hour", "۵ ساعته", Some(FIVE_HOURS_SECS)),
            ("seven_day", "هفتگی", Some(SEVEN_DAYS_SECS)),
        ] {
            let Some(obj) = v.get(key) else {
                continue;
            };
            let Some(pct) = obj.get("utilization").and_then(|x| x.as_f64()) else {
                continue;
            };
            if !pct.is_finite() {
                continue;
            }
            let resets_at = obj.get("resets_at").and_then(util::parse_ts_value);
            out.push(QuotaWindow::new(key, label, Some(pct / 100.0)).reset(resets_at, duration));
        }
    }

    // 5-hour first, then weekly windows, then anything unknown.
    out.sort_by_key(|w| {
        if w.id.contains("session") || w.id.contains("five_hour") || w.id == "rolling" {
            0u8
        } else if w.id.contains("weekly") || w.id.contains("seven_day") {
            1u8
        } else {
            2u8
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_limits_array() {
        let v: Value = serde_json::json!({
            "five_hour": {"utilization": 99, "resets_at": "2026-12-25T10:00:00Z"},
            "limits": [
                {"kind": "weekly_all", "percent": 30.0, "resets_at": "2026-12-27T10:00:00Z"},
                {"kind": "session", "percent": 10.0, "resets_at": "2026-12-25T10:00:00Z"},
                {"kind": "weekly_opus", "percent": 5.0, "resets_at": null},
                {"kind": "weekly_scoped", "percent": 7.0, "resets_at": "2026-12-27T10:00:00Z", "is_active": false}
            ]
        });
        let windows = parse_response(&v);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, "session");
        assert!((windows[0].used.unwrap() - 0.10).abs() < 1e-9);
        assert_eq!(windows[1].id, "weekly_all");
        assert!((windows[1].used.unwrap() - 0.30).abs() < 1e-9);
    }

    #[test]
    fn falls_back_to_named_windows_without_reset_time() {
        let v: Value = serde_json::json!({
            "five_hour": {"utilization": 25, "resets_at": null},
            "seven_day": {"utilization": 60, "resets_at": "2026-12-31T00:00:00Z"}
        });
        let windows = parse_response(&v);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, "five_hour");
        assert_eq!(windows[0].resets_at, None);
        assert_eq!(windows[1].id, "seven_day");
        assert!(windows[1].resets_at.is_some());
    }
}
