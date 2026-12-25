//! QuotaBar — a tiny corner bar that expands to show the 5-hour and weekly quotas of the
//! coding agents installed on this machine.
//!
//! Local-only: credentials are read (never written, never logged, never sent anywhere except
//! the provider's own usage endpoint) and the UI is served from the embedded `ui/` folder.
//! `quotabar --probe` prints the JSON snapshot without starting the GUI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;
mod providers;
mod util;

use model::ProviderSnapshot;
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

struct AppState {
    snapshot: Mutex<Vec<ProviderSnapshot>>,
    expanded: Mutex<bool>,
    refreshing: Mutex<bool>,
    /// Bumped on every placement so a stale "move after resize" worker can bail out.
    place_gen: AtomicU64,
}

fn get_expanded(state: tauri::State<'_, AppState>) -> bool {
    *state.expanded.lock().unwrap_or_else(|e| e.into_inner())
}

/// Diagnostics only when `QUOTABAR_DEBUG=1` is set (never prints credentials or snapshot data).
fn dbg(msg: impl AsRef<str>) {
    if std::env::var_os("QUOTABAR_DEBUG").is_some() {
        eprintln!("[quotabar] {}", msg.as_ref());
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
    let ms = monitor.size();
    let mp = monitor.position();
    // Anchor margin (visual gap 12 px = anchor margin 4 px + transparent padding 8 px).
    let anchor = ((EDGE_GAP - PAD).max(0.0) * scale).round() as i32;
    // Keep the bar above a bottom Windows taskbar (the monitor API exposes no work area).
    let taskbar_clearance = if cfg!(target_os = "windows") {
        (56.0 * scale).round() as i32
    } else {
        0
    };
    let x = mp.x + ms.width as i32 - w as i32 - anchor;
    let y = mp.y + ms.height as i32 - h as i32 - anchor - taskbar_clearance;

    // Move only once the resize has actually landed. On X11 the resize and the move are
    // separate WM requests; moving a still-large window to the corner makes the WM clamp the
    // position to the OLD size, leaving the collapsed pill stranded mid-screen.
    let win = win.clone();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            if handle.state::<AppState>().place_gen.load(Ordering::SeqCst) != gen {
                return; // superseded by a newer placement
            }
            let now = win.outer_size().unwrap_or(PhysicalSize::new(0, 0));
            let fitted = now.width == w && now.height == h;
            if fitted || Instant::now() >= deadline {
                // The WM may still clamp the first move to the frame it had while the window
                // was growing off-screen; check where we landed and retry briefly if it drifted.
                for attempt in 0..5 {
                    if handle.state::<AppState>().place_gen.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    let _ = win.set_position(PhysicalPosition::new(x, y));
                    std::thread::sleep(Duration::from_millis(40));
                    let landed = win.outer_position().unwrap_or(PhysicalPosition::new(i32::MIN, i32::MIN));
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

    let snapshots = providers::probe_all();

    *state
        .snapshot
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = snapshots.clone();
    *state.refreshing.lock().unwrap_or_else(|e| e.into_inner()) = false;
    let _ = app.emit("snapshot", snapshots);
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

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "باز / بسته کردن نوار", true, None::<&str>)?;
    let refresh_item = MenuItem::with_id(app, "refresh", "به‌روزرسانی سهمیه‌ها", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "خروج", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&toggle, &refresh_item, &separator, &quit_item])?;

    let icon = Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    TrayIconBuilder::with_id("quotabar-tray")
        .icon(icon)
        .tooltip("QuotaBar")
        .menu(&menu)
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
        if std::env::var_os("DISPLAY").is_some() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    let initial = providers::detect_all();

    tauri::Builder::default()
        .manage(AppState {
            snapshot: Mutex::new(initial),
            expanded: Mutex::new(false),
            refreshing: Mutex::new(false),
            place_gen: AtomicU64::new(0),
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_expanded,
            refresh,
            quit
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            setup_tray(&handle)?;

            if let Some(win) = app.get_webview_window("main") {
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
        .expect("QuotaBar failed to start");
}
