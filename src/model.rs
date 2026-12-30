//! Shared data model between the Rust probes and the web UI.
//!
//! Fidelity labels follow the Codenotch model (MIT, https://github.com/vinzdg/codenotch):
//! - `official`: read from the provider's own usage endpoint / CLI
//! - `derived`: computed from an official signal but not a quota percentage itself
//! - `local`: read from local session/transcript data
//! - `none`: no quota data available for this agent
//!
//! A provider is never shown with an invented percentage: windows are omitted or `used`
//! stays `None` when the source cannot state it.
//!
//! Human text is stored in Persian (`label`, `note`, `tagline`, `statusNote`) together with an
//! English twin (`*En`) produced by `i18n::en`, so the UI can switch language without another
//! round trip to the providers.

use crate::i18n;
use crate::util;
use serde::{Deserialize, Serialize};

pub const FIVE_HOURS_SECS: i64 = 5 * 3600;
pub const SEVEN_DAYS_SECS: i64 = 7 * 86_400;

/// One quota window (e.g. the 5-hour rolling window or the weekly allowance).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub id: String,
    /// Human label in Persian (fa-IR).
    pub label: String,
    /// English rendering of `label`.
    #[serde(default)]
    pub label_en: Option<String>,
    /// Optional model family / section caption, e.g. "Gemini Models".
    #[serde(default)]
    pub group: Option<String>,
    /// Fraction already used, clamped to 0.0..=1.0. `None` when the source only reports a balance.
    pub used: Option<f64>,
    /// Unix seconds when the window resets; `None` when unknown.
    #[serde(default)]
    pub resets_at: Option<i64>,
    /// Window length in seconds when known.
    #[serde(default)]
    pub duration_secs: Option<i64>,
    /// Extra human text for this window (e.g. credit balance), Persian.
    #[serde(default)]
    pub note: Option<String>,
    /// English rendering of `note`.
    #[serde(default)]
    pub note_en: Option<String>,
}

impl QuotaWindow {
    pub fn new(id: &str, label: &str, used: Option<f64>) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            label_en: None,
            group: None,
            used: used.map(|u| {
                if u.is_finite() {
                    u.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }),
            resets_at: None,
            duration_secs: None,
            note: None,
            note_en: None,
        }
    }

    pub fn group(mut self, group: Option<&str>) -> Self {
        self.group = group.map(|g| g.trim().to_string()).filter(|g| !g.is_empty());
        self
    }

    pub fn reset(mut self, resets_at: Option<i64>, duration_secs: Option<i64>) -> Self {
        // A reset time in the distant past (e.g. the Unix epoch on an untouched lane) is noise,
        // not a real reset. Keep only plausible timestamps.
        self.resets_at = resets_at.filter(|t| *t > 86_400);
        self.duration_secs = duration_secs.filter(|d| *d > 0);
        self
    }

    #[allow(dead_code)]
    pub fn note(mut self, note: Option<&str>) -> Self {
        self.note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        self
    }
}

/// Everything the UI needs to draw one row (one installed agent).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub id: String,
    pub name: String,
    /// 2-letter Persian/Latin monogram shown on the avatar tile.
    pub monogram: String,
    /// Accent colour (hex) for the avatar tile.
    pub color: String,
    /// One-line subtitle under the agent name (Persian).
    pub tagline: String,
    /// English rendering of `tagline`.
    #[serde(default)]
    pub tagline_en: Option<String>,
    /// ok | stale | needs_auth | unavailable | error | loading
    pub status: String,
    /// Persian explanation shown when there is no usable reading (or as a footnote).
    #[serde(default)]
    pub status_note: Option<String>,
    /// English rendering of `statusNote`.
    #[serde(default)]
    pub status_note_en: Option<String>,
    /// official | derived | local | none
    pub fidelity: String,
    pub windows: Vec<QuotaWindow>,
    /// Unix seconds of the last probe attempt.
    pub updated_at: i64,
}

impl ProviderSnapshot {
    /// A placeholder row shown while the first probe is still running.
    pub fn loading(id: &str, name: &str, monogram: &str, color: &str, tagline: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            monogram: monogram.to_string(),
            color: color.to_string(),
            tagline: tagline.to_string(),
            tagline_en: Some(i18n::en(tagline)),
            status: "loading".to_string(),
            status_note: None,
            status_note_en: None,
            fidelity: "none".to_string(),
            windows: Vec::new(),
            updated_at: util::now_secs(),
        }
    }

    /// Finalise a row after a probe attempt. Persian stays in the base fields; English twins are
    /// filled here so every adapter gets them for free.
    pub fn finish(
        mut self,
        status: &str,
        fidelity: &str,
        mut windows: Vec<QuotaWindow>,
        note: Option<&str>,
    ) -> Self {
        self.status = status.to_string();
        self.fidelity = fidelity.to_string();
        for w in &mut windows {
            w.label_en = Some(i18n::en(&w.label));
            w.note_en = w.note.as_deref().map(i18n::en);
        }
        self.windows = windows;
        self.status_note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        self.status_note_en = self.status_note.as_deref().map(i18n::en);
        self.updated_at = util::now_secs();
        self
    }

    pub fn with_tagline(mut self, tagline: &str) -> Self {
        if !tagline.trim().is_empty() {
            self.tagline = tagline.trim().to_string();
            self.tagline_en = Some(i18n::en(&self.tagline));
        }
        self
    }
}

/// User preferences persisted in `settings.json` under the app config directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// dark | light | system
    pub theme: String,
    /// fa | en | ru | tr | ja | zh
    pub lang: String,
    /// Show the overall status pilot light on the collapsed pill.
    pub indicator: bool,
    /// Include rows for installed agents that expose no quota windows.
    pub show_no_quota: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            lang: "fa".to_string(),
            indicator: true,
            show_no_quota: true,
        }
    }
}

impl Settings {
    /// Clamp unknown values (e.g. from a hand-edited or older settings file) to safe defaults.
    pub fn normalized(mut self) -> Self {
        if !matches!(self.theme.as_str(), "dark" | "light" | "system") {
            self.theme = "dark".to_string();
        }
        if !matches!(self.lang.as_str(), "fa" | "en" | "ru" | "tr" | "ja" | "zh") {
            self.lang = "fa".to_string();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_normalise() {
        let s: Settings = serde_json::from_str(r#"{"lang":"en"}"#).unwrap();
        assert_eq!(s.lang, "en");
        assert_eq!(s.theme, "dark");
        assert!(s.indicator);
        assert!(s.show_no_quota);

        let bad = Settings { theme: "neon".into(), lang: "xx".into(), ..Settings::default() }.normalized();
        assert_eq!(bad.theme, "dark");
        assert_eq!(bad.lang, "fa");

        let json = serde_json::to_string(&Settings { lang: "en".into(), ..Settings::default() }).unwrap();
        assert!(json.contains("\"lang\":\"en\""));
        assert!(json.contains("\"showNoQuota\":true"));
    }

    #[test]
    fn finish_fills_english_twins() {
        let snap = ProviderSnapshot::loading("t", "Test", "TT", "#fff", "سهمیهٔ Codex");
        assert_eq!(snap.tagline_en.as_deref(), Some("Codex quota"));
        let snap = snap.finish(
            "ok",
            "official",
            vec![QuotaWindow::new("five_hour", "۵ ساعته", Some(0.25))],
            Some("برای Codex وارد نشده‌اید؛ «codex» را اجرا و وارد شوید."),
        );
        assert_eq!(snap.windows[0].label_en.as_deref(), Some("5-hour"));
        assert_eq!(
            snap.status_note_en.as_deref(),
            Some("You are not signed in to Codex; run “codex” and sign in.")
        );
        // The Persian originals stay untouched for the fa UI.
        assert_eq!(snap.windows[0].label, "۵ ساعته");
        assert_eq!(snap.tagline, "سهمیهٔ Codex");
    }
}
