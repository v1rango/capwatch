//! DeepSeek Harness adapter.
//!
//! DeepSeek Harness itself has no 5-hour or weekly quota windows: usage is billed as prepaid
//! API credit. When `DEEPSEEK_API_KEY` is set we read the official balance endpoint and show it
//! honestly as a balance (no invented percentage). Without a key the row explains that there is
//! no 5h/weekly quota to show.

use crate::model::{ProviderSnapshot, QuotaWindow};
use crate::util::{self, HttpResult};
use serde_json::Value;

const BALANCE_URL: &str = "https://api.deepseek.com/user/balance";

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading(
        "deepseek",
        "DeepSeek Harness",
        "DS",
        "#4d6bfe",
        "اعتبار API دیپ‌سیک",
    )
}

pub fn detect() -> Option<ProviderSnapshot> {
    let dir = util::home()
        .map(|h| h.join(".dsh").is_dir())
        .unwrap_or(false);
    if dir || util::find_binary(&["dsh"]).is_some() {
        Some(info())
    } else {
        None
    }
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let key = std::env::var("DEEPSEEK_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let Some(key) = key else {
        return Some(snap.finish(
            "unavailable",
            "none",
            vec![],
            Some("DeepSeek Harness سهمیهٔ ۵ساعته/هفتگی ندارد؛ برای نمایش اعتبار، DEEPSEEK_API_KEY را تنظیم کنید."),
        ));
    };

    let auth = format!("Bearer {key}");
    Some(match util::http_get_json(BALANCE_URL, &[("Authorization", &auth)]) {
        HttpResult::Ok(v) => {
            let windows = balance_windows(&v);
            if windows.is_empty() {
                snap.finish(
                    "unavailable",
                    "official",
                    vec![],
                    Some("پاسخ DeepSeek موجودی اعتباری نداشت."),
                )
            } else {
                snap.finish(
                    "ok",
                    "official",
                    windows,
                    Some("DeepSeek Harness پنجرهٔ ۵ساعته/هفتگی ندارد؛ فقط موجودی اعتبار API نمایش داده می‌شود."),
                )
            }
        }
        HttpResult::Unauthorized => snap.finish(
            "needs_auth",
            "none",
            vec![],
            Some("کلید DEEPSEEK_API_KEY پذیرفته نشد."),
        ),
        HttpResult::RateLimited(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("DeepSeek: محدودیت نرخ درخواست؛ کمی بعد دوباره تلاش می‌شود."),
        ),
        HttpResult::Http(0) => snap.finish(
            "error",
            "official",
            vec![],
            Some("DeepSeek: پاسخ سرور قابل خواندن نبود."),
        ),
        HttpResult::Http(code) => {
            let note = format!("DeepSeek: سرور با کد {code} پاسخ داد.");
            snap.finish("error", "official", vec![], Some(&note))
        }
        HttpResult::Network(_) => snap.finish(
            "error",
            "official",
            vec![],
            Some("DeepSeek: اتصال به سرور برقرار نشد."),
        ),
    })
}

fn balance_windows(v: &Value) -> Vec<QuotaWindow> {
    let Some(infos) = v.get("balance_infos").and_then(|x| x.as_array()) else {
        return vec![];
    };
    let mut out = Vec::new();
    for info in infos {
        let currency = util::non_empty_str(info.get("currency")).unwrap_or_else(|| "API".into());
        let Some(total) = util::non_empty_str(info.get("total_balance")) else {
            continue;
        };
        let id = format!("balance-{}", currency.to_ascii_lowercase());
        let note = format!("باقی‌مانده: {total} {currency}");
        out.push(
            QuotaWindow::new(&id, &format!("اعتبار {currency}"), None).note(Some(&note)),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_is_shown_without_inventing_a_percentage() {
        let v: Value = serde_json::json!({
            "is_available": true,
            "balance_infos": [{"currency": "CNY", "total_balance": "110.00"}]
        });
        let windows = balance_windows(&v);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].used, None);
        assert!(windows[0].note.as_deref().unwrap().contains("110.00"));
    }
}
