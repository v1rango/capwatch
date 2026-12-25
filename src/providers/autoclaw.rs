//! AutoClaw adapter (detection + honest "no quota window" state).
//!
//! Phase-0 probing on a machine with AutoClaw 2.0.3 installed found no 5-hour or weekly quota
//! anywhere in the app, its runtime database or its config: AutoClaw only exposes zwork wallet
//! credits (encrypted, authenticated endpoints). Until such a source is verified, the row is
//! shown for installed copies with an explanation instead of an invented number.

use crate::model::ProviderSnapshot;
use crate::util;
use std::path::{Path, PathBuf};

fn info() -> ProviderSnapshot {
    ProviderSnapshot::loading("autoclaw", "AutoClaw", "AC", "#f97316", "اعتبار کیف پول zwork")
}

fn search_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut push = |p: Option<PathBuf>| {
        if let Some(p) = p {
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
    };
    push(dirs::config_dir());
    push(dirs::data_dir());
    push(dirs::data_local_dir());
    push(util::home().map(|h| h.join(".config")));
    roots
}

fn dir_has_autoclaw(root: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(root) else {
        return false;
    };
    rd.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.contains("autoclaw") || name == "zwork"
    })
}

fn appimage_present() -> bool {
    let Some(home) = util::home() else {
        return false;
    };
    let apps = home.join("Applications");
    let Ok(rd) = std::fs::read_dir(&apps) else {
        return false;
    };
    rd.flatten()
        .any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("autoclaw"))
}

#[cfg(target_os = "macos")]
fn macos_app_present() -> bool {
    Path::new("/Applications")
        .read_dir()
        .map(|rd| {
            rd.flatten()
                .any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("autoclaw"))
        })
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn macos_app_present() -> bool {
    false
}

pub fn detect() -> Option<ProviderSnapshot> {
    let installed = util::find_binary(&["autoclaw", "AutoClaw"]).is_some()
        || search_roots().iter().any(|r| dir_has_autoclaw(r))
        || appimage_present()
        || macos_app_present();
    installed.then(info)
}

pub fn probe() -> Option<ProviderSnapshot> {
    let snap = detect()?;
    Some(snap.finish(
        "unavailable",
        "none",
        vec![],
        Some("در AutoClaw سهمیهٔ ۵ساعته/هفتگی پیدا نشد؛ فقط اعتبار کیف پول zwork وجود دارد."),
    ))
}
