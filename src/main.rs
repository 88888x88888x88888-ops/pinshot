#![cfg_attr(not(test), windows_subsystem = "windows")]

mod annotations;
mod autostart;
mod browser_url;
mod clipboard;
mod config;
mod editor;
mod glass;
mod i18n;
mod icon;
mod privacy;
mod privacy_prompt;
mod renamer;
mod settings_ui;
mod tray;
mod updater;
mod win32;

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::browser_url::query_browser_url;
use crate::config::{config_file_path, load_config_from};
use crate::privacy::{check_privacy, push_recent_window};
use crate::privacy_prompt::PrivacyPromptState;
use crate::renamer::{is_generic_screenshot_name, is_supported_image, process_screenshot};
use crate::settings_ui::SettingsUiState;
use crate::tray::{now_ms, run_tray_loop, ToastPayload, TrayState, TRAY_WINDOW_CLASS, WM_APP_WAKEUP};
use crate::updater::UpdateState;
use crate::win32::{
    acquire_single_instance, get_active_window, get_active_window_raw, is_shell_chrome_class,
    known_screenshot_dirs, local_now, window_event_notifier, ActiveWindowInfo,
};

struct CliOptions {
    watch_dirs: Vec<PathBuf>,
    dry_run: bool,
    once: bool,
    notify_seconds_override: Option<u32>,
}

fn default_screenshot_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for dir in known_screenshot_dirs() {
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        let base = PathBuf::from(&profile);
        let candidates = [
            base.join("OneDrive").join("Pictures").join("Screenshots"),
            base.join("Pictures").join("Screenshots"),
        ];
        for dir in candidates {
            if dir.is_dir() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        if dirs.is_empty() {
            let fallback = base.join("Pictures").join("Screenshots");
            let _ = fs::create_dir_all(&fallback);
            dirs.push(fallback);
        }
    }
    dirs
}

fn parse_args() -> CliOptions {
    let mut args = env::args().skip(1);
    let mut watch_dirs = Vec::new();
    let mut dry_run = false;
    let mut once = false;
    let mut notify_seconds_override = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--once" => once = true,
            "--watch" => {
                if let Some(dir) = args.next() {
                    watch_dirs.push(PathBuf::from(dir));
                }
            }
            "--notify-sec" => {
                if let Some(val) = args.next() {
                    if let Ok(sec) = val.parse::<u32>() {
                        notify_seconds_override = Some(sec.min(60));
                    }
                }
            }
            _ => {}
        }
    }

    if watch_dirs.is_empty() {
        watch_dirs = default_screenshot_dirs();
    }

    CliOptions {
        watch_dirs,
        dry_run,
        once,
        notify_seconds_override,
    }
}

fn is_transient_capture_window(proc_name: &str, class_name: &str) -> bool {
    if is_shell_chrome_class(class_name) {
        return true;
    }
    let lower = proc_name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "screenclippinghost"
            | "snippingtool"
            | "shellexperiencehost"
            | "searchhost"
            | "pinshot"
            | "startmenuexperiencehost"
            | "lockapp"
    )
}

fn seed_existing_files(dir: &Path, seen: &mut HashSet<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                seen.insert(path);
            }
        }
    }
}

fn scan_directory(
    dir: &Path,
    dry_run: bool,
    seen: &mut HashSet<PathBuf>,
    last_good_window: &ActiveWindowInfo,
    tray_state: Option<&TrayState>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_supported_image(&path) || seen.contains(&path) {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => continue,
        };
        if !is_generic_screenshot_name(name) {
            continue;
        }

        // Snapshot active/pre-snip window and claim file capture timestamp IMMEDIATELY
        // before sleeping for OS file flush, preventing focus-switch bypass & clipboard race.
        let (hwnd, cls, mut current_win) = get_active_window_raw();
        let info = if is_transient_capture_window(&current_win.process_name, &cls) {
            last_good_window.clone()
        } else {
            current_win.browser_url = query_browser_url(hwnd, &current_win.process_name);
            current_win
        };
        if let Some(state) = tray_state {
            state.last_file_capture_ms.store(now_ms(), Ordering::Relaxed);
        }

        if !dry_run {
            thread::sleep(Duration::from_millis(300));
        }

        // Check privacy exclusions before renaming / moving
        if let Some(state) = tray_state {
            let priv_cfg = state.privacy.lock().unwrap().clone();
            if let Some(matched) = check_privacy(&priv_cfg, &info) {
                seen.insert(path.clone());
                state.last_file_capture_ms.store(now_ms(), Ordering::Relaxed);
                if !dry_run {
                    state.handle_private_capture(matched, Some(path));
                }
                continue;
            }
        }

        let (out_dir, folder_rules, template) = if let Some(s) = tray_state {
            (
                s.output_dir.lock().unwrap().clone(),
                s.folder_rules.lock().unwrap().clone(),
                s.filename_template.lock().unwrap().clone(),
            )
        } else {
            (None, Vec::new(), crate::renamer::DEFAULT_FILENAME_TEMPLATE.to_string())
        };

        if let Ok(Some(target)) = process_screenshot(
            &path,
            out_dir.as_deref(),
            &folder_rules,
            &template,
            &info,
            local_now(),
            dry_run,
        ) {
            seen.insert(path);
            seen.insert(target.clone());
            if let Some(state) = tray_state {
                state.last_file_capture_ms.store(now_ms(), Ordering::Relaxed);
                state.notify_screenshot(target);
            }
        }
    }
}

fn main() {
    let opts = parse_args();
    if opts.watch_dirs.is_empty() {
        return;
    }

    let mut cfg = config_file_path()
        .map(|p| load_config_from(&p))
        .unwrap_or_default();
    if let Some(sec) = opts.notify_seconds_override {
        cfg.notify_seconds = sec;
    }

    if opts.once {
        let mut seen = HashSet::new();
        let info = get_active_window();
        for dir in &opts.watch_dirs {
            scan_directory(dir, opts.dry_run, &mut seen, &info, None);
        }
        return;
    }

    let _instance_guard = match acquire_single_instance(TRAY_WINDOW_CLASS, WM_APP_WAKEUP) {
        Some(h) => h,
        None => return,
    };

    let lang = cfg.effective_lang();
    // Do NOT invoke UIA COM on the main UI thread (keeps UI thread STA for SHBrowseForFolderW).
    let (_, _, initial_win) = get_active_window_raw();
    let mut initial_recent = Vec::new();
    push_recent_window(&mut initial_recent, &initial_win);

    let state = Arc::new(TrayState {
        paused: AtomicBool::new(false),
        notify_seconds: AtomicU32::new(cfg.notify_seconds),
        auto_open_editor: AtomicBool::new(cfg.auto_open_editor),
        overwrite_original: AtomicBool::new(cfg.overwrite_original),
        default_stroke: AtomicU8::new(cfg.default_stroke.min(2)),
        default_watch_dir: opts.watch_dirs[0].clone(),
        output_dir: Mutex::new(cfg.output_dir),
        filename_template: Mutex::new(cfg.filename_template),
        privacy: Mutex::new(cfg.privacy),
        folder_rules: Mutex::new(cfg.folder_rules),
        recent_windows: Mutex::new(initial_recent),
        config_save_lock: Mutex::new(()),
        lang: Mutex::new(lang),
        last_good_window: Mutex::new(initial_win.clone()),
        last_file_capture_ms: AtomicU64::new(0),
        self_clipboard_seq: AtomicU32::new(0),
        last_handled_clip_seq: AtomicU32::new(0),
        last_screenshot: Mutex::new(None),
        toast_payload: Mutex::new(ToastPayload {
            title: "PinShot".to_string(),
            body: String::new(),
            image_path: None,
            thumb_rgba: None,
            show_edit_btn: false,
            show_folder_btn: false,
            is_privacy_toast: false,
        }),
        toast_hover: Mutex::new(0),
        toast_hwnd: Mutex::new(0),
        settings_hwnd: Mutex::new(0),
        settings_ui: Mutex::new(SettingsUiState::default()),
        privacy_prompt_hwnd: Mutex::new(0),
        privacy_prompt: Mutex::new(PrivacyPromptState::default()),
        main_hwnd: Mutex::new(0),
        tray_icon: Mutex::new(0),
        taskbar_created_msg: AtomicU32::new(0),
        update_state: Mutex::new(UpdateState::Idle),
        last_update_check_ts: AtomicU64::new(cfg.last_update_check_ts),
    });

    state.spawn_weekly_update_checker();

    let watcher_state = Arc::clone(&state);
    let watch_dirs = opts.watch_dirs;
    let dry_run = opts.dry_run;
    let notifier = window_event_notifier();

    thread::spawn(move || {
        let mut seen = HashSet::new();
        for dir in &watch_dirs {
            seed_existing_files(dir, &mut seen);
        }
        let mut last_good_window = initial_win;
        let mut last_uia_key: (isize, String) = (0, String::new());
        let mut last_uia_refresh = Instant::now() - Duration::from_secs(10);
        let mut cached_url: Option<String> = last_good_window.browser_url.clone();
        let mut last_scan = Instant::now();
        let mut observed_seq: u64 = 0;

        loop {
            let (hwnd, cls, mut active) = get_active_window_raw();
            if !is_transient_capture_window(&active.process_name, &cls)
                && !active.window_title.is_empty()
            {
                let key = (hwnd as isize, active.window_title.clone());
                let spa_refresh_due = crate::browser_url::is_browser_process(&active.process_name)
                    && last_uia_refresh.elapsed() >= Duration::from_millis(2200);
                if key != last_uia_key || spa_refresh_due {
                    cached_url = query_browser_url(hwnd, &active.process_name);
                    last_uia_key = key;
                    last_uia_refresh = Instant::now();
                }
                active.browser_url = cached_url.clone();

                if active != last_good_window {
                    last_good_window = active.clone();
                    if let Ok(mut guard) = watcher_state.last_good_window.lock() {
                        *guard = active.clone();
                    }
                    if let Ok(mut hist) = watcher_state.recent_windows.lock() {
                        push_recent_window(&mut hist, &active);
                    }
                }
            }

            if last_scan.elapsed() >= Duration::from_millis(350) {
                last_scan = Instant::now();
                if !watcher_state.paused.load(Ordering::Relaxed) {
                    for dir in &watch_dirs {
                        scan_directory(
                            dir,
                            dry_run,
                            &mut seen,
                            &last_good_window,
                            Some(&watcher_state),
                        );
                    }
                }
            }

            // Wake immediately on SetWinEventHook (0ms) or after 350ms for directory polling
            let (lock, cvar) = &*notifier;
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if *guard == observed_seq {
                let (after, _) = cvar
                    .wait_timeout(guard, Duration::from_millis(350))
                    .unwrap_or_else(|e| e.into_inner());
                observed_seq = *after;
            } else {
                observed_seq = *guard;
            }
        }
    });

    run_tray_loop(state);
}
