//! ZCode / GLM Coding Plan (Z.ai) quota adapter.
//!
//! Endpoint: `GET {console}/api/monitor/usage/quota/limit` — the monitor the Z.ai plan page
//! reads. The key is sent raw (no `Bearer`). Key sources:
//!   1. `GLM_API_KEY` environment variable → api.z.ai
//!   2. `~/.zcode/v2/config.json` → enabled `builtin:*-coding-plan` provider with a plaintext
//!      `options.apiKey`; `options.baseURL` decides api.z.ai vs open.bigmodel.cn
//! ZCode's newer `credentials.json` is encrypted at rest (AES-256-GCM); this adapter does not
//! decrypt it, so that case reports `needs_auth` with a hint instead of guessing a key.
//! Reply: `{success, code, data:{limits:[{type, unit, number, percentage, nextResetTime}]}}`.
//! `percentage` is used %. Window identity comes from length: (unit=3, number=5) is the rolling
//! 5-hour session, (unit=6, number=1) the weekly allowance, TIME_LIMIT is the monthly MCP budget.
//! Wire format cross-checked against Codenotch's `glm.rs` (MIT).

use crate::model::{ProviderSnapshot, QuotaWindow, FIVE_HOURS_SECS, SEVEN_DAYS_SECS};
use crate::util::{self, HttpResult};
use serde_json::Value;
use std::path::PathBuf;

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading(
        "zcode",
        "ZCode",
        "ZC",
        "#22d3ee",
        "طرح GLM Coding Plan (Z.ai)",
    )
}

fn config_path() -> Option<PathBuf> {
    util::home().map(|h| h.join(".zcode").join("v2").join("config.json"))
}

pub fn detect() -> Option<ProviderSnapshot> {
    let has_dir = util::home()
        .map(|h| h.join(".zcode").is_dir())
        .unwrap_or(false);
    if has_dir
        || config_path().map(|p| p.is_file()).unwrap_or(false)
        || util::find_binary(&["zcode"]).is_some()
    {
        Some(info())
    } else {
        None
    }
}

struct Credential {
    token: String,
    base: &'static str,
}

/// Accept only known Z.ai / BigModel console hosts; anything else falls back to api.z.ai.
fn console_for_host(raw: &str) -> Option<&'static str> {
    let host_port = raw.split("://").nth(1).unwrap_or(raw).split('/').next()?;
    let host = host_port.split(':').next()?.to_ascii_lowercase();
    let is_zai = host == "api.z.ai" || host.ends_with(".z.ai");
    let is_bigmodel = host == "open.bigmodel.cn" || host.ends_with(".bigmodel.cn");
    if is_bigmodel {
        Some("https://open.bigmodel.cn")
    } else if is_zai {
        Some("https://api.z.ai")
    } else {
        None
    }
}

fn env_credential() -> Option<Credential> {
    let token = std::env::var("GLM_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    Some(Credential {
        token,
        base: "https://api.z.ai",
    })
}

fn zcode_plan_key() -> Option<Credential> {
    let root = util::read_json(&config_path()?)?;
    let providers = root.get("provider")?.as_object()?;
    let mut ids: Vec<&String> = providers.keys().collect();
    ids.sort();
    for id in ids {
        if !id.contains("coding-plan") {
            continue;
        }
        let Some(provider) = providers[id].as_object() else {
            continue;
        };
        if provider.get("enabled").and_then(|x| x.as_bool()) == Some(false) {
            continue;
        }
        let Some(options) = provider.get("options").and_then(|x| x.as_object()) else {
            continue;
        };
        let Some(token) = util::non_empty_str(options.get("apiKey")) else {
            continue;
        };
        let base = options
            .get("baseURL")
            .and_then(|x| x.as_str())
            .and_then(console_for_host)
            .unwrap_or("https://api.z.ai");
        return Some(Credential { token, base });
    }
    None
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let Some(cred) = env_credential().or_else(zcode_plan_key) else {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("کلید Z.ai پیدا نشد؛ GLM_API_KEY را تنظیم کنید یا در ZCode وارد شوید (گواهی رمز‌شدهٔ ZCode خوانده نمی‌شود)."),
        ));
    };

    let url = format!("{}/api/monitor/usage/quota/limit", cred.base);
    Some(match util::http_get_json(&url, &[("Authorization", cred.token.as_str())]) {
        HttpResult::Ok(v) => {
            // Z.ai can ride an error under HTTP 200: {success:false, code:401}.
            let ok_flag = v.get("success").and_then(|x| x.as_bool());
            let code = v.get("code").and_then(|x| x.as_i64()).unwrap_or(0);
            if ok_flag == Some(false) || !(code == 0 || code == 200) {
                let (status, note) = if code == 401 || code == 403 {
                    (
                        "needs_auth",
                        "کلید Z.ai پذیرفته نشد (منقضی شده؟)؛ کلید تازه از کنسول Z.ai بگیرید.".to_string(),
                    )
                } else {
                    (
                        "error",
                        format!("کنسول Z.ai درخواست را رد کرد (کد {}).", util::fa_num(code)),
                    )
                };
                return Some(snap.finish(status, "none", vec![], Some(&note)));
            }
            let windows = windows_from(&v);
            if windows.is_empty() {
                snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("کنسول Z.ai پنجره‌ای برنگرداند (شاید طرح Coding Plan فعال نیست)."),
                )
            } else {
                snap.finish("ok", "official", windows, None)
            }
        }
        HttpResult::Unauthorized => snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("کلید Z.ai پذیرفته نشد؛ کلید تازه از کنسول Z.ai بگیرید."),
        ),
        HttpResult::RateLimited(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Z.ai: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        ),
        HttpResult::Http(0) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Z.ai: پاسخ سرور قابل خواندن نبود."),
        ),
        HttpResult::Http(code) => {
            let note = format!("Z.ai: سرور با کد {code} پاسخ داد.");
            snap.finish("error", "official", vec![], Some(&note))
        }
        HttpResult::Network(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Z.ai: اتصال به سرور برقرار نشد."),
        ),
    })
}

fn windows_from(v: &Value) -> Vec<QuotaWindow> {
    let Some(limits) = v.pointer("/data/limits").and_then(|x| x.as_array()) else {
        return vec![];
    };
    let mut out: Vec<(u8, QuotaWindow)> = Vec::new();
    for l in limits {
        // Without a percentage there is nothing honest to draw.
        let Some(pct) = l.get("percentage").and_then(|x| x.as_f64()).filter(|f| f.is_finite()) else {
            continue;
        };
        let ty = l.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let unit = l.get("unit").and_then(|x| x.as_i64());
        let number = l.get("number").and_then(|x| x.as_i64());
        let resets_at = l.get("nextResetTime").and_then(util::parse_ts_value);

        let (id, label, duration, rank): (String, String, Option<i64>, u8) = if ty == "TIME_LIMIT" {
            ("mcp".into(), "ماهانهٔ MCP".into(), None, 2)
        } else {
            match (unit, number) {
                (Some(3), Some(5)) => (
                    "session".into(),
                    "۵ ساعته".into(),
                    Some(FIVE_HOURS_SECS),
                    0,
                ),
                (Some(6), Some(1)) => ("weekly".into(), "هفتگی".into(), Some(SEVEN_DAYS_SECS), 1),
                (Some(3), Some(n)) => (
                    format!("window-3x{n}"),
                    format!("{} ساعته", util::fa_num(n)),
                    n.max(0).checked_mul(3600),
                    3,
                ),
                (Some(6), Some(n)) => (
                    format!("window-6x{n}"),
                    format!("{} هفته", util::fa_num(n)),
                    n.max(0).checked_mul(7 * 86_400),
                    3,
                ),
                (u, n) => (
                    format!(
                        "window-{}x{}",
                        u.map(|x| x.to_string()).unwrap_or_else(|| "?".into()),
                        n.map(|x| x.to_string()).unwrap_or_else(|| "?".into())
                    ),
                    "پنجرهٔ دیگر".into(),
                    None,
                    4,
                ),
            }
        };

        let window = QuotaWindow::new(&id, &label, Some(pct / 100.0)).reset(resets_at, duration);
        out.push((rank, window));
    }
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, w)| w).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_windows_by_length() {
        let v: Value = serde_json::json!({
            "success": true,
            "code": 200,
            "data": {"limits": [
                {"type": "CREDIT_LIMIT", "unit": 6, "number": 1, "percentage": 22, "nextResetTime": 1791000000000i64},
                {"type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 45, "nextResetTime": 1790585719000i64},
                {"type": "TIME_LIMIT", "percentage": 4},
                {"type": "TOKENS_LIMIT", "unit": 3, "number": 5}
            ]}
        });
        let windows = windows_from(&v);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].id, "session");
        assert_eq!(windows[0].label, "۵ ساعته");
        assert_eq!(windows[0].duration_secs, Some(FIVE_HOURS_SECS));
        assert!((windows[0].used.unwrap() - 0.45).abs() < 1e-9);
        assert_eq!(windows[0].resets_at, Some(1790585719));
        assert_eq!(windows[1].id, "weekly");
        assert_eq!(windows[1].duration_secs, Some(SEVEN_DAYS_SECS));
        assert_eq!(windows[2].id, "mcp");
    }
}
