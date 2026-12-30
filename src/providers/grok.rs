//! Grok Build quota adapter.
//!
//! Borrows the xAI session the Grok CLI writes to `~/.grok/auth.json` (object keyed by
//! `<issuer>::<client_id>`, each entry with `key`, `expires_at`, `email`) and asks the same
//! billing endpoint the CLI's `/usage` asks:
//!   GET https://cli-chat-proxy.grok.com/v1/billing?format=credits
//!   Authorization: Bearer <key>; X-XAI-Token-Auth: xai-grok-cli
//! Reply: `config.currentPeriod {type,start,end}`, `creditUsagePercent`,
//! `productUsage[{product,usagePercent}]`, `billingPeriodEnd`.
//! Only sessions minted by xAI itself are used (`https://auth.x.ai::…`); other IdP entries are
//! skipped so a third party's token is never sent to Grok's public proxy. Read-only; the CLI
//! renews its own ~6h token. Wire format cross-checked against Codenotch's `grok.rs` (MIT).

use crate::model::{ProviderSnapshot, QuotaWindow};
use crate::util::{self, HttpResult};
use serde_json::Value;
use std::path::PathBuf;

const BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const TRUSTED_ISSUER: &str = "https://auth.x.ai";

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading("grok", "Grok Build", "GR", "#e5e7eb", "سهمیهٔ Grok Build")
}

fn auth_path() -> Option<PathBuf> {
    util::home().map(|h| h.join(".grok").join("auth.json"))
}

pub fn detect() -> Option<ProviderSnapshot> {
    let has_dir = util::home()
        .map(|h| h.join(".grok").is_dir())
        .unwrap_or(false);
    let has_auth = auth_path().map(|p| p.is_file()).unwrap_or(false);
    if has_dir || has_auth || util::find_binary(&["grok"]).is_some() {
        Some(info())
    } else {
        None
    }
}

struct GrokSession {
    token: String,
    expired: bool,
}

/// Prefer a still-valid session minted by xAI itself; otherwise fall back to the first one.
/// The issuer part before `::` is compared whole so `auth.x.ai.example.com` never passes.
fn pick_session(root: &Value, now: i64) -> Option<GrokSession> {
    let map = root.as_object()?;
    let mut fallback: Option<GrokSession> = None;
    for (key, entry) in map {
        let key_issuer_ok = key.split("::").next() == Some(TRUSTED_ISSUER);
        let oidc_ok = match entry.get("oidc_issuer").and_then(|x| x.as_str()) {
            Some(v) => v == TRUSTED_ISSUER,
            None => true,
        };
        if !key_issuer_ok || !oidc_ok {
            continue;
        }
        let Some(token) = util::non_empty_str(entry.get("key")) else {
            continue;
        };
        let expires_at = entry
            .get("expires_at")
            .and_then(util::parse_ts_value);
        let expired = expires_at.map(|e| e <= now).unwrap_or(false);
        if !expired {
            return Some(GrokSession { token, expired: false });
        }
        if fallback.is_none() {
            fallback = Some(GrokSession { token, expired: true });
        }
    }
    fallback
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let Some(root) = auth_path().and_then(|p| util::read_json(&p)) else {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("نشست Grok CLI پیدا نشد؛ «grok» را اجرا و وارد شوید."),
        ));
    };
    let Some(session) = pick_session(&root, util::now_secs()) else {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("در auth.json نشست xAI معتبری نبود؛ «grok» را دوباره وارد کنید."),
        ));
    };
    if session.expired {
        return Some(snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("نشست Grok منقضی شده (توکن حدوداً ۶ساعته است)؛ «grok» را یک‌بار اجرا کنید تا تازه شود."),
        ));
    }

    let auth = format!("Bearer {}", session.token);
    let headers = [
        ("Authorization", auth.as_str()),
        ("X-XAI-Token-Auth", "xai-grok-cli"),
    ];
    Some(match util::http_get_json(BILLING_URL, &headers) {
        HttpResult::Ok(v) => {
            let windows = parse_credits(&v);
            if windows.is_empty() {
                snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("حساب Grok سهمیهٔ متریک‌دار ندارد."),
                )
            } else {
                snap.finish("ok", "official", windows, None)
            }
        }
        HttpResult::Unauthorized => snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("نشست Grok پذیرفته نشد؛ «grok» را یک‌بار اجرا کنید تا توکن تازه شود."),
        ),
        HttpResult::RateLimited(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Grok: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        ),
        HttpResult::Http(0) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Grok: پاسخ سرور قابل خواندن نبود."),
        ),
        HttpResult::Http(code) => {
            let note = format!("Grok: سرور با کد {code} پاسخ داد.");
            snap.finish("error", "official", vec![], Some(&note))
        }
        HttpResult::Network(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("Grok: اتصال به سرور برقرار نشد."),
        ),
    })
}

fn humanize_product(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in raw.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower {
            out.push(' ');
        }
        out.push(ch);
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    let out = out.trim().to_string();
    if out.is_empty() {
        "Grok".to_string()
    } else {
        out
    }
}

fn parse_credits(v: &Value) -> Vec<QuotaWindow> {
    let Some(config) = v.get("config") else {
        return vec![];
    };
    let current = config.get("currentPeriod").filter(|x| x.is_object());
    let current_end = current.and_then(|p| p.get("end")).and_then(util::parse_ts_value);
    let resets_at = current_end.or_else(|| {
        config
            .get("billingPeriodEnd")
            .and_then(util::parse_ts_value)
    });
    let start = if current_end.is_some() {
        current.and_then(|p| p.get("start")).and_then(util::parse_ts_value)
    } else {
        config
            .get("billingPeriodStart")
            .and_then(util::parse_ts_value)
    };
    let duration = match (start, resets_at) {
        (Some(s), Some(e)) if e > s && e - s <= 90 * 86_400 => Some(e - s),
        _ => None,
    };
    let weekly = current
        .and_then(|p| p.get("type"))
        .and_then(|x| x.as_str())
        .map(|t| t.to_ascii_uppercase().contains("WEEKLY"))
        .unwrap_or(false);
    let products = config.get("productUsage").and_then(|x| x.as_array());
    let headline = products
        .and_then(|p| p.first())
        .and_then(|p| p.get("product"))
        .and_then(|x| x.as_str())
        .map(humanize_product);

    let mut out: Vec<QuotaWindow> = Vec::new();
    if let Some(pct) = config
        .get("creditUsagePercent")
        .and_then(|x| x.as_f64())
        .filter(|f| f.is_finite())
    {
        let label = match (&headline, weekly) {
            (Some(h), true) => format!("هفتگی {h}"),
            (Some(h), false) => h.clone(),
            (None, true) => "هفتگی".to_string(),
            (None, false) => "Grok Build".to_string(),
        };
        out.push(QuotaWindow::new("credits", &label, Some(pct / 100.0)).reset(resets_at, duration));
    } else if let Some(products) = products {
        for product in products {
            let Some(pct) = product
                .get("usagePercent")
                .and_then(|x| x.as_f64())
                .filter(|f| f.is_finite())
            else {
                continue;
            };
            let label = product
                .get("product")
                .and_then(|x| x.as_str())
                .map(humanize_product)
                .unwrap_or_else(|| "Grok".to_string());
            let id = if out.is_empty() {
                "credits".to_string()
            } else {
                format!("product-{}", out.len())
            };
            out.push(QuotaWindow::new(&id, &label, Some(pct / 100.0)).reset(resets_at, duration));
        }
    }

    // A fresh weekly pool may omit percentages until usage lands; Grok's own /usage shows 0%.
    if out.is_empty() && weekly {
        out.push(QuotaWindow::new("credits", "هفتگی", Some(0.0)).reset(resets_at, duration));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_weekly_credits_payload() {
        let v: Value = serde_json::json!({
            "config": {
                "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "start": "2026-12-22T00:00:00Z", "end": "2026-12-29T00:00:00Z"},
                "creditUsagePercent": 8.0,
                "productUsage": [{"product": "GrokBuild", "usagePercent": 8.0}]
            }
        });
        let windows = parse_credits(&v);
        assert_eq!(windows.len(), 1);
        assert!((windows[0].used.unwrap() - 0.08).abs() < 1e-9);
        assert!(windows[0].label.contains("Grok Build"));
        assert_eq!(windows[0].resets_at, util::parse_rfc3339("2026-12-29T00:00:00Z"));
    }

    #[test]
    fn only_trusts_xai_issuer() {
        let root = serde_json::json!({
            "https://auth.x.ai.evil.example::c1": {"key": "bad"},
            "https://auth.x.ai::c2": {"key": "good", "expires_at": "2026-12-25T20:00:00Z"}
        });
        let now = util::parse_rfc3339("2026-12-25T10:00:00Z").unwrap();
        let s = pick_session(&root, now).unwrap();
        assert_eq!(s.token, "good");
        assert!(!s.expired);
    }

    #[test]
    fn fresh_weekly_pool_shows_zero_percent() {
        let v: Value = serde_json::json!({
            "config": {"currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2026-12-29T00:00:00Z"}}
        });
        let windows = parse_credits(&v);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].used, Some(0.0));
    }
}
