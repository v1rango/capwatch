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

use crate::util;
use serde::{Deserialize, Serialize};

pub const FIVE_HOURS_SECS: i64 = 5 * 3600;
pub const SEVEN_DAYS_SECS: i64 = 7 * 86_400;

/// One quota window (e.g. the 5-hour rolling window or the weekly allowance).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub id: String,
    /// Human label already localised (fa-IR).
    pub label: String,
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
    /// Extra human text for this window (e.g. credit balance).
    #[serde(default)]
    pub note: Option<String>,
}

impl QuotaWindow {
    pub fn new(id: &str, label: &str, used: Option<f64>) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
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
    /// One-line subtitle under the agent name.
    pub tagline: String,
    /// ok | stale | needs_auth | unavailable | error | loading
    pub status: String,
    /// Persian explanation shown when there is no usable reading (or as a footnote).
    #[serde(default)]
    pub status_note: Option<String>,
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
            status: "loading".to_string(),
            status_note: None,
            fidelity: "none".to_string(),
            windows: Vec::new(),
            updated_at: util::now_secs(),
        }
    }

    /// Finalise a row after a probe attempt.
    pub fn finish(
        mut self,
        status: &str,
        fidelity: &str,
        windows: Vec<QuotaWindow>,
        note: Option<&str>,
    ) -> Self {
        self.status = status.to_string();
        self.fidelity = fidelity.to_string();
        self.windows = windows;
        self.status_note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        self.updated_at = util::now_secs();
        self
    }

    pub fn with_tagline(mut self, tagline: &str) -> Self {
        if !tagline.trim().is_empty() {
            self.tagline = tagline.trim().to_string();
        }
        self
    }
}

