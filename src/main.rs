//! CapWatch — a tiny corner bar that expands to show the 5-hour and weekly quotas of the
//! coding agents installed on this machine.
//!
//! Local-only: credentials are read (never written, never logged, never sent anywhere except
//! the provider's own usage endpoint) and the UI is served from the embedded `ui/` folder.
//! `capwatch --probe` prints the JSON snapshot without starting the GUI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod model;
mod providers;
mod util;

use model::{ProviderSnapshot, Settings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

// Window geometry is in CSS (logical) pixels. Each window carries an 8 px transparent border
// around the visible card so the drop shadow is not clipped by the window bounds.
const PAD: f64 = 8.0;
const PILL_W: f64 = 84.0;
const PILL_H: f64 = 48.0;
const PANEL_W: f64 = 360.0;
const PANEL_MIN_H: f64 = 160.0;
const PANEL_MAX_H: f64 = 640.0;
const PANEL_DEFAULT_H: f64 = 420.0;
const EDGE_GAP: f64 = 12.0;
const REFRESH_EVERY: Duration = Duration::from_secs(300);
/// Must match `identifier` in `tauri.conf.json` (settings live in `<config dir>/<APP_ID>/`).
const APP_ID: &str = "ir.capwatch.desktop";
const TRAY_ID: &str = "capwatch-tray";

struct AppState {
    snapshot: Mutex<Vec<ProviderSnapshot>>,
    settings: Mutex<Settings>,
    expanded: Mutex<bool>,
    refreshing: Mutex<bool>,
    /// Bumped on every placement so a stale "move after resize" worker can bail out.
    place_gen: AtomicU64,
}

fn get_expanded(state: tauri::State<'_, AppState>) -> bool {
    *state.expanded.lock().unwrap_or_else(|e| e.into_inner())
}

/// Diagnostics only when `CAPWATCH_DEBUG=1` is set (never prints credentials or snapshot data).
fn dbg(msg: impl AsRef<str>) {
    if std::env::var_os("CAPWATCH_DEBUG").is_some() {
        eprintln!("[capwatch] {}", msg.as_ref());
    }
}

// ---------------------------------------------------------------------------
// Settings (persisted to <config dir>/<APP_ID>/settings.json)
// ---------------------------------------------------------------------------

fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP_ID).join("settings.json"))
}

fn load_settings_from(path: &std::path::Path) -> Settings {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => settings.normalized(),
            Err(e) => {
                dbg(format!("settings.json could not be parsed ({e}); using defaults"));
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

/// Write the settings file atomically (temp file + rename; Windows cannot rename over an
/// existing file, so fall back to removing the old one first).
fn save_settings_to(path: &std::path::Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), nonce));
    std::fs::write(&tmp, json)?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

fn load_settings() -> Settings {
    match settings_path() {
        Some(path) => load_settings_from(&path),
        None => Settings::default(),
    }
}

fn save_settings(settings: &Settings) -> std::io::Result<()> {
    match settings_path() {
        Some(path) => save_settings_to(&path, settings),
        None => Ok(()),
    }
}

/// Resize and anchor the window to the bottom-right corner of the current monitor.
fn place(win: &WebviewWindow, content_w: f64, content_h: f64) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let w = ((content_w + PAD * 2.0) * scale).round().max(1.0) as u32;
    let h = ((content_h + PAD * 2.0) * scale).round().max(1.0) as u32;
    let handle = win.app_handle().clone();
    let gen = handle.state::<AppState>().place_gen.fetch_add(1, Ordering::SeqCst) + 1;
    dbg(format!(
        "place({content_w}x{content_h}): scale={scale} want={w}x{h} before={:?}",
        win.outer_size()
    ));
    let set = win.set_size(PhysicalSize::new(w, h));
    dbg(format!("  set_size({w}x{h}) -> {set:?}"));

    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        dbg("  no monitor found");
        return;
    };
    let work = monitor.work_area();
    let ms = work.size;
    let mp = work.position;
    // Anchor margin (visual gap 12 px = anchor margin 4 px + transparent padding 8 px).
    let anchor = ((EDGE_GAP - PAD).max(0.0) * scale).round() as i32;
    let max_x = mp.x + ms.width as i32 - w as i32 - anchor;
    let max_y = mp.y + ms.height as i32 - h as i32 - anchor;
    let x = max_x.max(mp.x);
    let y = max_y.max(mp.y);

    // Move only once the resize has actually landed, dispatching window calls on the main thread
    // (safe on macOS AppKit, Linux GTK, and Windows).
    let win = win.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            if handle.state::<AppState>().place_gen.load(Ordering::SeqCst) != gen {
                return;
            }
            let w_chk = win.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = handle.run_on_main_thread(move || {
                let _ = tx.send(w_chk.outer_size().unwrap_or(PhysicalSize::new(0, 0)));
            });
            let now = rx.recv_timeout(Duration::from_millis(120)).unwrap_or(PhysicalSize::new(0, 0));
            let fitted = now.width == w && now.height == h;
            if fitted || Instant::now() >= deadline {
                for attempt in 0..5 {
                    if handle.state::<AppState>().place_gen.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    let w_move = win.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = w_move.set_position(PhysicalPosition::new(x, y));
                    });
                    std::thread::sleep(Duration::from_millis(40));
                    let w_pos = win.clone();
                    let (ptx, prx) = std::sync::mpsc::channel();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = ptx.send(w_pos.outer_position().unwrap_or(PhysicalPosition::new(i32::MIN, i32::MIN)));
                    });
                    let landed = prx
                        .recv_timeout(Duration::from_millis(120))
                        .unwrap_or(PhysicalPosition::new(i32::MIN, i32::MIN));
                    if (landed.x - x).abs() <= 2 && (landed.y - y).abs() <= 2 {
                        dbg(format!(
                            "  moved to ({x},{y}) after size {}x{} (fitted={fitted}, try={})",
                            now.width, now.height, attempt + 1
                        ));
                        return;
                    }
                }
                dbg(format!("  move to ({x},{y}) did not stick"));
                return;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    });
}

fn apply_expanded(app: &AppHandle, expanded: bool, panel_height: Option<f64>, notify_ui: bool) {
    let state = app.state::<AppState>();
    *state.expanded.lock().unwrap_or_else(|e| e.into_inner()) = expanded;

    if let Some(win) = app.get_webview_window("main") {
        if expanded {
            let h = panel_height
                .filter(|v| v.is_finite())
                .unwrap_or(PANEL_DEFAULT_H)
                .clamp(PANEL_MIN_H, PANEL_MAX_H);
            place(&win, PANEL_W, h);
        } else {
            place(&win, PILL_W, PILL_H);
        }
    }
    if notify_ui {
        let _ = app.emit("expanded-changed", expanded);
    }
}

struct RefreshingGuard<'a>(&'a AppHandle);
impl Drop for RefreshingGuard<'_> {
    fn drop(&mut self) {
        let state = self.0.state::<AppState>();
        *state.refreshing.lock().unwrap_or_else(|e| e.into_inner()) = false;
    }
}

/// Probe all installed agents once. Emits `snapshot` to the UI when done.
fn refresh_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut busy = state.refreshing.lock().unwrap_or_else(|e| e.into_inner());
        if *busy {
            return;
        }
        *busy = true;
    }
    let _guard = RefreshingGuard(app);

    dbg("refresh start");
    let snapshots = providers::probe_all();
    dbg(format!(
        "refresh done: {}",
        snapshots
            .iter()
            .map(|s| format!("{}={}/{}", s.id, s.status, s.windows.len()))
            .collect::<Vec<_>>()
            .join(", ")
    ));

    *state
        .snapshot
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = snapshots.clone();
    let emit_res = app.emit("snapshot", snapshots);
    dbg(format!("snapshot emitted: {emit_res:?}"));
}

// ---------------------------------------------------------------------------
// Commands exposed to the UI
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, AppState>) -> Vec<ProviderSnapshot> {
    state
        .snapshot
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
fn set_expanded(app: AppHandle, expanded: bool, panel_height: Option<f64>) {
    // Called by the UI which already switched its own layout: do not echo an event back.
    apply_expanded(&app, expanded, panel_height, false);
}

#[tauri::command]
fn refresh(app: AppHandle) {
    std::thread::spawn(move || refresh_now(&app));
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn get_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state
        .settings
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Persist the new preferences and keep the tray menu in the selected language.
/// Returns the normalised settings so the UI always reflects what was stored.
#[tauri::command]
fn set_settings(app: AppHandle, settings: Settings) -> Settings {
    let settings = settings.normalized();
    let state = app.state::<AppState>();
    let previous_lang = {
        let mut current = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        let prev = current.lang.clone();
        *current = settings.clone();
        prev
    };
    if let Err(e) = save_settings(&settings) {
        dbg(format!("could not save settings: {e}"));
    }
    if previous_lang != settings.lang {
        if let Err(e) = update_tray_menu(&app, &settings.lang) {
            dbg(format!("could not rebuild tray menu: {e}"));
        }
    }
    settings
}

fn tray_labels(lang: &str) -> (&'static str, &'static str, &'static str) {
    match lang {
        "en" => ("Show / hide bar", "Refresh quotas", "Quit"),
        "ru" => ("Показать / скрыть панель", "Обновить квоты", "Выход"),
        "tr" => ("Çubuğu göster / gizle", "Kotaları yenile", "Çıkış"),
        "ja" => ("バーを表示 / 非表示", "クォータを更新", "終了"),
        "zh" => ("显示 / 隐藏栏", "刷新额度", "退出"),
        _ => ("باز / بسته کردن نوار", "به‌روزرسانی سهمیه‌ها", "خروج"),
    }
}

fn build_tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (toggle_label, refresh_label, quit_label) = tray_labels(lang);
    let toggle = MenuItem::with_id(app, "toggle", toggle_label, true, None::<&str>)?;
    let refresh_item = MenuItem::with_id(app, "refresh", refresh_label, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&toggle, &refresh_item, &separator, &quit_item])
}

fn update_tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let menu = build_tray_menu(app, lang)?;
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

fn setup_tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let menu = build_tray_menu(app, lang)?;
    let icon = Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("CapWatch")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => {
                let expanded = !get_expanded(app.state::<AppState>());
                apply_expanded(app, expanded, None, true);
            }
            "refresh" => {
                let handle = app.clone();
                std::thread::spawn(move || refresh_now(&handle));
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let expanded = !get_expanded(app.state::<AppState>());
                apply_expanded(app, expanded, None, true);
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    // Headless self-check: print the JSON snapshot and exit (no GUI, no GTK init).
    if std::env::args().any(|a| a == "--probe") {
        let snapshots = providers::probe_all();
        match serde_json::to_string_pretty(&snapshots) {
            Ok(json) => println!("{json}"),
            Err(e) => eprintln!("could not serialise snapshot: {e}"),
        }
        return;
    }

    // Wayland does not let a client position its own windows. When an X display is available,
    // run as an X11 client under XWayland (same approach as Codenotch's Linux port).
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("DISPLAY").is_some() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    let initial = providers::detect_all();
    let initial_settings = load_settings();

    tauri::Builder::default()
        .manage(AppState {
            snapshot: Mutex::new(initial),
            settings: Mutex::new(initial_settings),
            expanded: Mutex::new(false),
            refreshing: Mutex::new(false),
            place_gen: AtomicU64::new(0),
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_version,
            get_settings,
            set_settings,
            set_expanded,
            refresh,
            quit
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let lang = handle
                .state::<AppState>()
                .settings
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .lang
                .clone();
            setup_tray(&handle, &lang)?;

            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_visible_on_all_workspaces(true);
                let _ = win.set_always_on_top(true);
                let _ = win.show();
                // On Linux/GTK the window is realised lazily: a resize requested before `show()`
                // is ignored, so apply the corner placement once the surface actually exists.
                let settle = win.clone();
                std::thread::spawn(move || {
                    for delay in [80u64, 400] {
                        std::thread::sleep(Duration::from_millis(delay));
                        let w = settle.clone();
                        let handle = settle.app_handle().clone();
                        let _ = handle.run_on_main_thread(move || {
                            let state = w.app_handle().state::<AppState>();
                            if !*state.expanded.lock().unwrap_or_else(|e| e.into_inner()) {
                                place(&w, PILL_W, PILL_H);
                            }
                        });
                    }
                });
            }

            // First probe shortly after the window is ready.
            let first = handle.clone();
            std::thread::spawn(move || refresh_now(&first));

            // Periodic refresh every 5 minutes.
            let periodic = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(REFRESH_EVERY);
                refresh_now(&periodic);
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("CapWatch failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capwatch-tests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn settings_file_roundtrip() {
        let path = temp_file("roundtrip/settings.json");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());

        // Missing file → defaults.
        assert_eq!(load_settings_from(&path), Settings::default());

        let custom = Settings {
            theme: "light".into(),
            lang: "en".into(),
            indicator: false,
            show_no_quota: false,
        };
        save_settings_to(&path, &custom).unwrap();
        assert_eq!(load_settings_from(&path), custom);
        // No temp file left behind.
        assert!(!path.with_extension("json.tmp").exists());

        // Saving again replaces the previous file cleanly.
        let second = Settings { theme: "system".into(), ..custom.clone() };
        save_settings_to(&path, &second).unwrap();
        assert_eq!(load_settings_from(&path), second);
    }

    #[test]
    fn corrupt_or_unknown_settings_fall_back_safely() {
        let path = temp_file("corrupt/settings.json");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();

        std::fs::write(&path, "not json at all {").unwrap();
        assert_eq!(load_settings_from(&path), Settings::default());

        std::fs::write(&path, r#"{"theme":"neon","lang":"de","indicator":false}"#).unwrap();
        let loaded = load_settings_from(&path);
        assert_eq!(loaded.theme, "dark");
        assert_eq!(loaded.lang, "fa");
        assert!(!loaded.indicator);
        assert!(loaded.show_no_quota);
    }

    #[test]
    fn app_id_matches_tauri_config_identifier() {
        // The settings folder is derived from APP_ID; keep it in sync with tauri.conf.json.
        let conf = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"),
        )
        .unwrap();
        let conf: serde_json::Value = serde_json::from_str(&conf).unwrap();
        assert_eq!(conf["identifier"].as_str(), Some(APP_ID));
        assert_eq!(conf["productName"].as_str(), Some("CapWatch"));
    }
}
