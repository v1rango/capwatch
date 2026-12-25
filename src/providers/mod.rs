//! Agent adapters. Only agents detected on this machine are returned.

pub mod antigravity;
pub mod autoclaw;
pub mod claude;
pub mod codex;
pub mod deepseek;
pub mod grok;
pub mod opencode;
pub mod zcode;

use crate::model::ProviderSnapshot;

/// Panel display order.
pub const ALL_IDS: [&str; 8] = [
    "antigravity",
    "claude",
    "codex",
    "opencode",
    "deepseek",
    "autoclaw",
    "grok",
    "zcode",
];

fn detect_one(id: &str) -> Option<ProviderSnapshot> {
    match id {
        "antigravity" => antigravity::detect(),
        "claude" => claude::detect(),
        "codex" => codex::detect(),
        "opencode" => opencode::detect(),
        "deepseek" => deepseek::detect(),
        "autoclaw" => autoclaw::detect(),
        "grok" => grok::detect(),
        "zcode" => zcode::detect(),
        _ => None,
    }
}

fn probe_one(id: &str) -> Option<ProviderSnapshot> {
    match id {
        "antigravity" => antigravity::probe(),
        "claude" => claude::probe(),
        "codex" => codex::probe(),
        "opencode" => opencode::probe(),
        "deepseek" => deepseek::probe(),
        "autoclaw" => autoclaw::probe(),
        "grok" => grok::probe(),
        "zcode" => zcode::probe(),
        _ => None,
    }
}

/// Quick, network-free rows for every installed agent (shown while the first probe runs).
pub fn detect_all() -> Vec<ProviderSnapshot> {
    ALL_IDS.iter().filter_map(|id| detect_one(id)).collect()
}

/// Probe every detected agent in parallel; keeps the panel order.
pub fn probe_all() -> Vec<ProviderSnapshot> {
    let detected: Vec<&'static str> = ALL_IDS
        .iter()
        .copied()
        .filter(|id| detect_one(id).is_some())
        .collect();

    let mut results: Vec<(usize, Option<ProviderSnapshot>)> = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = detected
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let id = *id;
                scope.spawn(move || (i, probe_one(id)))
            })
            .collect();
        for handle in handles {
            if let Ok(pair) = handle.join() {
                results.push(pair);
            }
        }
    });

    results.sort_by_key(|(i, _)| *i);
    results.into_iter().filter_map(|(_, snap)| snap).collect()
}
