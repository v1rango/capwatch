//! Antigravity (Google) quota adapter.
//!
//! Runs the official CLI in print mode and reads its usage table:
//!   agy --sandbox --print-timeout 30s --print /usage
//! Output is tab-separated: `<group> <label> <remaining>% <reset RFC3339>`.
//! The CLI reports what is *remaining*, so `used = 100 - remaining`.
//! Lanes marked `disabled`, and untouched lanes whose reset is the Unix epoch, are skipped.
//! Approach mirrors Codenotch's `agy_cli.rs` (MIT, vinzdg/codenotch).

use crate::model::{ProviderSnapshot, QuotaWindow, FIVE_HOURS_SECS, SEVEN_DAYS_SECS};
use crate::util;
use std::path::PathBuf;
use std::time::Duration;

/// `agy --print-timeout 30s`; give the process room to start and exit on slower machines.
const PROBE_TIMEOUT: Duration = Duration::from_secs(75);

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading(
        "antigravity",
        "Antigravity",
        "AG",
        "#a78bfa",
        "سهمیه از Antigravity CLI",
    )
}

pub fn binary() -> Option<PathBuf> {
    util::find_binary(&["agy"])
}

fn data_dir_exists() -> bool {
    util::home()
        .map(|h| h.join(".gemini").join("antigravity-cli").is_dir())
        .unwrap_or(false)
}

pub fn detect() -> Option<ProviderSnapshot> {
    if binary().is_some() || data_dir_exists() {
        Some(info())
    } else {
        None
    }
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    let Some(bin) = binary() else {
        return Some(snap.finish(
            "error",
            "none",
            vec![],
            Some("CLI «agy» پیدا نشد؛ Antigravity CLI را نصب کنید."),
        ));
    };

    let args = ["--sandbox", "--print-timeout", "30s", "--print", "/usage"];
    let res = match util::run_with_timeout(&bin, &args, PROBE_TIMEOUT, Some(&std::env::temp_dir())) {
        Ok(r) => r,
        Err(e) => {
            return Some(snap.finish(
                "error",
                "none",
                vec![],
                Some(&format!("اجرای agy ناموفق بود: {e}")),
            ))
        }
    };

    if res.timed_out {
        return Some(snap.finish(
            "error",
            "official",
            vec![],
            Some("agy در زمان مقرر پاسخ نداد."),
        ));
    }

    if !res.ok {
        let hay = format!("{} {}", res.stdout, res.stderr).to_ascii_lowercase();
        let auth_hint = [
            "login",
            "sign in",
            "sign-in",
            "not logged",
            "unauthenticated",
            "authentication",
            "oauth",
            "consent",
        ]
        .iter()
        .any(|k| hay.contains(k));
        let (status, note) = if auth_hint {
            (
                "needs_auth",
                "برای Antigravity وارد حساب Google نشده‌اید؛ یک‌بار «agy» را اجرا و وارد شوید.".to_string(),
            )
        } else {
            (
                "error",
                format!(
                    "agy با خطا خارج شد (کد {}).",
                    res.status
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "نامشخص".into())
                ),
            )
        };
        return Some(snap.finish(status, "none", vec![], Some(&note)));
    }

    let windows = parse_usage(&res.stdout);
    if windows.is_empty() {
        return Some(snap.finish(
            "unavailable",
            "official",
            vec![],
            Some("agy هیچ پنجرهٔ سهمیه‌ای برنگرداند."),
        ));
    }

    let group = windows.iter().find_map(|w| w.group.clone());
    let mut out = snap.finish("ok", "official", windows, None);
    if let Some(g) = group {
        out = out.with_tagline(&g);
    }
    Some(out)
}

/// Parse the tab-separated `/usage` table into windows ordered by group, then 5-hour → weekly.
fn parse_usage(text: &str) -> Vec<QuotaWindow> {
    struct Row {
        group_order: usize,
        rank: u8,
        window: QuotaWindow,
    }

    let mut rows: Vec<Row> = Vec::new();
    let mut groups: Vec<String> = Vec::new();

    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').map(|c| c.trim()).collect();
        if cols.len() < 2 {
            continue;
        }
        let Some(pct_idx) = cols.iter().position(|c| c.ends_with('%')) else {
            continue;
        };
        if pct_idx == 0 {
            continue;
        }
        let pct_remaining = match cols[pct_idx].trim_end_matches('%').trim().parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => continue,
        };
        let label_raw = cols[pct_idx - 1];
        let lower = label_raw.to_ascii_lowercase();
        // A lane that is disabled has no percentage (or prints "disabled" beside it).
        if label_raw.is_empty()
            || lower.contains("disabled")
            || lower.trim() == "limit remaining"
            || lower.trim() == "remaining"
        {
            continue;
        }

        // With 4 columns the layout is: group, label, percent, reset. With 3: label, percent, reset.
        let group = if pct_idx >= 2 {
            Some(cols[0]).filter(|g| !g.is_empty())
        } else {
            None
        };
        let reset_raw = cols.get(pct_idx + 1).copied().unwrap_or("");
        let resets_at = util::parse_rfc3339(reset_raw);

        let (base_id, label, duration, rank) =
            if lower.contains("five hour")
                || lower.contains("5 hour")
                || lower.contains("5-hour")
                || lower.contains("session")
            {
                ("five_hour", "۵ ساعته".to_string(), Some(FIVE_HOURS_SECS), 0u8)
            } else if lower.contains("weekly") || lower.contains("week") {
                ("weekly", "هفتگی".to_string(), Some(SEVEN_DAYS_SECS), 1u8)
            } else if lower.contains("monthly") || lower.contains("month") {
                ("monthly", "ماهانه".to_string(), None, 2u8)
            } else {
                let clean = label_raw
                    .replace("Limit Remaining", "")
                    .replace("Remaining", "");
                let clean = clean.trim().trim_end_matches(" limit").trim().to_string();
                (
                    "other",
                    if clean.is_empty() {
                        label_raw.to_string()
                    } else {
                        clean
                    },
                    None,
                    3u8,
                )
            };

        let group_key = group.unwrap_or("").to_string();
        let group_order = match groups.iter().position(|g| *g == group_key) {
            Some(pos) => pos,
            None => {
                groups.push(group_key);
                groups.len() - 1
            }
        };

        let mut window =
            QuotaWindow::new(base_id, &label, Some((100.0 - pct_remaining) / 100.0))
                .group(group)
                .reset(resets_at, duration);

        if base_id == "other" {
            window.id = format!("other-{}", rows.len());
        }
        // Unique ids across groups (e.g. two model families each with a 5-hour lane).
        let base = window.id.clone();
        let mut unique = base.clone();
        let mut n = 2;
        while rows.iter().any(|r| r.window.id == unique) {
            unique = format!("{base}-{n}");
            n += 1;
        }
        window.id = unique;

        rows.push(Row {
            group_order,
            rank,
            window,
        });
    }

    rows.sort_by_key(|r| (r.group_order, r.rank));
    rows.into_iter().map(|r| r.window).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Gemini Models\tWeekly Limit Remaining\t83%\t2026-12-27T10:35:33Z\n\
Gemini Models\tFive Hour Limit Remaining\t100%\t2026-12-25T04:52:35Z\n";

    #[test]
    fn parses_live_layout_and_orders_five_hour_first() {
        let windows = parse_usage(SAMPLE);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].id, "five_hour");
        assert_eq!(windows[0].group.as_deref(), Some("Gemini Models"));
        assert_eq!(windows[0].used, Some(0.0));
        assert_eq!(windows[0].resets_at, util::parse_rfc3339("2026-12-25T04:52:35Z"));
        assert_eq!(windows[0].duration_secs, Some(FIVE_HOURS_SECS));
        assert_eq!(windows[1].id, "weekly");
        assert!((windows[1].used.unwrap() - 0.17).abs() < 1e-9);
        assert_eq!(windows[1].duration_secs, Some(SEVEN_DAYS_SECS));
    }

    #[test]
    fn skips_disabled_and_untouched_lanes() {
        let text = "Gemini Models\tClaude Limit Remaining\tdisabled\t\n\
Gemini Models\tWeekly Limit Remaining\t100%\t1970-01-01T00:00:00Z\n";
        let windows = parse_usage(text);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].resets_at, None);
    }

    #[test]
    fn handles_three_columns_without_group() {
        let windows = parse_usage("Five Hour Limit Remaining\t40%\t2026-12-25T10:00:00Z\n");
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].group, None);
        assert!((windows[0].used.unwrap() - 0.60).abs() < 1e-9);
    }
}
