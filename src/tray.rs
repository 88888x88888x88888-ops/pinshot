//! Native Win32 system tray icon, Frosted Translucent Glass preview toast,
//! clean context menu, and lifecycle coordination with the 2-pane Settings window.

#![cfg(windows)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::clipboard::{clipboard_has_image, clipboard_sequence_number, read_image_from_clipboard};
use crate::config::{config_file_path, save_config_to, AppConfig};
use crate::editor::{open_editor_async, EditorOutcome};
use crate::glass::{
    apply_frosted_backdrop, Canvas32, Rect, RgbaCol, TextAlign, UiIcon, ACCENT_DOT, GLASS_BASE,
    GLASS_DIVIDER, GLASS_PILL_BG, GLASS_PILL_HOVER, GLASS_RIM, SEG_ACTIVE_BG, SEG_ACTIVE_INK,
    TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TITLE,
};
use crate::i18n::{strings, Lang};
use crate::icon::create_tray_icon;
use crate::privacy::{check_privacy, FolderRule, PrivacyConfig, PrivacyMatch, RecentWindowEntry};
use crate::privacy_prompt::{
    category_label, open_privacy_prompt, register_privacy_prompt_class, PrivacyPromptState,
};
use crate::renamer::{build_target_rel_path, pick_output_base_dir, resolve_target_path};
use crate::settings_ui::{open_or_focus_settings, register_settings_class, SettingsTab, SettingsUiState};
use crate::updater::{
    check_latest_release, current_version, download_and_spawn_replace, has_wired_ethernet,
    should_run_weekly_check, unix_now_secs, UpdateState,
};
use crate::win32::{
    install_window_event_hooks, load_arrow_cursor, load_hand_cursor, local_now, open_shell_target,
    register_taskbar_created_msg, to_wide, ActiveWindowInfo,
};

pub const TRAY_WINDOW_CLASS: &str = "PinShotTrayWindowClass";
pub const WM_APP_TRAY: u32 = 0x8000 + 1;
pub const WM_APP_NOTIFY: u32 = 0x8000 + 2;
pub const WM_APP_WAKEUP: u32 = 0x8000 + 3;
pub const WM_APP_OPEN_EDITOR: u32 = 0x8000 + 4;
pub const WM_APP_SETTINGS_REFRESH: u32 = 0x8000 + 5;
pub const WM_APP_PRIVACY_PROMPT: u32 = 0x8000 + 6;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_MOUSELEAVE: u32 = 0x02A3;

const IDM_SETTINGS: usize = 1000;
const IDM_EDIT_LAST: usize = 1001;
const IDM_OPEN_FOLDER: usize = 1002;
const IDM_TOGGLE_PAUSE: usize = 1003;
const IDM_ABOUT: usize = 1004;
const IDM_EXIT: usize = 1005;

const TOAST_TIMER_ID: usize = 1;
const TOAST_W: i32 = 432;
const TOAST_H: i32 = 114;

const NIM_ADD: u32 = 0x0000_0000;
const NIM_MODIFY: u32 = 0x0000_0001;
const NIM_DELETE: u32 = 0x0000_0002;
const NIF_MESSAGE: u32 = 0x0000_0001;
const NIF_ICON: u32 = 0x0000_0002;
const NIF_TIP: u32 = 0x0000_0004;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_HIDE: i32 = 0;

const MF_STRING: u32 = 0x0000_0000;
const MF_GRAYED: u32 = 0x0000_0001;
const MF_SEPARATOR: u32 = 0x0000_0800;
const TPM_RIGHTALIGN: u32 = 0x0008;
const TPM_BOTTOMALIGN: u32 = 0x0020;

const SPI_GETWORKAREA: u32 = 0x0030;

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hicon = *mut c_void;
type Hmenu = *mut c_void;
type Hdc = *mut c_void;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    h_wnd: Hwnd,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: Hicon,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
}

#[repr(C)]
struct PaintStruct {
    hdc: Hdc,
    f_erase: i32,
    rc_paint: Rect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct TrackMouseEvent {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: Hwnd,
    dw_hover_time: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: Hwnd,
        h_menu: Hmenu,
        h_instance: Hinstance,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
    fn GetMessageW(lp_msg: *mut Msg, h_wnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(lp_msg: *const Msg) -> i32;
    fn DispatchMessageW(lp_msg: *const Msg) -> isize;
    fn PostQuitMessage(n_exit_code: i32);
    fn PostMessageW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
    fn DestroyWindow(h_wnd: Hwnd) -> i32;
    fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
    fn InvalidateRect(h_wnd: Hwnd, lp_rect: *const Rect, b_erase: i32) -> i32;
    fn SetTimer(h_wnd: Hwnd, id: usize, elapse: u32, func: *const c_void) -> usize;
    fn KillTimer(h_wnd: Hwnd, id: usize) -> i32;
    fn CreatePopupMenu() -> Hmenu;
    fn AppendMenuW(h_menu: Hmenu, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> i32;
    fn DestroyMenu(h_menu: Hmenu) -> i32;
    fn TrackPopupMenu(
        h_menu: Hmenu,
        u_flags: u32,
        x: i32,
        y: i32,
        n_reserved: i32,
        h_wnd: Hwnd,
        prc_rect: *const Rect,
    ) -> i32;
    fn GetCursorPos(lp_point: *mut Point) -> i32;
    fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
    fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut c_void, f_win_ini: u32) -> i32;
    fn BeginPaint(h_wnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(h_wnd: Hwnd, lp_paint: *const PaintStruct) -> i32;
    fn DestroyIcon(h_icon: Hicon) -> i32;
    fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
    fn SetWindowPos(
        h_wnd: Hwnd,
        h_wnd_insert_after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn TrackMouseEvent(lp_event_track: *mut TrackMouseEvent) -> i32;
    fn SetCursor(h_cursor: *mut c_void) -> *mut c_void;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
}

#[derive(Clone)]
pub struct ToastPayload {
    pub title: String,
    pub body: String,
    pub image_path: Option<PathBuf>,
    pub thumb_rgba: Option<(i32, i32, Vec<u8>)>,
    pub show_edit_btn: bool,
    pub show_folder_btn: bool,
    pub is_privacy_toast: bool,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Removes an auto-saved Windows Snipping Tool file with short retries in case Snipping Tool still holds a lock.
pub fn remove_file_with_retry(path: &std::path::Path) -> bool {
    for _ in 0..5 {
        if !path.exists() {
            return true;
        }
        if std::fs::remove_file(path).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(140));
    }
    !path.exists()
}

pub struct TrayState {
    pub paused: AtomicBool,
    pub notify_seconds: AtomicU32,
    pub auto_open_editor: AtomicBool,
    pub overwrite_original: AtomicBool,
    pub default_stroke: AtomicU8,
    pub default_watch_dir: PathBuf,
    pub output_dir: Mutex<Option<PathBuf>>,
    pub filename_template: Mutex<String>,
    pub privacy: Mutex<PrivacyConfig>,
    pub folder_rules: Mutex<Vec<FolderRule>>,
    pub recent_windows: Mutex<Vec<RecentWindowEntry>>,
    pub config_save_lock: Mutex<()>,
    pub lang: Mutex<Lang>,
    pub last_good_window: Mutex<ActiveWindowInfo>,
    pub last_file_capture_ms: AtomicU64,
    pub self_clipboard_seq: AtomicU32,
    pub last_handled_clip_seq: AtomicU32,
    pub last_screenshot: Mutex<Option<PathBuf>>,
    pub toast_payload: Mutex<ToastPayload>,
    pub toast_hover: Mutex<u8>, // 0 = none, 1 = edit, 2 = folder, 3 = close
    pub toast_hwnd: Mutex<isize>,
    pub settings_hwnd: Mutex<isize>,
    pub settings_ui: Mutex<SettingsUiState>,
    pub privacy_prompt_hwnd: Mutex<isize>,
    pub privacy_prompt: Mutex<PrivacyPromptState>,
    pub main_hwnd: Mutex<isize>,
    pub tray_icon: Mutex<isize>,
    pub taskbar_created_msg: AtomicU32,
    pub update_state: Mutex<UpdateState>,
    pub last_update_check_ts: AtomicU64,
}

impl TrayState {
    pub fn current_lang(&self) -> Lang {
        *self.lang.lock().unwrap()
    }

    pub fn effective_output_dir(&self) -> PathBuf {
        self.output_dir
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| self.default_watch_dir.clone())
    }

    pub fn save_current_config(&self) {
        let _guard = self.config_save_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cfg_path) = config_file_path() {
            let cfg = AppConfig {
                notify_seconds: self.notify_seconds.load(Ordering::Relaxed),
                auto_open_editor: self.auto_open_editor.load(Ordering::Relaxed),
                output_dir: self.output_dir.lock().unwrap().clone(),
                lang: Some(self.current_lang()),
                default_stroke: self.default_stroke.load(Ordering::Relaxed).min(2),
                last_update_check_ts: self.last_update_check_ts.load(Ordering::Relaxed),
                filename_template: self.filename_template.lock().unwrap().clone(),
                overwrite_original: self.overwrite_original.load(Ordering::Relaxed),
                privacy: self.privacy.lock().unwrap().clone(),
                folder_rules: self.folder_rules.lock().unwrap().clone(),
            };
            save_config_to(&cfg_path, &cfg);
        }
    }

    pub fn refresh_settings_window(&self) {
        let hwnd = *self.settings_hwnd.lock().unwrap() as Hwnd;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SETTINGS_REFRESH, 0, 0);
            }
        }
    }

    pub fn set_lang(&self, next: Lang) {
        *self.lang.lock().unwrap() = next;
        self.save_current_config();
        let main_hwnd = *self.main_hwnd.lock().unwrap() as Hwnd;
        let icon = *self.tray_icon.lock().unwrap() as Hicon;
        if !main_hwnd.is_null() && !icon.is_null() {
            unsafe {
                register_tray_icon(main_hwnd, icon, next, true);
            }
        }
        self.refresh_settings_window();
    }

    pub fn open_last_editor(self: &Arc<Self>) {
        let last = self.last_screenshot.lock().unwrap().clone();
        if let Some(path) = last {
            launch_editor_for_path(Arc::clone(self), path);
        }
    }

    pub fn trigger_update_check(self: &Arc<Self>) {
        let current = self.update_state.lock().unwrap().clone();
        match current {
            UpdateState::Available { download_url, .. } => {
                thread::spawn(move || {
                    if download_and_spawn_replace(&download_url).is_ok() {
                        std::process::exit(0);
                    }
                });
            }
            UpdateState::Checking => {}
            _ => {
                *self.update_state.lock().unwrap() = UpdateState::Checking;
                self.refresh_settings_window();
                let st_bg = Arc::clone(self);
                thread::spawn(move || {
                    let res = check_latest_release();
                    st_bg.last_update_check_ts.store(unix_now_secs(), Ordering::Relaxed);
                    st_bg.save_current_config();
                    let s = strings(st_bg.current_lang());
                    match &res {
                        UpdateState::UpToDate => {
                            st_bg.notify_info(
                                "PinShot",
                                &format!("{} (v{})", s.upd_uptodate, current_version()),
                                None,
                            );
                        }
                        UpdateState::Available { version, .. } => {
                            st_bg.notify_info(
                                "PinShot",
                                &format!("{} v{version}", s.btn_install_update),
                                None,
                            );
                        }
                        UpdateState::Error => {
                            st_bg.notify_info("PinShot", s.upd_error, None);
                        }
                        _ => {}
                    }
                    *st_bg.update_state.lock().unwrap() = res;
                    st_bg.refresh_settings_window();
                });
            }
        }
    }

    pub fn spawn_weekly_update_checker(self: &Arc<Self>) {
        let st = Arc::clone(self);
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_secs(20));
            loop {
                let last = st.last_update_check_ts.load(Ordering::Relaxed);
                let now = unix_now_secs();
                if should_run_weekly_check(last, now) && has_wired_ethernet() {
                    let cur = st.update_state.lock().unwrap().clone();
                    if !matches!(cur, UpdateState::Checking) {
                        let res = check_latest_release();
                        st.last_update_check_ts.store(now, Ordering::Relaxed);
                        st.save_current_config();
                        if let UpdateState::Available { version, .. } = &res {
                            let s = strings(st.current_lang());
                            st.notify_info(
                                "PinShot",
                                &format!("{} v{version}", s.btn_install_update),
                                None,
                            );
                        }
                        if !matches!(res, UpdateState::Error) {
                            *st.update_state.lock().unwrap() = res;
                            st.refresh_settings_window();
                        }
                    }
                }
                thread::sleep(std::time::Duration::from_secs(6 * 3600));
            }
        });
    }

    pub fn notify_screenshot(&self, path: PathBuf) {
        *self.last_screenshot.lock().unwrap() = Some(path.clone());
        self.refresh_settings_window();

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        if self.auto_open_editor.load(Ordering::Relaxed) {
            if let Ok(hwnd_val) = self.main_hwnd.lock() {
                let hwnd = *hwnd_val as Hwnd;
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, WM_APP_OPEN_EDITOR, 0, 0);
                    }
                }
            }
            return;
        }

        let thumb = load_thumbnail_rgba(&path, 160, 140);
        let s = strings(self.current_lang());
        *self.toast_payload.lock().unwrap() = ToastPayload {
            title: s.toast_saved_title.to_string(),
            body: file_name,
            image_path: Some(path),
            thumb_rgba: thumb,
            show_edit_btn: true,
            show_folder_btn: true,
            is_privacy_toast: false,
        };
        self.post_notify();
    }

    pub fn notify_info(&self, title: &str, body: &str, image_path: Option<PathBuf>) {
        let thumb = image_path
            .as_deref()
            .and_then(|p| load_thumbnail_rgba(p, 160, 140));
        *self.toast_payload.lock().unwrap() = ToastPayload {
            title: title.to_string(),
            body: body.to_string(),
            image_path,
            thumb_rgba: thumb,
            show_edit_btn: false,
            show_folder_btn: true,
            is_privacy_toast: false,
        };
        self.post_notify();
    }

    pub fn notify_privacy_skipped(&self, matched: &PrivacyMatch, deleted_os_file: bool) {
        let lang = self.current_lang();
        let s = strings(lang);
        let cat = category_label(lang, matched.category);
        let base_body = if deleted_os_file {
            s.toast_private_deleted_body
        } else {
            s.toast_private_body
        };
        *self.toast_payload.lock().unwrap() = ToastPayload {
            title: format!("{} ({})", s.toast_private_title, cat),
            body: format!("{} — {}", matched.trigger, base_body),
            image_path: None,
            thumb_rgba: None,
            show_edit_btn: false,
            show_folder_btn: false,
            is_privacy_toast: true,
        };
        self.post_notify();
    }

    /// Enforces privacy policy on a capture matching an excluded window.
    /// On first encounter (`!policy_decided`), opens the choice modal without clobbering
    /// already-queued OS snip files or in-progress user selections.
    pub fn handle_private_capture(&self, matched: PrivacyMatch, os_snip_path: Option<PathBuf>) {
        let cfg = self.privacy.lock().unwrap().clone();
        if !cfg.policy_decided {
            {
                let mut pr = self.privacy_prompt.lock().unwrap();
                if let Some(p) = os_snip_path {
                    if !pr.pending_os_snip_paths.contains(&p) {
                        pr.pending_os_snip_paths.push(p);
                    }
                }
                if !pr.is_open {
                    pr.matched = Some(matched);
                    pr.selected_delete_os_snip = cfg.delete_os_snip;
                    pr.selected_show_toast = cfg.show_toast;
                } else if pr.matched.is_none() {
                    pr.matched = Some(matched);
                }
            }
            if let Ok(hwnd_val) = self.main_hwnd.lock() {
                let hwnd = *hwnd_val as Hwnd;
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, WM_APP_PRIVACY_PROMPT, 0, 0);
                    }
                }
            }
            return;
        }

        let mut deleted = false;
        if cfg.delete_os_snip {
            if let Some(p) = os_snip_path {
                deleted = remove_file_with_retry(&p);
            }
        }
        if cfg.show_toast {
            self.notify_privacy_skipped(&matched, deleted);
        }
    }

    fn post_notify(&self) {
        if let Ok(hwnd_val) = self.main_hwnd.lock() {
            let hwnd = *hwnd_val as Hwnd;
            if !hwnd.is_null() {
                unsafe {
                    PostMessageW(hwnd, WM_APP_NOTIFY, 0, 0);
                }
            }
        }
    }
}

fn load_thumbnail_rgba(path: &std::path::Path, max_w: u32, max_h: u32) -> Option<(i32, i32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let thumb = img.thumbnail(max_w, max_h).to_rgba8();
    let w = thumb.width() as i32;
    let h = thumb.height() as i32;
    Some((w, h, thumb.into_raw()))
}

unsafe fn enable_per_monitor_dpi_awareness() {
    if SetProcessDpiAwarenessContext(-4) == 0 {
        let _ = SetProcessDPIAware();
    }
}

unsafe fn register_tray_icon(main_hwnd: Hwnd, icon: Hicon, lang: Lang, modify: bool) {
    let mut tip = [0u16; 128];
    let tip_str = to_wide(strings(lang).tray_tip);
    let copy_len = tip_str.len().min(tip.len() - 1);
    tip[..copy_len].copy_from_slice(&tip_str[..copy_len]);

    let nid = NotifyIconDataW {
        cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
        h_wnd: main_hwnd,
        u_id: 1,
        u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        u_callback_message: WM_APP_TRAY,
        h_icon: icon,
        sz_tip: tip,
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_timeout_or_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: 0,
    };
    Shell_NotifyIconW(if modify { NIM_MODIFY } else { NIM_ADD }, &nid);
}

pub unsafe fn get_raw_userdata(hwnd: Hwnd) -> isize {
    GetWindowLongPtrW(hwnd, -21)
}

pub unsafe fn get_state<'a>(hwnd: Hwnd) -> Option<&'a Arc<TrayState>> {
    let ptr = GetWindowLongPtrW(hwnd, -21) as *const Arc<TrayState>;
    if ptr.is_null() {
        None
    } else {
        Some(&*ptr)
    }
}

unsafe fn dpi_scale(hwnd: Hwnd) -> f32 {
    let dpi = GetDpiForWindow(hwnd);
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / 96.0).clamp(1.0, 2.5)
    }
}

fn sc(v: i32, s: f32) -> i32 {
    (v as f32 * s).round() as i32
}

fn toast_edit_btn_rect(s: f32) -> Rect {
    Rect::new(sc(118, s), sc(70, s), sc(274, s), sc(102, s))
}

fn toast_folder_btn_rect(s: f32) -> Rect {
    Rect::new(sc(284, s), sc(70, s), sc(416, s), sc(102, s))
}

fn toast_close_btn_rect(s: f32) -> Rect {
    Rect::new(sc(TOAST_W - 36, s), sc(8, s), sc(TOAST_W - 10, s), sc(34, s))
}

fn launch_editor_for_path(state: Arc<TrayState>, path: PathBuf) {
    let lang = state.current_lang();
    let default_stroke = state.default_stroke.load(Ordering::Relaxed);
    let default_overwrite = state.overwrite_original.load(Ordering::Relaxed);
    let cb_state = Arc::clone(&state);
    open_editor_async(
        path,
        lang,
        default_stroke,
        default_overwrite,
        Arc::new(move |outcome| {
            let s = strings(cb_state.current_lang());
            match outcome {
                EditorOutcome::SavedAndCopied {
                    annotated_path,
                    clipboard_seq,
                } => {
                    if clipboard_seq != 0 {
                        cb_state
                            .self_clipboard_seq
                            .store(clipboard_seq, Ordering::Relaxed);
                    }
                    let fname = annotated_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(s.toast_annotated_body)
                        .to_string();
                    cb_state.notify_info(s.toast_annotated_title, &fname, Some(annotated_path));
                }
                EditorOutcome::OverwrittenAndCopied {
                    path,
                    clipboard_seq,
                } => {
                    if clipboard_seq != 0 {
                        cb_state
                            .self_clipboard_seq
                            .store(clipboard_seq, Ordering::Relaxed);
                    }
                    let fname = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(s.toast_overwritten_body)
                        .to_string();
                    cb_state.notify_info(s.toast_overwritten_title, &fname, Some(path));
                }
                EditorOutcome::CopiedOnly { clipboard_seq } => {
                    if clipboard_seq != 0 {
                        cb_state
                            .self_clipboard_seq
                            .store(clipboard_seq, Ordering::Relaxed);
                    }
                    cb_state.notify_info(s.toast_copied_title, s.toast_copied_body, None);
                }
            }
        }),
    );
}

unsafe fn show_toast(state: &Arc<TrayState>) {
    let secs = state.notify_seconds.load(Ordering::Relaxed);
    if secs == 0 {
        return;
    }

    let toast_hwnd = *state.toast_hwnd.lock().unwrap() as Hwnd;
    if toast_hwnd.is_null() {
        return;
    }

    let mut work_area = Rect::new(0, 0, 1920, 1040);
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work_area as *mut Rect as *mut c_void, 0);

    let scale = dpi_scale(toast_hwnd);
    let tw = sc(TOAST_W, scale);
    let th = sc(TOAST_H, scale);
    let margin = sc(16, scale);
    let x = work_area.right - tw - margin;
    let y = work_area.bottom - th - margin;

    *state.toast_hover.lock().unwrap() = 0;
    apply_frosted_backdrop(toast_hwnd);

    SetWindowPos(toast_hwnd, (-1isize) as Hwnd, x, y, tw, th, 0x0010);
    ShowWindow(toast_hwnd, SW_SHOWNOACTIVATE);
    InvalidateRect(toast_hwnd, null(), 0);
    KillTimer(toast_hwnd, TOAST_TIMER_ID);
    SetTimer(toast_hwnd, TOAST_TIMER_ID, secs * 1000, null());
}

unsafe fn show_context_menu(hwnd: Hwnd, state: &Arc<TrayState>) {
    let menu = CreatePopupMenu();
    let s = strings(state.current_lang());
    let paused = state.paused.load(Ordering::Relaxed);
    let has_last = state.last_screenshot.lock().unwrap().is_some();

    let settings_w = to_wide(s.menu_settings);
    AppendMenuW(menu, MF_STRING, IDM_SETTINGS, settings_w.as_ptr());

    let edit_last_w = to_wide(s.menu_edit_last);
    AppendMenuW(
        menu,
        MF_STRING | if has_last { 0 } else { MF_GRAYED },
        IDM_EDIT_LAST,
        edit_last_w.as_ptr(),
    );

    let open_w = to_wide(s.menu_open_folder);
    AppendMenuW(menu, MF_STRING, IDM_OPEN_FOLDER, open_w.as_ptr());

    let pause_w = to_wide(if paused { s.menu_resume } else { s.menu_pause });
    AppendMenuW(menu, MF_STRING, IDM_TOGGLE_PAUSE, pause_w.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    let about_w = to_wide(s.menu_about);
    AppendMenuW(menu, MF_STRING, IDM_ABOUT, about_w.as_ptr());

    let exit_w = to_wide(s.menu_exit);
    AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_w.as_ptr());

    let mut pt = Point { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
    DestroyMenu(menu);
}

extern "system" fn main_wnd_proc(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        if let Some(state) = get_state(hwnd) {
            let tbc = state.taskbar_created_msg.load(Ordering::Relaxed);
            if tbc != 0 && msg == tbc {
                let icon = *state.tray_icon.lock().unwrap() as Hicon;
                if !icon.is_null() {
                    register_tray_icon(hwnd, icon, state.current_lang(), false);
                }
                return 0;
            }
        }

        match msg {
            WM_APP_TRAY => {
                let mouse_msg = (l_param & 0xFFFF) as u32;
                if mouse_msg == WM_LBUTTONUP || mouse_msg == WM_LBUTTONDBLCLK {
                    if let Some(state) = get_state(hwnd) {
                        open_or_focus_settings(state, SettingsTab::General);
                    }
                } else if mouse_msg == WM_RBUTTONUP {
                    if let Some(state) = get_state(hwnd) {
                        show_context_menu(hwnd, state);
                    }
                }
                0
            }
            WM_APP_WAKEUP => {
                if let Some(state) = get_state(hwnd) {
                    let icon = *state.tray_icon.lock().unwrap() as Hicon;
                    if !icon.is_null() {
                        register_tray_icon(hwnd, icon, state.current_lang(), false);
                    }
                    open_or_focus_settings(state, SettingsTab::General);
                }
                crate::win32::WAKE_ACK_MAGIC as isize
            }
            WM_APP_NOTIFY => {
                if let Some(state) = get_state(hwnd) {
                    show_toast(state);
                }
                0
            }
            WM_APP_PRIVACY_PROMPT => {
                if let Some(state) = get_state(hwnd) {
                    open_privacy_prompt(state);
                }
                0
            }
            WM_CLIPBOARDUPDATE => {
                if let Some(state) = get_state(hwnd) {
                    if !state.paused.load(Ordering::Relaxed) && clipboard_has_image() {
                        let seq = clipboard_sequence_number();
                        let self_seq = state.self_clipboard_seq.load(Ordering::Relaxed);
                        if seq != 0 && seq != self_seq {
                            let prev = state.last_handled_clip_seq.swap(seq, Ordering::AcqRel);
                            if prev != seq {
                                let win_info = state.last_good_window.lock().unwrap().clone();
                                let st_bg = Arc::clone(state);
                                thread::spawn(move || {
                                    thread::sleep(Duration::from_millis(750));
                                    if st_bg.paused.load(Ordering::Relaxed) {
                                        return;
                                    }
                                    if now_ms().saturating_sub(
                                        st_bg.last_file_capture_ms.load(Ordering::Relaxed),
                                    ) < 2500
                                    {
                                        return;
                                    }
                                    if clipboard_sequence_number() != seq
                                        || st_bg.self_clipboard_seq.load(Ordering::Relaxed) == seq
                                    {
                                        return;
                                    }
                                    let priv_cfg = st_bg.privacy.lock().unwrap().clone();
                                    if let Some(matched) = check_privacy(&priv_cfg, &win_info) {
                                        st_bg.handle_private_capture(matched, None);
                                        return;
                                    }
                                    let Some(img) = read_image_from_clipboard() else {
                                        return;
                                    };
                                    let out_opt = st_bg.output_dir.lock().unwrap().clone();
                                    let folder_rules = st_bg.folder_rules.lock().unwrap().clone();
                                    let template = st_bg.filename_template.lock().unwrap().clone();
                                    let base_dir = pick_output_base_dir(
                                        &folder_rules,
                                        out_opt.as_deref(),
                                        &st_bg.default_watch_dir,
                                        &win_info,
                                    );
                                    let (subdirs, desired) =
                                        build_target_rel_path(&template, &win_info, local_now(), "png");
                                    let target = resolve_target_path(base_dir, &subdirs, &desired);
                                    if let Some(parent) = target.parent() {
                                        let _ = std::fs::create_dir_all(parent);
                                    }
                                    if img.save(&target).is_ok() {
                                        st_bg.notify_screenshot(target);
                                    }
                                });
                            }
                        }
                    }
                }
                0
            }
            WM_APP_OPEN_EDITOR => {
                if let Some(state) = get_state(hwnd) {
                    state.open_last_editor();
                }
                0
            }
            WM_COMMAND => {
                if let Some(state) = get_state(hwnd) {
                    match w_param & 0xFFFF {
                        IDM_SETTINGS => {
                            open_or_focus_settings(state, SettingsTab::General);
                        }
                        IDM_EDIT_LAST => {
                            state.open_last_editor();
                        }
                        IDM_OPEN_FOLDER => {
                            open_shell_target(&state.effective_output_dir().to_string_lossy());
                        }
                        IDM_TOGGLE_PAUSE => {
                            let prev = state.paused.load(Ordering::Relaxed);
                            state.paused.store(!prev, Ordering::Relaxed);
                            state.refresh_settings_window();
                        }
                        IDM_ABOUT => {
                            open_or_focus_settings(state, SettingsTab::About);
                        }
                        IDM_EXIT => PostQuitMessage(0),
                        _ => {}
                    }
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

fn draw_toast_pill(
    canvas: &mut Canvas32,
    rc: Rect,
    icon: UiIcon,
    label: &str,
    primary: bool,
    hovered: bool,
    scale: f32,
) {
    let rad = (rc.height() as f32) * 0.5;
    let (fill, border, text_col) = if primary {
        let bg = if hovered {
            RgbaCol::rgba(255, 255, 255, 255)
        } else {
            SEG_ACTIVE_BG
        };
        (bg, None, SEG_ACTIVE_INK)
    } else {
        let bg = if hovered { GLASS_PILL_HOVER } else { GLASS_PILL_BG };
        (bg, Some(GLASS_RIM), TEXT_PRIMARY)
    };
    canvas.fill_round_rect(rc, rad, Some(fill), border);

    let font_px = sc(13, scale);
    let weight = if primary { 500 } else { 400 };
    let ic_sz = 13.0 * scale;
    let gap = sc(6, scale);
    let text_w = Canvas32::measure_text_width(label, font_px, weight, false);
    let total_w = sc(14, scale) + gap + text_w;
    let start_x = rc.left + (rc.width() - total_w) / 2;
    canvas.draw_icon(
        icon,
        start_x as f32 + ic_sz * 0.5,
        (rc.top + rc.bottom) as f32 * 0.5,
        ic_sz,
        text_col,
    );
    let text_rc = Rect::new(start_x + sc(14, scale) + gap, rc.top, rc.right - sc(6, scale), rc.bottom);
    canvas.draw_text(text_rc, label, font_px, weight, false, TextAlign::Left, false, text_col);
}

extern "system" fn toast_wnd_proc(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_TIMER => {
                if w_param == TOAST_TIMER_ID {
                    KillTimer(hwnd, TOAST_TIMER_ID);
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_SETCURSOR => {
                if let Some(state) = get_state(hwnd) {
                    let hov = *state.toast_hover.lock().unwrap();
                    if hov != 0 {
                        SetCursor(load_hand_cursor());
                        return 1;
                    }
                }
                SetCursor(load_arrow_cursor());
                1
            }
            WM_MOUSEMOVE => {
                KillTimer(hwnd, TOAST_TIMER_ID);
                let mut tme = TrackMouseEvent {
                    cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
                    dw_flags: 0x0000_0002,
                    hwnd_track: hwnd,
                    dw_hover_time: 0,
                };
                TrackMouseEvent(&mut tme);

                if let Some(state) = get_state(hwnd) {
                    let x = (l_param & 0xFFFF) as i16 as i32;
                    let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                    let scale = dpi_scale(hwnd);
                    let (show_edit, show_folder) = {
                        let p = state.toast_payload.lock().unwrap();
                        (p.show_edit_btn, p.show_folder_btn)
                    };
                    let hov = if toast_close_btn_rect(scale).contains(x, y) {
                        3
                    } else if show_edit && toast_edit_btn_rect(scale).contains(x, y) {
                        1
                    } else if show_folder && toast_folder_btn_rect(scale).contains(x, y) {
                        2
                    } else {
                        0
                    };
                    let mut guard = state.toast_hover.lock().unwrap();
                    if *guard != hov {
                        *guard = hov;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(state) = get_state(hwnd) {
                    *state.toast_hover.lock().unwrap() = 0;
                    InvalidateRect(hwnd, null(), 0);
                    let secs = state.notify_seconds.load(Ordering::Relaxed);
                    if secs > 0 {
                        SetTimer(hwnd, TOAST_TIMER_ID, secs.min(4) * 1000, null());
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = get_state(hwnd) {
                    let x = (l_param & 0xFFFF) as i16 as i32;
                    let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                    let scale = dpi_scale(hwnd);
                    let payload = state.toast_payload.lock().unwrap().clone();
                    KillTimer(hwnd, TOAST_TIMER_ID);
                    ShowWindow(hwnd, SW_HIDE);

                    if toast_close_btn_rect(scale).contains(x, y) {
                        // Explicit close button: hide toast without opening editor or folder
                    } else if payload.show_edit_btn && toast_edit_btn_rect(scale).contains(x, y) {
                        if let Some(path) = payload.image_path {
                            launch_editor_for_path(Arc::clone(state), path);
                        }
                    } else if payload.show_folder_btn && toast_folder_btn_rect(scale).contains(x, y) {
                        let folder = payload
                            .image_path
                            .as_deref()
                            .and_then(|p| p.parent())
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| state.effective_output_dir());
                        open_shell_target(&folder.to_string_lossy());
                    }
                }
                0
            }
            WM_PAINT => {
                let mut ps = PaintStruct {
                    hdc: null_mut(),
                    f_erase: 0,
                    rc_paint: Rect::new(0, 0, 0, 0),
                    f_restore: 0,
                    f_inc_update: 0,
                    rgb_reserved: [0; 32],
                };
                let hdc = BeginPaint(hwnd, &mut ps);
                let scale = dpi_scale(hwnd);
                let tw_win = sc(TOAST_W, scale);
                let th_win = sc(TOAST_H, scale);

                let mut canvas = Canvas32::new(tw_win, th_win, GLASS_BASE);

                if let Some(state) = get_state(hwnd) {
                    let payload = state.toast_payload.lock().unwrap().clone();
                    let hov = *state.toast_hover.lock().unwrap();
                    let s = strings(state.current_lang());

                    // Thumbnail preview box on left
                    let thumb_box = Rect::new(sc(12, scale), sc(13, scale), sc(104, scale), sc(101, scale));
                    canvas.fill_round_rect(
                        thumb_box,
                        8.0 * scale,
                        Some(RgbaCol::rgba(7, 11, 18, 120)),
                        Some(GLASS_DIVIDER),
                    );

                    if let Some((tw, th, ref rgba)) = payload.thumb_rgba {
                        let pad = sc(2, scale);
                        let box_w = thumb_box.width() - pad * 2;
                        let box_h = thumb_box.height() - pad * 2;
                        let img_sc = (box_w as f32 / tw.max(1) as f32).min(box_h as f32 / th.max(1) as f32);
                        let dw = (tw as f32 * img_sc).round().max(1.0) as i32;
                        let dh = (th as f32 * img_sc).round().max(1.0) as i32;
                        let dx = thumb_box.left + pad + (box_w - dw) / 2;
                        let dy = thumb_box.top + pad + (box_h - dh) / 2;
                        canvas.blit_rgba_rounded(
                            Rect::new(dx, dy, dx + dw, dy + dh),
                            rgba,
                            tw,
                            th,
                            6.0 * scale,
                            true,
                        );
                    } else if payload.is_privacy_toast {
                        canvas.draw_icon(
                            UiIcon::Shield,
                            (thumb_box.left + thumb_box.right) as f32 * 0.5,
                            (thumb_box.top + thumb_box.bottom) as f32 * 0.5,
                            34.0 * scale,
                            ACCENT_DOT,
                        );
                    }

                    // High-contrast title + filename
                    canvas.draw_text(
                        Rect::new(sc(118, scale), sc(12, scale), tw_win - sc(42, scale), sc(36, scale)),
                        &payload.title,
                        sc(13, scale),
                        500,
                        false,
                        TextAlign::Left,
                        false,
                        TEXT_TITLE,
                    );
                    let close_rc = toast_close_btn_rect(scale);
                    let close_bg = if hov == 3 { GLASS_PILL_HOVER } else { GLASS_PILL_BG };
                    let close_fg = if hov == 3 { TEXT_TITLE } else { TEXT_PRIMARY };
                    canvas.fill_round_rect(close_rc, 7.0 * scale, Some(close_bg), Some(GLASS_DIVIDER));
                    canvas.draw_icon(
                        UiIcon::Close,
                        (close_rc.left + close_rc.right) as f32 * 0.5,
                        (close_rc.top + close_rc.bottom) as f32 * 0.5,
                        10.5 * scale,
                        close_fg,
                    );
                    let body_bot = if payload.show_edit_btn || payload.show_folder_btn {
                        sc(62, scale)
                    } else {
                        th_win - sc(12, scale)
                    };
                    canvas.draw_text(
                        Rect::new(sc(118, scale), sc(38, scale), tw_win - sc(14, scale), body_bot),
                        &payload.body,
                        sc(13, scale),
                        400,
                        false,
                        TextAlign::Left,
                        !payload.show_edit_btn && !payload.show_folder_btn,
                        TEXT_SECONDARY,
                    );

                    if payload.show_edit_btn {
                        draw_toast_pill(
                            &mut canvas,
                            toast_edit_btn_rect(scale),
                            UiIcon::Pen,
                            s.toast_btn_edit,
                            true,
                            hov == 1,
                            scale,
                        );
                    }
                    if payload.show_folder_btn {
                        draw_toast_pill(
                            &mut canvas,
                            toast_folder_btn_rect(scale),
                            UiIcon::Folder,
                            s.toast_btn_folder,
                            false,
                            hov == 2,
                            scale,
                        );
                    }
                }

                canvas.fill_round_rect(Rect::new(0, 0, tw_win, th_win), 12.0 * scale, None, Some(GLASS_RIM));
                canvas.present(hdc);
                EndPaint(hwnd, &ps);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

pub fn run_tray_loop(state: Arc<TrayState>) {
    unsafe {
        enable_per_monitor_dpi_awareness();
        let h_inst = GetModuleHandleW(null());
        let main_class = to_wide(TRAY_WINDOW_CLASS);
        let toast_class = to_wide("PinShotToastWindowClass");

        let wc_main = WndClassW {
            style: 0,
            lpfn_wnd_proc: main_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: null_mut(),
            h_cursor: load_arrow_cursor(),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: main_class.as_ptr(),
        };
        RegisterClassW(&wc_main);

        let wc_toast = WndClassW {
            style: 0,
            lpfn_wnd_proc: toast_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: null_mut(),
            h_cursor: load_arrow_cursor(),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: toast_class.as_ptr(),
        };
        RegisterClassW(&wc_toast);
        register_settings_class(h_inst);
        register_privacy_prompt_class(h_inst);
        let _win_event_hooks = install_window_event_hooks();

        let state_box = Box::into_raw(Box::new(Arc::clone(&state)));

        let main_hwnd = CreateWindowExW(
            0,
            main_class.as_ptr(),
            main_class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if main_hwnd.is_null() {
            drop(Box::from_raw(state_box));
            return;
        }
        SetWindowLongPtrW(main_hwnd, -21, state_box as isize);
        *state.main_hwnd.lock().unwrap() = main_hwnd as isize;

        let toast_hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            toast_class.as_ptr(),
            toast_class.as_ptr(),
            WS_POPUP,
            0,
            0,
            TOAST_W,
            TOAST_H,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if !toast_hwnd.is_null() {
            SetWindowLongPtrW(toast_hwnd, -21, state_box as isize);
            *state.toast_hwnd.lock().unwrap() = toast_hwnd as isize;
            apply_frosted_backdrop(toast_hwnd);
        }

        let tbc = register_taskbar_created_msg();
        state.taskbar_created_msg.store(tbc, Ordering::Relaxed);

        let icon = create_tray_icon();
        *state.tray_icon.lock().unwrap() = icon as isize;
        register_tray_icon(main_hwnd, icon, state.current_lang(), false);
        // AddClipboardFormatListener
        #[link(name = "user32")]
        extern "system" {
            fn AddClipboardFormatListener(hwnd: Hwnd) -> i32;
            fn RemoveClipboardFormatListener(hwnd: Hwnd) -> i32;
        }
        AddClipboardFormatListener(main_hwnd);

        let mut msg = Msg {
            hwnd: null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        RemoveClipboardFormatListener(main_hwnd);

        let nid = NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            h_wnd: main_hwnd,
            u_id: 1,
            u_flags: 0,
            u_callback_message: 0,
            h_icon: null_mut(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
        };
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyIcon(icon);
        let shwnd = *state.settings_hwnd.lock().unwrap() as Hwnd;
        if !shwnd.is_null() {
            DestroyWindow(shwnd);
        }
        let phwnd = *state.privacy_prompt_hwnd.lock().unwrap() as Hwnd;
        if !phwnd.is_null() {
            DestroyWindow(phwnd);
        }
        DestroyWindow(toast_hwnd);
        DestroyWindow(main_hwnd);
        drop(Box::from_raw(state_box));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_intersect(a: Rect, b: Rect) -> bool {
        a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
    }

    #[test]
    fn toast_close_button_is_inside_bounds_and_disjoint() {
        let close = toast_close_btn_rect(1.0);
        let edit = toast_edit_btn_rect(1.0);
        let folder = toast_folder_btn_rect(1.0);
        assert!(close.left >= 0 && close.top >= 0 && close.right <= TOAST_W && close.bottom <= TOAST_H);
        assert!(!rects_intersect(close, edit));
        assert!(!rects_intersect(close, folder));
    }
}
