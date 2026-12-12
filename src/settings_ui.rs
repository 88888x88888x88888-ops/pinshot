//! 2-pane Frosted Translucent Acrylic Settings & About window for PinShot.

#![cfg(windows)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::autostart::{is_autostart_enabled, set_autostart_enabled};
use crate::clipboard::read_text_from_clipboard;
use crate::glass::{
    apply_frosted_backdrop, draw_segmented_control, Canvas32, Rect, RgbaCol, TextAlign, UiIcon,
    ACCENT_DOT, GLASS_ACTIVE_PILL, GLASS_BASE, GLASS_DIVIDER, GLASS_HOVER, GLASS_PILL_BG,
    GLASS_PILL_HOVER, GLASS_RIM, GLASS_SIDEBAR, SEG_ACTIVE_BG, SEG_ACTIVE_INK, TEXT_EYEBROW,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TITLE,
};
use crate::i18n::{strings, Lang};
use crate::icon::render_master_icon_rgba;
use crate::privacy::{add_unique_rule, normalize_rule, remove_rule_at, FolderRule, RecentWindowEntry};
use crate::renamer::{preview_template, TEMPLATE_PRESETS, TEMPLATE_TOKENS};
use crate::tray::{get_state, TrayState, WM_APP_SETTINGS_REFRESH};
use crate::updater::{current_version, UpdateState};
use crate::win32::{
    load_arrow_cursor, load_hand_cursor, load_ibeam_cursor, local_now, open_shell_target,
    pick_folder_dialog, to_wide, ActiveWindowInfo,
};

pub const SETTINGS_WINDOW_CLASS: &str = "PinShotSettingsWindowClass";

const WIN_W: i32 = 824;
const WIN_H: i32 = 660;
const TITLEBAR_H: i32 = 46;
const SIDEBAR_W: i32 = 218;
const UI_FONT_PX: i32 = 13;

const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCHITTEST: u32 = 0x0084;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSELEAVE: u32 = 0x02A3;

const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_CONTROL: i32 = 0x11;

const WS_POPUP: u32 = 0x8000_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const SW_SHOW: i32 = 5;
const SW_HIDE: i32 = 0;

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hdc = *mut c_void;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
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
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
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
        h_menu: *mut c_void,
        h_instance: Hinstance,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
    fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
    fn InvalidateRect(h_wnd: Hwnd, lp_rect: *const Rect, b_erase: i32) -> i32;
    fn BeginPaint(h_wnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(h_wnd: Hwnd, lp_paint: *const PaintStruct) -> i32;
    fn GetClientRect(h_wnd: Hwnd, lp_rect: *mut Rect) -> i32;
    fn ScreenToClient(h_wnd: Hwnd, lp_point: *mut Point) -> i32;
    fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    fn SetWindowPos(
        h_wnd: Hwnd,
        h_wnd_insert_after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut c_void,
        f_win_ini: u32,
    ) -> i32;
    fn TrackMouseEvent(lp_event_track: *mut TrackMouseEvent) -> i32;
    fn SetCursor(h_cursor: *mut c_void) -> *mut c_void;
    fn LoadIconW(h_inst: Hinstance, name: *const u16) -> *mut c_void;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetKeyState(n_virt_key: i32) -> i16;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Capture,
    Folders,
    Privacy,
    Editor,
    Updates,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputFocus {
    None,
    Template,
    FolderPattern,
    PrivacyRule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    Close,
    Tab(SettingsTab),
    SetLang(Lang),
    ToggleAutostart,
    ToggleMonitoring,
    ChooseFolder,
    OpenFolder,
    SetToastSec(u32),
    ToggleAutoOpen,
    FocusInput(InputFocus),
    SetTemplatePreset(usize),
    InsertTemplateToken(usize),
    PickFolderForRule,
    ToggleFoldersRecentPicker,
    PickRecentForFolder(usize),
    RemoveFolderRule(usize),
    TogglePrivacyBuiltin,
    TogglePrivacyDeleteOs,
    TogglePrivacyToast,
    AddPrivacyRule,
    TogglePrivacyRecentPicker,
    PickRecentForPrivacy(usize),
    RemovePrivacyRule(usize),
    SetDefaultStroke(u8),
    ToggleOverwriteOriginal,
    EditLast,
    CheckOrInstallUpdate,
    OpenGithub,
}

#[derive(Clone)]
struct HitZone {
    rect: Rect,
    action: SettingsAction,
}

pub struct SettingsUiState {
    pub active_tab: SettingsTab,
    hover_action: Option<SettingsAction>,
    hits: Vec<HitZone>,
    close_rect: Rect,
    titlebar_h: i32,
    master_icon_44: Vec<u8>,
    focused_input: InputFocus,
    folder_pattern_draft: String,
    privacy_rule_draft: String,
    show_folders_recent: bool,
    show_privacy_recent: bool,
    recent_snapshot: Vec<RecentWindowEntry>,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            active_tab: SettingsTab::General,
            hover_action: None,
            hits: Vec::new(),
            close_rect: Rect::new(0, 0, 0, 0),
            titlebar_h: TITLEBAR_H,
            master_icon_44: render_master_icon_rgba(44),
            focused_input: InputFocus::None,
            folder_pattern_draft: String::new(),
            privacy_rule_draft: String::new(),
            show_folders_recent: false,
            show_privacy_recent: false,
            recent_snapshot: Vec::new(),
        }
    }
}

/// Pure helper that inserts a token chip into a filename template cleanly,
/// automatically adding `_` between adjacent `{tokens}` unless a separator is already present.
pub fn append_template_token(current: &str, token: &str) -> String {
    let cur = current.trim_end();
    if token == "/" {
        if cur.is_empty() || cur.ends_with('/') || cur.ends_with('\\') {
            return cur.to_string();
        }
        return format!("{cur}/");
    }
    if cur.is_empty() || cur.ends_with(['_', '-', '/', '\\', ' ']) {
        format!("{cur}{token}")
    } else {
        format!("{cur}_{token}")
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

#[inline]
fn sc(v: i32, s: f32) -> i32 {
    (v as f32 * s).round() as i32
}

pub unsafe fn register_settings_class(h_inst: Hinstance) {
    let cls = to_wide(SETTINGS_WINDOW_CLASS);
    let wc = WndClassW {
        style: 0,
        lpfn_wnd_proc: settings_wnd_proc,
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: h_inst,
        h_icon: LoadIconW(h_inst, std::ptr::dangling::<u16>()),
        h_cursor: load_arrow_cursor(),
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
    };
    RegisterClassW(&wc);
}

pub unsafe fn open_or_focus_settings(state: &Arc<TrayState>, tab: SettingsTab) {
    {
        let mut ui = state.settings_ui.lock().unwrap();
        ui.active_tab = tab;
        ui.focused_input = InputFocus::None;
        ui.show_folders_recent = false;
        ui.show_privacy_recent = false;
    }

    let mut hwnd = *state.settings_hwnd.lock().unwrap() as Hwnd;
    if hwnd.is_null() {
        let h_inst = GetModuleHandleW(null());
        register_settings_class(h_inst);
        let cls = to_wide(SETTINGS_WINDOW_CLASS);
        let title = to_wide("PinShot");
        hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            100,
            100,
            WIN_W,
            WIN_H,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        let state_box = Box::into_raw(Box::new(Arc::clone(state))) as isize;
        SetWindowLongPtrW(hwnd, -21, state_box);
        *state.settings_hwnd.lock().unwrap() = hwnd as isize;
        apply_frosted_backdrop(hwnd);
    }

    let scale = dpi_scale(hwnd);
    let ww = sc(WIN_W, scale);
    let wh = sc(WIN_H, scale);
    let mut work = Rect::new(0, 0, 1920, 1040);
    SystemParametersInfoW(0x0030, 0, &mut work as *mut Rect as *mut c_void, 0);
    let wx = work.left + (work.width() - ww) / 2;
    let wy = work.top + (work.height() - wh) / 2;

    SetWindowPos(hwnd, null_mut(), wx, wy, ww, wh, 0x0040);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    InvalidateRect(hwnd, null(), 0);
}

#[allow(clippy::too_many_arguments)]
fn draw_pill_btn(
    canvas: &mut Canvas32,
    rc: Rect,
    label: &str,
    icon: Option<UiIcon>,
    primary: bool,
    hovered: bool,
    disabled: bool,
    font_px: i32,
    scale: f32,
) {
    let rad = (rc.height() as f32) * 0.5;
    let (fill, border, text_col) = if disabled {
        (RgbaCol::rgba(255, 255, 255, 10), Some(GLASS_DIVIDER), TEXT_MUTED)
    } else if primary {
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

    let weight = if primary { 500 } else { 400 };
    if let Some(ic) = icon {
        let ic_sz = 13.0 * scale;
        let gap = sc(6, scale);
        let text_w = Canvas32::measure_text_width(label, font_px, weight, false);
        let total_w = sc(14, scale) + gap + text_w;
        let start_x = rc.left + (rc.width() - total_w) / 2;
        let ic_cx = start_x as f32 + ic_sz * 0.5;
        let ic_cy = (rc.top + rc.bottom) as f32 * 0.5;
        canvas.draw_icon(ic, ic_cx, ic_cy, ic_sz, text_col);
        let text_rc = Rect::new(start_x + sc(14, scale) + gap, rc.top, rc.right - sc(6, scale), rc.bottom);
        canvas.draw_text(text_rc, label, font_px, weight, false, TextAlign::Left, false, text_col);
    } else {
        canvas.draw_text(rc, label, font_px, weight, false, TextAlign::Center, false, text_col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_input_box(
    canvas: &mut Canvas32,
    rc: Rect,
    value: &str,
    placeholder: &str,
    focused: bool,
    hovered: bool,
    mono: bool,
    font_px: i32,
    scale: f32,
) {
    let bg = if focused {
        RgbaCol::rgba(8, 12, 22, 165)
    } else if hovered {
        RgbaCol::rgba(255, 255, 255, 22)
    } else {
        RgbaCol::rgba(8, 12, 22, 120)
    };
    let border = if focused { ACCENT_DOT } else { GLASS_RIM };
    canvas.fill_round_rect(rc, 9.0 * scale, Some(bg), Some(border));

    let inner = Rect::new(rc.left + sc(12, scale), rc.top, rc.right - sc(10, scale), rc.bottom);
    if value.is_empty() && !focused {
        canvas.draw_text(inner, placeholder, font_px, 400, false, TextAlign::Left, false, TEXT_MUTED);
    } else {
        let shown = if focused {
            format!("{value}|")
        } else {
            value.to_string()
        };
        canvas.draw_text(inner, &shown, font_px, 400, mono, TextAlign::Left, false, TEXT_TITLE);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    canvas: &mut Canvas32,
    hits: &mut Vec<HitZone>,
    cx: i32,
    cr: i32,
    cy: &mut i32,
    row_h: i32,
    title: &str,
    desc: &str,
    checked: bool,
    action: SettingsAction,
    hover: Option<SettingsAction>,
    font_px: i32,
    scale: f32,
) {
    let sw_w = sc(42, scale);
    let sw_h = sc(24, scale);
    let text_r = cr - sw_w - sc(16, scale);
    canvas.draw_text(
        Rect::new(cx, *cy + sc(10, scale), text_r, *cy + sc(30, scale)),
        title,
        font_px,
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_PRIMARY,
    );
    canvas.draw_text(
        Rect::new(cx, *cy + sc(32, scale), text_r, *cy + row_h - sc(4, scale)),
        desc,
        sc(12, scale),
        400,
        false,
        TextAlign::Left,
        true,
        TEXT_SECONDARY,
    );
    let sw_rc = Rect::new(cr - sw_w, *cy + (row_h - sw_h) / 2, cr, *cy + (row_h + sw_h) / 2);
    canvas.draw_toggle_switch(sw_rc, checked, hover == Some(action));
    hits.push(HitZone { rect: sw_rc, action });
    *cy += row_h;
    canvas.fill_rect(Rect::new(cx, *cy, cr, *cy + 1), GLASS_DIVIDER);
}

#[allow(clippy::too_many_arguments)]
fn draw_recent_picker(
    canvas: &mut Canvas32,
    hits: &mut Vec<HitZone>,
    cx: i32,
    cr: i32,
    y_start: i32,
    y_limit: i32,
    recent: &[RecentWindowEntry],
    title: &str,
    empty_msg: &str,
    back_label: &str,
    back_action: SettingsAction,
    make_pick_action: fn(usize) -> SettingsAction,
    hover: Option<SettingsAction>,
    font_px: i32,
    scale: f32,
) {
    let mut y = y_start;
    let back_w = (Canvas32::measure_text_width(back_label, font_px, 400, false) + sc(26, scale)).max(sc(76, scale));
    let hdr_h = sc(28, scale);
    canvas.draw_text(
        Rect::new(cx, y, cr - back_w - sc(10, scale), y + hdr_h),
        title,
        font_px,
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );
    let back_rc = Rect::new(cr - back_w, y, cr, y + hdr_h);
    draw_pill_btn(
        canvas,
        back_rc,
        back_label,
        None,
        false,
        hover == Some(back_action),
        false,
        sc(12, scale),
        scale,
    );
    hits.push(HitZone { rect: back_rc, action: back_action });
    y += hdr_h + sc(8, scale);

    if recent.is_empty() {
        canvas.draw_text(
            Rect::new(cx, y + sc(6, scale), cr, y + sc(48, scale)),
            empty_msg,
            sc(12, scale),
            400,
            false,
            TextAlign::Left,
            true,
            TEXT_MUTED,
        );
        return;
    }

    let item_h = sc(32, scale);
    for (idx, entry) in recent.iter().enumerate() {
        if y + item_h > y_limit {
            break;
        }
        let item_rc = Rect::new(cx, y, cr, y + item_h);
        let act = make_pick_action(idx);
        let is_hov = hover == Some(act);
        canvas.fill_round_rect(
            item_rc,
            8.0 * scale,
            Some(if is_hov { GLASS_PILL_HOVER } else { GLASS_PILL_BG }),
            Some(if is_hov { ACCENT_DOT } else { GLASS_DIVIDER }),
        );
        canvas.draw_icon(
            UiIcon::Plus,
            (item_rc.left + sc(16, scale)) as f32,
            (item_rc.top + item_rc.bottom) as f32 * 0.5,
            11.0 * scale,
            ACCENT_DOT,
        );
        let lbl = entry.display_label();
        canvas.draw_text(
            Rect::new(item_rc.left + sc(30, scale), item_rc.top, item_rc.right - sc(10, scale), item_rc.bottom),
            &lbl,
            sc(12, scale),
            400,
            false,
            TextAlign::Left,
            false,
            TEXT_PRIMARY,
        );
        hits.push(HitZone { rect: item_rc, action: act });
        y += item_h + sc(5, scale);
    }
}

unsafe fn paint_settings(hwnd: Hwnd, state: &Arc<TrayState>) {
    let mut ps = PaintStruct {
        hdc: null_mut(),
        f_erase: 0,
        rc_paint: Rect::new(0, 0, 0, 0),
        f_restore: 0,
        f_inc_update: 0,
        rgb_reserved: [0; 32],
    };
    let hdc_win = BeginPaint(hwnd, &mut ps);

    let mut rc = Rect::new(0, 0, 0, 0);
    GetClientRect(hwnd, &mut rc);
    let cw = rc.width().max(1);
    let ch = rc.height().max(1);
    let scale = dpi_scale(hwnd);

    let lang = state.current_lang();
    let s = strings(lang);
    let paused = state.paused.load(Ordering::Relaxed);
    let notify_secs = state.notify_seconds.load(Ordering::Relaxed);
    let auto_open = state.auto_open_editor.load(Ordering::Relaxed);
    let overwrite_orig = state.overwrite_original.load(Ordering::Relaxed);
    let default_stroke = state.default_stroke.load(Ordering::Relaxed);
    let out_dir = state.effective_output_dir();
    let template = state.filename_template.lock().unwrap().clone();
    let privacy = state.privacy.lock().unwrap().clone();
    let folder_rules = state.folder_rules.lock().unwrap().clone();
    let last_shot = state.last_screenshot.lock().unwrap().clone();
    let update_state = state.update_state.lock().unwrap().clone();
    let autostart = is_autostart_enabled();

    let (
        active_tab,
        hover,
        focused,
        folder_draft,
        priv_draft,
        show_folders_recent,
        show_privacy_recent,
        recent_windows,
        icon_44,
    ) = {
        let ui = state.settings_ui.lock().unwrap();
        (
            ui.active_tab,
            ui.hover_action,
            ui.focused_input,
            ui.folder_pattern_draft.clone(),
            ui.privacy_rule_draft.clone(),
            ui.show_folders_recent,
            ui.show_privacy_recent,
            ui.recent_snapshot.clone(),
            ui.master_icon_44.clone(),
        )
    };
    let mut local_hits: Vec<HitZone> = Vec::with_capacity(48);

    let tb_h = sc(TITLEBAR_H, scale);
    let sb_w = sc(SIDEBAR_W, scale);

    let mut canvas = Canvas32::new(cw, ch, GLASS_BASE);

    // 1. Sidebar veil + hairlines
    canvas.fill_rect(Rect::new(0, tb_h, sb_w, ch), GLASS_SIDEBAR);
    canvas.fill_rect(Rect::new(0, tb_h, cw, tb_h + 1), GLASS_DIVIDER);
    canvas.fill_rect(Rect::new(sb_w, tb_h, sb_w + 1, ch), GLASS_DIVIDER);

    // 2. Titlebar
    let ic_sz = sc(22, scale);
    let ic_top = (tb_h - ic_sz) / 2;
    canvas.blit_rgba_rounded(
        Rect::new(sc(16, scale), ic_top, sc(16, scale) + ic_sz, ic_top + ic_sz),
        &icon_44,
        44,
        44,
        5.0 * scale,
        false,
    );
    let f_ui = sc(UI_FONT_PX, scale);
    let f_sm = sc(12, scale);
    canvas.draw_text(
        Rect::new(sc(48, scale), 0, sc(118, scale), tb_h),
        "PinShot",
        f_ui,
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );
    canvas.draw_text(
        Rect::new(sc(108, scale), 0, sc(200, scale), tb_h),
        current_version(),
        f_ui,
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_EYEBROW,
    );

    let close_sz = sc(30, scale);
    let close_rc = Rect::new(
        cw - sc(12, scale) - close_sz,
        (tb_h - close_sz) / 2,
        cw - sc(12, scale),
        (tb_h + close_sz) / 2,
    );
    if hover == Some(SettingsAction::Close) {
        canvas.fill_round_rect(close_rc, 7.0 * scale, Some(GLASS_HOVER), None);
    }
    canvas.draw_icon(
        UiIcon::Close,
        (close_rc.left + close_rc.right) as f32 * 0.5,
        (close_rc.top + close_rc.bottom) as f32 * 0.5,
        12.0 * scale,
        if hover == Some(SettingsAction::Close) { TEXT_TITLE } else { TEXT_SECONDARY },
    );
    local_hits.push(HitZone {
        rect: close_rc,
        action: SettingsAction::Close,
    });

    // 3. Left navigation rail (7 tabs)
    let nav_items = [
        (SettingsTab::General, UiIcon::Sliders, s.tab_general),
        (SettingsTab::Capture, UiIcon::Capture, s.tab_capture),
        (SettingsTab::Folders, UiIcon::Folder, s.tab_folders),
        (SettingsTab::Privacy, UiIcon::Shield, s.tab_privacy),
        (SettingsTab::Editor, UiIcon::Pen, s.tab_editor),
        (SettingsTab::Updates, UiIcon::Refresh, s.tab_updates),
        (SettingsTab::About, UiIcon::Info, s.tab_about),
    ];

    let mut ny = tb_h + sc(16, scale);
    let nav_h = sc(36, scale);
    let nav_pad = sc(12, scale);

    for (tab, icon, label) in nav_items {
        let item_rc = Rect::new(nav_pad, ny, sb_w - nav_pad, ny + nav_h);
        let is_active = active_tab == tab;
        let is_hov = hover == Some(SettingsAction::Tab(tab));

        if is_active {
            canvas.fill_round_rect(item_rc, 9.0 * scale, Some(GLASS_ACTIVE_PILL), Some(GLASS_RIM));
        } else if is_hov {
            canvas.fill_round_rect(item_rc, 9.0 * scale, Some(GLASS_HOVER), None);
        }

        let ic_col = if is_active { TEXT_TITLE } else { TEXT_SECONDARY };
        let tx_col = if is_active { TEXT_TITLE } else { TEXT_PRIMARY };
        canvas.draw_icon(
            icon,
            (item_rc.left + sc(18, scale)) as f32,
            (item_rc.top + item_rc.bottom) as f32 * 0.5,
            15.0 * scale,
            ic_col,
        );
        canvas.draw_text(
            Rect::new(item_rc.left + sc(36, scale), item_rc.top, item_rc.right - sc(20, scale), item_rc.bottom),
            label,
            f_ui,
            400,
            false,
            TextAlign::Left,
            false,
            tx_col,
        );

        if is_active {
            canvas.fill_circle(
                (item_rc.right - sc(13, scale)) as f32,
                (item_rc.top + item_rc.bottom) as f32 * 0.5,
                3.0 * scale,
                Some(ACCENT_DOT),
                None,
            );
        }

                local_hits.push(HitZone {
            rect: item_rc,
            action: SettingsAction::Tab(tab),
        });
        ny += nav_h + sc(5, scale);
    }

    // 4. Right content pane
    let cx = sb_w + sc(28, scale);
    let cr = cw - sc(28, scale);
    let mut cy = tb_h + sc(18, scale);

    let (page_title, section_hdr) = match active_tab {
        SettingsTab::General => (s.tab_general, s.sec_general),
        SettingsTab::Capture => (s.tab_capture, s.sec_capture),
        SettingsTab::Folders => (s.tab_folders, s.sec_folders),
        SettingsTab::Privacy => (s.tab_privacy, s.sec_privacy),
        SettingsTab::Editor => (s.tab_editor, s.sec_editor),
        SettingsTab::Updates => (s.tab_updates, s.sec_updates),
        SettingsTab::About => (s.tab_about, s.sec_about),
    };

    canvas.draw_text(
        Rect::new(cx, cy, cr, cy + sc(16, scale)),
        s.settings_eyebrow,
        f_sm,
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_EYEBROW,
    );
    cy += sc(18, scale);

    canvas.draw_text(
        Rect::new(cx, cy, cr, cy + sc(26, scale)),
        page_title,
        sc(18, scale),
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );
    cy += sc(34, scale);

    canvas.draw_text(
        Rect::new(cx, cy, cr, cy + sc(16, scale)),
        section_hdr,
        f_sm,
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_EYEBROW,
    );
    cy += sc(20, scale);
    canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

    match active_tab {
        SettingsTab::General => {
            // Row 1: Language
            let row_h = sc(74, scale);
            let seg_w = sc(184, scale);
            let seg_h = sc(32, scale);
            let text_r = cr - seg_w - sc(18, scale);
            canvas.draw_text(
                Rect::new(cx, cy + sc(14, scale), text_r, cy + sc(34, scale)),
                s.row_lang_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            canvas.draw_text(
                Rect::new(cx, cy + sc(36, scale), text_r, cy + row_h - sc(6, scale)),
                s.row_lang_desc,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );
            let seg_rc = Rect::new(cr - seg_w, cy + (row_h - seg_h) / 2, cr, cy + (row_h + seg_h) / 2);
            let active_lang_idx = if lang == Lang::Ru { 0 } else { 1 };
            let hov_seg = match hover {
                Some(SettingsAction::SetLang(Lang::Ru)) => Some(0),
                Some(SettingsAction::SetLang(Lang::En)) => Some(1),
                _ => None,
            };
            let segs = draw_segmented_control(
                &mut canvas,
                seg_rc,
                &["Русский", "English"],
                active_lang_idx,
                hov_seg,
                f_ui,
                sc(10, scale),
            );
            if segs.len() == 2 {
                local_hits.push(HitZone { rect: segs[0], action: SettingsAction::SetLang(Lang::Ru) });
                local_hits.push(HitZone { rect: segs[1], action: SettingsAction::SetLang(Lang::En) });
            }
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(72, scale),
                s.row_autostart_title,
                s.row_autostart_desc,
                autostart,
                SettingsAction::ToggleAutostart,
                hover,
                f_ui,
                scale,
            );

            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(72, scale),
                s.row_monitoring_title,
                s.row_monitoring_desc,
                !paused,
                SettingsAction::ToggleMonitoring,
                hover,
                f_ui,
                scale,
            );
        }

        SettingsTab::Capture => {
            // Row 1: Output folder
            let row_h = sc(68, scale);
            let btn_h = sc(30, scale);
            let open_w = sc(106, scale);
            let choose_w = sc(96, scale);
            let gap = sc(8, scale);
            let btns_left = cr - open_w - choose_w - gap;

            canvas.draw_text(
                Rect::new(cx, cy + sc(10, scale), btns_left - sc(10, scale), cy + sc(30, scale)),
                s.row_folder_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            let dir_str = out_dir.to_string_lossy().into_owned();
            canvas.draw_text(
                Rect::new(cx, cy + sc(34, scale), btns_left - sc(10, scale), cy + sc(58, scale)),
                &dir_str,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                TEXT_SECONDARY,
            );
            let by = cy + (row_h - btn_h) / 2;
            let choose_rc = Rect::new(btns_left, by, btns_left + choose_w, by + btn_h);
            let open_rc = Rect::new(cr - open_w, by, cr, by + btn_h);
            draw_pill_btn(&mut canvas, choose_rc, s.row_folder_choose, None, true, hover == Some(SettingsAction::ChooseFolder), false, f_ui, scale);
            draw_pill_btn(&mut canvas, open_rc, s.row_folder_open, Some(UiIcon::Folder), false, hover == Some(SettingsAction::OpenFolder), false, f_ui, scale);
            local_hits.push(HitZone { rect: choose_rc, action: SettingsAction::ChooseFolder });
            local_hits.push(HitZone { rect: open_rc, action: SettingsAction::OpenFolder });
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            // Row 2: Toast duration
            let row_h = sc(74, scale);
            let seg_w = sc(250, scale);
            let seg_h = sc(30, scale);
            let text_r = cr - seg_w - sc(12, scale);
            canvas.draw_text(
                Rect::new(cx, cy + sc(10, scale), text_r, cy + sc(30, scale)),
                s.row_toast_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            canvas.draw_text(
                Rect::new(cx, cy + sc(32, scale), text_r, cy + row_h - sc(4, scale)),
                s.row_toast_desc,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );
            let lbl_2 = format!("2{}", s.opt_sec_suffix);
            let lbl_4 = format!("4{}", s.opt_sec_suffix);
            let lbl_6 = format!("6{}", s.opt_sec_suffix);
            let lbl_10 = format!("10{}", s.opt_sec_suffix);
            let vals = [0u32, 2, 4, 6, 10];
            let active_sec = vals.iter().position(|&v| v == notify_secs).unwrap_or(3);
            let hov_sec = match hover {
                Some(SettingsAction::SetToastSec(v)) => vals.iter().position(|&x| x == v),
                _ => None,
            };
            let seg_rc = Rect::new(cr - seg_w, cy + (row_h - seg_h) / 2, cr, cy + (row_h + seg_h) / 2);
            let segs = draw_segmented_control(
                &mut canvas,
                seg_rc,
                &[s.opt_off, &lbl_2, &lbl_4, &lbl_6, &lbl_10],
                active_sec,
                hov_sec,
                f_sm,
                sc(6, scale),
            );
            for (idx, r) in segs.into_iter().enumerate() {
                local_hits.push(HitZone { rect: r, action: SettingsAction::SetToastSec(vals[idx]) });
            }
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            // Row 3: Auto-open editor
            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(62, scale),
                s.row_auto_open_title,
                s.row_auto_open_desc,
                auto_open,
                SettingsAction::ToggleAutoOpen,
                hover,
                f_ui,
                scale,
            );

            // Section 2: Filename Template Builder
            cy += sc(14, scale);
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(16, scale)),
                s.sec_template,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                TEXT_EYEBROW,
            );
            cy += sc(20, scale);
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);
            cy += sc(10, scale);

            // 4 one-click presets
            let preset_h = sc(28, scale);
            let mut px = cx;
            for (idx, &preset) in TEMPLATE_PRESETS.iter().enumerate() {
                let w = Canvas32::measure_text_width(preset, f_sm, 500, true) + sc(20, scale);
                if px + w > cr && px > cx {
                    px = cx;
                    cy += preset_h + sc(6, scale);
                }
                let prc = Rect::new(px, cy, px + w, cy + preset_h);
                let is_active = template.trim() == preset;
                let act = SettingsAction::SetTemplatePreset(idx);
                let is_hov = hover == Some(act);
                let (bg, border, fg) = if is_active {
                    (SEG_ACTIVE_BG, None, SEG_ACTIVE_INK)
                } else {
                    (if is_hov { GLASS_PILL_HOVER } else { GLASS_PILL_BG }, Some(GLASS_RIM), TEXT_PRIMARY)
                };
                canvas.fill_round_rect(prc, (preset_h as f32) * 0.5, Some(bg), border);
                canvas.draw_text(prc, preset, f_sm, if is_active { 500 } else { 400 }, true, TextAlign::Center, false, fg);
                local_hits.push(HitZone { rect: prc, action: act });
                px += w + sc(7, scale);
            }
            cy += preset_h + sc(10, scale);

            // Editable template input box
            let inp_rc = Rect::new(cx, cy, cr, cy + sc(34, scale));
            draw_input_box(
                &mut canvas,
                inp_rc,
                &template,
                s.tpl_placeholder,
                focused == InputFocus::Template,
                hover == Some(SettingsAction::FocusInput(InputFocus::Template)),
                true,
                f_ui,
                scale,
            );
            local_hits.push(HitZone {
                rect: inp_rc,
                action: SettingsAction::FocusInput(InputFocus::Template),
            });
            cy += sc(40, scale);

            // Live preview line
            let sample = ActiveWindowInfo {
                process_name: "chrome".to_string(),
                window_title: "PinShot".to_string(),
                browser_url: Some("https://github.com/88888x88888x88888-ops/pinshot".to_string()),
            };
            let prev_str = format!(
                "{} {}",
                s.tpl_preview_prefix,
                preview_template(&template, &sample, local_now())
            );
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(20, scale)),
                &prev_str,
                f_sm,
                400,
                true,
                TextAlign::Left,
                false,
                ACCENT_DOT,
            );
            cy += sc(26, scale);

            // Clickable token chips
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(18, scale)),
                s.tpl_tokens_hint,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                TEXT_SECONDARY,
            );
            cy += sc(22, scale);

            let chip_h = sc(26, scale);
            let mut tx = cx;
            for (idx, &tok) in TEMPLATE_TOKENS.iter().enumerate() {
                let w = (Canvas32::measure_text_width(tok, f_sm, 400, true) + sc(18, scale)).max(sc(34, scale));
                if tx + w > cr && tx > cx {
                    tx = cx;
                    cy += chip_h + sc(6, scale);
                }
                let crc = Rect::new(tx, cy, tx + w, cy + chip_h);
                let act = SettingsAction::InsertTemplateToken(idx);
                let is_hov = hover == Some(act);
                canvas.fill_round_rect(
                    crc,
                    (chip_h as f32) * 0.5,
                    Some(if is_hov { GLASS_PILL_HOVER } else { GLASS_PILL_BG }),
                    Some(if is_hov { ACCENT_DOT } else { GLASS_DIVIDER }),
                );
                canvas.draw_text(crc, tok, f_sm, 400, true, TextAlign::Center, false, TEXT_PRIMARY);
                local_hits.push(HitZone { rect: crc, action: act });
                tx += w + sc(6, scale);
            }
        }

        SettingsTab::Folders => {
            cy += sc(10, scale);
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(32, scale)),
                s.folders_hint,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );
            cy += sc(38, scale);

            // Input bar: pattern + Pick folder + From recent
            let bar_h = sc(34, scale);
            let recent_w = (Canvas32::measure_text_width(s.btn_from_recent, f_sm, 400, false) + sc(26, scale)).max(sc(112, scale));
            let pick_w = (Canvas32::measure_text_width(s.btn_pick_rule_folder, f_sm, 500, false) + sc(34, scale)).max(sc(102, scale));
            let gap = sc(8, scale);
            let inp_r = cr - recent_w - pick_w - gap * 2;
            let inp_rc = Rect::new(cx, cy, inp_r, cy + bar_h);
            draw_input_box(
                &mut canvas,
                inp_rc,
                &folder_draft,
                s.folders_input_placeholder,
                focused == InputFocus::FolderPattern,
                hover == Some(SettingsAction::FocusInput(InputFocus::FolderPattern)),
                false,
                f_ui,
                scale,
            );
            local_hits.push(HitZone {
                rect: inp_rc,
                action: SettingsAction::FocusInput(InputFocus::FolderPattern),
            });

            let pick_rc = Rect::new(inp_r + gap, cy, inp_r + gap + pick_w, cy + bar_h);
            let pick_disabled = folder_draft.trim().is_empty();
            draw_pill_btn(
                &mut canvas,
                pick_rc,
                s.btn_pick_rule_folder,
                Some(UiIcon::Folder),
                true,
                hover == Some(SettingsAction::PickFolderForRule),
                pick_disabled,
                f_sm,
                scale,
            );
            if !pick_disabled {
                local_hits.push(HitZone {
                    rect: pick_rc,
                    action: SettingsAction::PickFolderForRule,
                });
            }

            let rec_rc = Rect::new(cr - recent_w, cy, cr, cy + bar_h);
            draw_pill_btn(
                &mut canvas,
                rec_rc,
                s.btn_from_recent,
                None,
                false,
                hover == Some(SettingsAction::ToggleFoldersRecentPicker),
                false,
                f_sm,
                scale,
            );
            local_hits.push(HitZone {
                rect: rec_rc,
                action: SettingsAction::ToggleFoldersRecentPicker,
            });
            cy += bar_h + sc(16, scale);

            if show_folders_recent {
                draw_recent_picker(
                    &mut canvas,
                    &mut local_hits,
                    cx,
                    cr,
                    cy,
                    ch - sc(18, scale),
                    &recent_windows,
                    s.recent_picker_title,
                    s.recent_empty,
                    s.btn_back,
                    SettingsAction::ToggleFoldersRecentPicker,
                    SettingsAction::PickRecentForFolder,
                    hover,
                    f_ui,
                    scale,
                );
            } else if folder_rules.is_empty() {
                canvas.draw_text(
                    Rect::new(cx, cy + sc(8, scale), cr, cy + sc(48, scale)),
                    s.folders_empty,
                    f_ui,
                    400,
                    false,
                    TextAlign::Left,
                    true,
                    TEXT_MUTED,
                );
            } else {
                let row_h = sc(50, scale);
                let del_sz = sc(26, scale);
                for (idx, fr) in folder_rules.iter().enumerate() {
                    if cy + row_h > ch - sc(16, scale) {
                        break;
                    }
                    let card = Rect::new(cx, cy, cr, cy + row_h);
                    canvas.fill_round_rect(card, 9.0 * scale, Some(GLASS_PILL_BG), Some(GLASS_DIVIDER));

                    let del_rc = Rect::new(
                        card.right - sc(10, scale) - del_sz,
                        card.top + (row_h - del_sz) / 2,
                        card.right - sc(10, scale),
                        card.top + (row_h + del_sz) / 2,
                    );
                    let act = SettingsAction::RemoveFolderRule(idx);
                    if hover == Some(act) {
                        canvas.fill_round_rect(del_rc, 7.0 * scale, Some(GLASS_HOVER), None);
                    }
                    canvas.draw_icon(
                        UiIcon::Close,
                        (del_rc.left + del_rc.right) as f32 * 0.5,
                        (del_rc.top + del_rc.bottom) as f32 * 0.5,
                        10.0 * scale,
                        if hover == Some(act) { TEXT_TITLE } else { TEXT_SECONDARY },
                    );
                    local_hits.push(HitZone { rect: del_rc, action: act });

                    let tx_r = del_rc.left - sc(10, scale);
                    canvas.draw_text(
                        Rect::new(card.left + sc(12, scale), card.top + sc(6, scale), tx_r, card.top + sc(24, scale)),
                        &fr.pattern,
                        f_ui,
                        500,
                        true,
                        TextAlign::Left,
                        false,
                        TEXT_TITLE,
                    );
                    let dir_txt = fr.folder.to_string_lossy().into_owned();
                    canvas.draw_text(
                        Rect::new(card.left + sc(12, scale), card.top + sc(26, scale), tx_r, card.bottom - sc(4, scale)),
                        &dir_txt,
                        f_sm,
                        400,
                        false,
                        TextAlign::Left,
                        false,
                        TEXT_SECONDARY,
                    );
                    cy += row_h + sc(8, scale);
                }
            }
        }

        SettingsTab::Privacy => {
            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(74, scale),
                s.row_priv_builtin_title,
                s.row_priv_builtin_desc,
                privacy.builtin_preset,
                SettingsAction::TogglePrivacyBuiltin,
                hover,
                f_ui,
                scale,
            );
            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(72, scale),
                s.row_priv_del_os_title,
                s.row_priv_del_os_desc,
                privacy.delete_os_snip,
                SettingsAction::TogglePrivacyDeleteOs,
                hover,
                f_ui,
                scale,
            );
            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(66, scale),
                s.row_priv_toast_title,
                s.row_priv_toast_desc,
                privacy.show_toast,
                SettingsAction::TogglePrivacyToast,
                hover,
                f_ui,
                scale,
            );

            // Section 2: Custom Exclusion Rules
            cy += sc(14, scale);
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(16, scale)),
                s.sec_priv_rules,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                TEXT_EYEBROW,
            );
            cy += sc(20, scale);
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);
            cy += sc(10, scale);

            let bar_h = sc(34, scale);
            let recent_w = (Canvas32::measure_text_width(s.btn_from_recent, f_sm, 400, false) + sc(26, scale)).max(sc(112, scale));
            let add_w = (Canvas32::measure_text_width(s.btn_add_rule, f_sm, 500, false) + sc(34, scale)).max(sc(98, scale));
            let gap = sc(8, scale);
            let inp_r = cr - recent_w - add_w - gap * 2;
            let inp_rc = Rect::new(cx, cy, inp_r, cy + bar_h);
            draw_input_box(
                &mut canvas,
                inp_rc,
                &priv_draft,
                s.priv_input_placeholder,
                focused == InputFocus::PrivacyRule,
                hover == Some(SettingsAction::FocusInput(InputFocus::PrivacyRule)),
                false,
                f_ui,
                scale,
            );
            local_hits.push(HitZone {
                rect: inp_rc,
                action: SettingsAction::FocusInput(InputFocus::PrivacyRule),
            });

            let add_rc = Rect::new(inp_r + gap, cy, inp_r + gap + add_w, cy + bar_h);
            let add_disabled = priv_draft.trim().is_empty();
            draw_pill_btn(
                &mut canvas,
                add_rc,
                s.btn_add_rule,
                Some(UiIcon::Plus),
                true,
                hover == Some(SettingsAction::AddPrivacyRule),
                add_disabled,
                f_sm,
                scale,
            );
            if !add_disabled {
                local_hits.push(HitZone {
                    rect: add_rc,
                    action: SettingsAction::AddPrivacyRule,
                });
            }

            let rec_rc = Rect::new(cr - recent_w, cy, cr, cy + bar_h);
            draw_pill_btn(
                &mut canvas,
                rec_rc,
                s.btn_from_recent,
                None,
                false,
                hover == Some(SettingsAction::TogglePrivacyRecentPicker),
                false,
                f_sm,
                scale,
            );
            local_hits.push(HitZone {
                rect: rec_rc,
                action: SettingsAction::TogglePrivacyRecentPicker,
            });
            cy += bar_h + sc(12, scale);

            if show_privacy_recent {
                draw_recent_picker(
                    &mut canvas,
                    &mut local_hits,
                    cx,
                    cr,
                    cy,
                    ch - sc(16, scale),
                    &recent_windows,
                    s.recent_picker_title,
                    s.recent_empty,
                    s.btn_back,
                    SettingsAction::TogglePrivacyRecentPicker,
                    SettingsAction::PickRecentForPrivacy,
                    hover,
                    f_ui,
                    scale,
                );
            } else if privacy.custom_rules.is_empty() {
                canvas.draw_text(
                    Rect::new(cx, cy + sc(6, scale), cr, cy + sc(48, scale)),
                    s.priv_rules_empty,
                    f_sm,
                    400,
                    false,
                    TextAlign::Left,
                    true,
                    TEXT_MUTED,
                );
            } else {
                let chip_h = sc(28, scale);
                let mut rx = cx;
                for (idx, rule) in privacy.custom_rules.iter().enumerate() {
                    let tw = Canvas32::measure_text_width(rule, f_sm, 400, false);
                    let w = (tw + sc(34, scale)).min(cr - cx);
                    if rx + w > cr && rx > cx {
                        rx = cx;
                        cy += chip_h + sc(7, scale);
                    }
                    if cy + chip_h > ch - sc(14, scale) {
                        break;
                    }
                    let crc = Rect::new(rx, cy, rx + w, cy + chip_h);
                    let act = SettingsAction::RemovePrivacyRule(idx);
                    let is_hov = hover == Some(act);
                    canvas.fill_round_rect(
                        crc,
                        (chip_h as f32) * 0.5,
                        Some(if is_hov { RgbaCol::rgba(239, 68, 68, 52) } else { GLASS_PILL_BG }),
                        Some(if is_hov { RgbaCol::rgba(239, 68, 68, 160) } else { GLASS_RIM }),
                    );
                    canvas.draw_text(
                        Rect::new(crc.left + sc(11, scale), crc.top, crc.right - sc(22, scale), crc.bottom),
                        rule,
                        f_sm,
                        400,
                        false,
                        TextAlign::Left,
                        false,
                        TEXT_PRIMARY,
                    );
                    canvas.draw_icon(
                        UiIcon::Close,
                        (crc.right - sc(13, scale)) as f32,
                        (crc.top + crc.bottom) as f32 * 0.5,
                        8.5 * scale,
                        if is_hov { TEXT_TITLE } else { TEXT_SECONDARY },
                    );
                    local_hits.push(HitZone { rect: crc, action: act });
                    rx += w + sc(7, scale);
                }
            }
        }

        SettingsTab::Editor => {
            // Row 1: Default stroke width (S / M / L)
            let row_h = sc(70, scale);
            let seg_w = sc(136, scale);
            let seg_h = sc(30, scale);
            let text_r = cr - seg_w - sc(16, scale);
            canvas.draw_text(
                Rect::new(cx, cy + sc(12, scale), text_r, cy + sc(32, scale)),
                s.row_stroke_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            canvas.draw_text(
                Rect::new(cx, cy + sc(34, scale), text_r, cy + row_h - sc(4, scale)),
                s.row_stroke_desc,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );
            let seg_rc = Rect::new(cr - seg_w, cy + (row_h - seg_h) / 2, cr, cy + (row_h + seg_h) / 2);
            let hov_st = match hover {
                Some(SettingsAction::SetDefaultStroke(i)) => Some(i as usize),
                _ => None,
            };
            let segs = draw_segmented_control(
                &mut canvas,
                seg_rc,
                &["S", "M", "L"],
                (default_stroke as usize).min(2),
                hov_st,
                f_ui,
                sc(10, scale),
            );
            for (idx, r) in segs.into_iter().enumerate() {
                local_hits.push(HitZone {
                    rect: r,
                    action: SettingsAction::SetDefaultStroke(idx as u8),
                });
            }
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            // Row 2: Overwrite original by default
            draw_toggle_row(
                &mut canvas,
                &mut local_hits,
                cx,
                cr,
                &mut cy,
                sc(70, scale),
                s.row_overwrite_title,
                s.row_overwrite_desc,
                overwrite_orig,
                SettingsAction::ToggleOverwriteOriginal,
                hover,
                f_ui,
                scale,
            );

            // Row 3: Last screenshot
            let row_h = sc(68, scale);
            let btn_w = sc(154, scale);
            let btn_h = sc(30, scale);
            let text_r = cr - btn_w - sc(16, scale);
            canvas.draw_text(
                Rect::new(cx, cy + sc(12, scale), text_r, cy + sc(32, scale)),
                s.row_last_shot_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            let shot_label = last_shot
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or(s.row_last_shot_none);
            canvas.draw_text(
                Rect::new(cx, cy + sc(34, scale), text_r, cy + sc(58, scale)),
                shot_label,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                if last_shot.is_some() { TEXT_SECONDARY } else { TEXT_MUTED },
            );
            let edit_rc = Rect::new(cr - btn_w, cy + (row_h - btn_h) / 2, cr, cy + (row_h + btn_h) / 2);
            draw_pill_btn(
                &mut canvas,
                edit_rc,
                s.toast_btn_edit,
                Some(UiIcon::Pen),
                last_shot.is_some(),
                hover == Some(SettingsAction::EditLast),
                last_shot.is_none(),
                f_ui,
                scale,
            );
            if last_shot.is_some() {
                local_hits.push(HitZone { rect: edit_rc, action: SettingsAction::EditLast });
            }
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            // Section: Editor shortcuts
            cy += sc(16, scale);
            canvas.draw_text(
                Rect::new(cx, cy, cr, cy + sc(16, scale)),
                s.sec_hotkeys,
                f_sm,
                400,
                false,
                TextAlign::Left,
                false,
                TEXT_EYEBROW,
            );
            cy += sc(20, scale);
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            let shortcuts = [
                (s.hk_tools_k, s.hk_tools_v),
                (s.hk_snap_k, s.hk_snap_v),
                (s.hk_undo_k, s.hk_undo_v),
                (s.hk_save_k, s.hk_save_v),
            ];
            let srow_h = sc(32, scale);
            for (k, v) in shortcuts {
                canvas.draw_text(
                    Rect::new(cx, cy, cx + sc(150, scale), cy + srow_h),
                    k,
                    f_sm,
                    400,
                    true,
                    TextAlign::Left,
                    false,
                    TEXT_PRIMARY,
                );
                canvas.draw_text(
                    Rect::new(cx + sc(154, scale), cy, cr, cy + srow_h),
                    v,
                    f_sm,
                    400,
                    false,
                    TextAlign::Left,
                    false,
                    TEXT_SECONDARY,
                );
                cy += srow_h;
                canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);
            }
        }

        SettingsTab::Updates => {
            let row_h = sc(94, scale);
            let btn_w = sc(204, scale);
            let btn_h = sc(34, scale);
            let text_r = cr - btn_w - sc(16, scale);

            let ver_headline = format!("{} — v{}", s.row_version_title, current_version());
            canvas.draw_text(
                Rect::new(cx, cy + sc(18, scale), text_r, cy + sc(38, scale)),
                &ver_headline,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_TITLE,
            );

            let (status_txt, btn_txt, is_checking, is_avail) = match &update_state {
                UpdateState::Idle => (s.upd_idle.to_string(), s.btn_check_updates.to_string(), false, false),
                UpdateState::Checking => (s.upd_checking.to_string(), s.btn_check_updates.to_string(), true, false),
                UpdateState::UpToDate => (s.upd_uptodate.to_string(), s.btn_check_updates.to_string(), false, false),
                UpdateState::Available { version, .. } => (
                    format!("{} (v{version})", s.upd_available),
                    format!("{} v{version}", s.btn_install_update),
                    false,
                    true,
                ),
                UpdateState::Error => (s.upd_error.to_string(), s.btn_check_updates.to_string(), false, false),
            };

            canvas.draw_text(
                Rect::new(cx, cy + sc(44, scale), text_r, cy + row_h - sc(6, scale)),
                &status_txt,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );

            let upd_rc = Rect::new(cr - btn_w, cy + (row_h - btn_h) / 2, cr, cy + (row_h + btn_h) / 2);
            draw_pill_btn(
                &mut canvas,
                upd_rc,
                &btn_txt,
                Some(UiIcon::Refresh),
                is_avail || !is_checking,
                hover == Some(SettingsAction::CheckOrInstallUpdate),
                is_checking,
                f_ui,
                scale,
            );
            if !is_checking {
                local_hits.push(HitZone {
                    rect: upd_rc,
                    action: SettingsAction::CheckOrInstallUpdate,
                });
            }
            cy += row_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);
        }

        SettingsTab::About => {
            let head_h = sc(108, scale);
            let big_ic = sc(48, scale);
            canvas.blit_rgba_rounded(
                Rect::new(cx, cy + sc(18, scale), cx + big_ic, cy + sc(18, scale) + big_ic),
                &icon_44,
                44,
                44,
                11.0 * scale,
                false,
            );
            let tx = cx + big_ic + sc(18, scale);
            canvas.draw_text(
                Rect::new(tx, cy + sc(16, scale), cr, cy + sc(38, scale)),
                &format!("PinShot v{}", current_version()),
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_TITLE,
            );
            canvas.draw_text(
                Rect::new(tx, cy + sc(42, scale), cr, cy + head_h - sc(6, scale)),
                s.about_desc,
                f_sm,
                400,
                false,
                TextAlign::Left,
                true,
                TEXT_SECONDARY,
            );
            cy += head_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            let dev_h = sc(56, scale);
            canvas.draw_text(
                Rect::new(cx, cy, cx + sc(180, scale), cy + dev_h),
                s.row_author_title,
                f_ui,
                500,
                false,
                TextAlign::Left,
                false,
                TEXT_PRIMARY,
            );
            canvas.draw_text(
                Rect::new(cx + sc(180, scale), cy, cr, cy + dev_h),
                "88",
                f_ui,
                400,
                false,
                TextAlign::Right,
                false,
                TEXT_SECONDARY,
            );
            cy += dev_h;
            canvas.fill_rect(Rect::new(cx, cy, cr, cy + 1), GLASS_DIVIDER);

            cy += sc(22, scale);
            let btn_h = sc(34, scale);
            let gh_w = sc(160, scale);
            let gh_rc = Rect::new(cx, cy, cx + gh_w, cy + btn_h);
            draw_pill_btn(&mut canvas, gh_rc, s.about_github, Some(UiIcon::ExternalLink), false, hover == Some(SettingsAction::OpenGithub), false, f_ui, scale);
            local_hits.push(HitZone { rect: gh_rc, action: SettingsAction::OpenGithub });
        }
    }

    {
        let mut ui = state.settings_ui.lock().unwrap();
        ui.titlebar_h = tb_h;
        ui.close_rect = close_rc;
        ui.hits = local_hits;
    }

    canvas.fill_round_rect(
        Rect::new(0, 0, cw, ch),
        12.0 * scale,
        None,
        Some(GLASS_RIM),
    );
    canvas.present(hdc_win);
    EndPaint(hwnd, &ps);
}

fn hit_test_action(ui: &SettingsUiState, x: i32, y: i32) -> Option<SettingsAction> {
    ui.hits.iter().find(|h| h.rect.contains(x, y)).map(|h| h.action)
}

fn commit_privacy_rule_draft(state: &Arc<TrayState>) {
    let draft = {
        let mut ui = state.settings_ui.lock().unwrap();
        std::mem::take(&mut ui.privacy_rule_draft)
    };
    if let Some(norm) = normalize_rule(&draft) {
        {
            let mut p = state.privacy.lock().unwrap();
            p.custom_rules = add_unique_rule(&p.custom_rules, &norm);
        }
        state.save_current_config();
    }
}

unsafe fn prompt_folder_for_pattern(hwnd: Hwnd, state: &Arc<TrayState>, pattern: String) {
    let Some(norm) = normalize_rule(&pattern) else {
        return;
    };
    let title = strings(state.current_lang()).folder_rule_dialog_title;
    if let Some(dir) = pick_folder_dialog(hwnd, title) {
        {
            let mut rules = state.folder_rules.lock().unwrap();
            let low = norm.to_lowercase();
            if let Some(existing) = rules.iter_mut().find(|r| r.pattern.to_lowercase() == low) {
                existing.folder = dir;
            } else {
                rules.push(FolderRule {
                    pattern: norm,
                    folder: dir,
                });
            }
        }
        {
            let mut ui = state.settings_ui.lock().unwrap();
            ui.folder_pattern_draft.clear();
            ui.show_folders_recent = false;
        }
        state.save_current_config();
        InvalidateRect(hwnd, null(), 0);
    }
}

fn filter_input_char(focus: InputFocus, ch: char) -> bool {
    if ch.is_control() {
        return false;
    }
    match focus {
        InputFocus::Template => !matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'),
        InputFocus::FolderPattern | InputFocus::PrivacyRule => ch != '|',
        InputFocus::None => false,
    }
}

fn apply_text_paste(state: &Arc<TrayState>, focus: InputFocus) {
    let Some(clip) = read_text_from_clipboard() else {
        return;
    };
    let clean: String = clip
        .chars()
        .filter(|&c| filter_input_char(focus, c))
        .take(96)
        .collect();
    if clean.is_empty() {
        return;
    }
    match focus {
        InputFocus::Template => {
            let mut tpl = state.filename_template.lock().unwrap();
            let remain = 96usize.saturating_sub(tpl.chars().count());
            tpl.extend(clean.chars().take(remain));
            drop(tpl);
            state.save_current_config();
        }
        InputFocus::FolderPattern => {
            let mut ui = state.settings_ui.lock().unwrap();
            let remain = 80usize.saturating_sub(ui.folder_pattern_draft.chars().count());
            ui.folder_pattern_draft.extend(clean.chars().take(remain));
        }
        InputFocus::PrivacyRule => {
            let mut ui = state.settings_ui.lock().unwrap();
            let remain = 80usize.saturating_sub(ui.privacy_rule_draft.chars().count());
            ui.privacy_rule_draft.extend(clean.chars().take(remain));
        }
        InputFocus::None => {}
    }
}

extern "system" fn settings_wnd_proc(
    hwnd: Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_CLOSE => {
                if let Some(state) = get_state(hwnd) {
                    if state.settings_ui.lock().unwrap().focused_input == InputFocus::Template {
                        state.save_current_config();
                    }
                    state.settings_ui.lock().unwrap().focused_input = InputFocus::None;
                }
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            WM_CHAR => {
                if let Some(state) = get_state(hwnd) {
                    let focus = state.settings_ui.lock().unwrap().focused_input;
                    if focus != InputFocus::None {
                        let code = w_param as u32;
                        if code >= 0x20 {
                            if let Some(ch) = char::from_u32(code) {
                                if filter_input_char(focus, ch) {
                                    match focus {
                                        InputFocus::Template => {
                                            let mut tpl = state.filename_template.lock().unwrap();
                                            if tpl.chars().count() < 96 {
                                                tpl.push(ch);
                                            }
                                        }
                                        InputFocus::FolderPattern => {
                                            let mut ui = state.settings_ui.lock().unwrap();
                                            if ui.folder_pattern_draft.chars().count() < 80 {
                                                ui.folder_pattern_draft.push(ch);
                                            }
                                        }
                                        InputFocus::PrivacyRule => {
                                            let mut ui = state.settings_ui.lock().unwrap();
                                            if ui.privacy_rule_draft.chars().count() < 80 {
                                                ui.privacy_rule_draft.push(ch);
                                            }
                                        }
                                        InputFocus::None => {}
                                    }
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                        }
                        return 0;
                    }
                }
                0
            }
            WM_KEYDOWN => {
                if let Some(state) = get_state(hwnd) {
                    let focus = state.settings_ui.lock().unwrap().focused_input;
                    let ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;

                    if focus != InputFocus::None {
                        if ctrl && w_param == 0x56 /* V */ {
                            apply_text_paste(state, focus);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        match w_param {
                            VK_BACK => {
                                match focus {
                                    InputFocus::Template => {
                                        state.filename_template.lock().unwrap().pop();
                                    }
                                    InputFocus::FolderPattern => {
                                        state.settings_ui.lock().unwrap().folder_pattern_draft.pop();
                                    }
                                    InputFocus::PrivacyRule => {
                                        state.settings_ui.lock().unwrap().privacy_rule_draft.pop();
                                    }
                                    InputFocus::None => {}
                                }
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            VK_RETURN => {
                                match focus {
                                    InputFocus::Template => {
                                        state.settings_ui.lock().unwrap().focused_input = InputFocus::None;
                                        state.save_current_config();
                                    }
                                    InputFocus::PrivacyRule => {
                                        commit_privacy_rule_draft(state);
                                    }
                                    InputFocus::FolderPattern => {
                                        let draft = state.settings_ui.lock().unwrap().folder_pattern_draft.clone();
                                        prompt_folder_for_pattern(hwnd, state, draft);
                                    }
                                    InputFocus::None => {}
                                }
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            VK_ESCAPE => {
                                let was_tpl = focus == InputFocus::Template;
                                state.settings_ui.lock().unwrap().focused_input = InputFocus::None;
                                if was_tpl {
                                    state.save_current_config();
                                }
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            _ => return 0,
                        }
                    }

                    if w_param == VK_ESCAPE {
                        ShowWindow(hwnd, SW_HIDE);
                        return 0;
                    }
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_APP_SETTINGS_REFRESH => {
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_NCHITTEST => {
                let mut pt = Point {
                    x: (l_param & 0xFFFF) as i16 as i32,
                    y: ((l_param >> 16) & 0xFFFF) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                if let Some(state) = get_state(hwnd) {
                    let ui = state.settings_ui.lock().unwrap();
                    if pt.y >= 0 && pt.y < ui.titlebar_h && !ui.close_rect.contains(pt.x, pt.y) {
                        return HTCAPTION;
                    }
                }
                HTCLIENT
            }
            WM_SETCURSOR => {
                if (l_param & 0xFFFF) == 1 {
                    if let Some(state) = get_state(hwnd) {
                        let hov = state.settings_ui.lock().unwrap().hover_action;
                        match hov {
                            Some(SettingsAction::FocusInput(_)) => SetCursor(load_ibeam_cursor()),
                            Some(_) => SetCursor(load_hand_cursor()),
                            None => SetCursor(load_arrow_cursor()),
                        };
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_MOUSEMOVE => {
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
                    let mut ui = state.settings_ui.lock().unwrap();
                    let next = hit_test_action(&ui, x, y);
                    if ui.hover_action != next {
                        ui.hover_action = next;
                        drop(ui);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(state) = get_state(hwnd) {
                    let mut ui = state.settings_ui.lock().unwrap();
                    if ui.hover_action.is_some() {
                        ui.hover_action = None;
                        drop(ui);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = get_state(hwnd) {
                    let x = (l_param & 0xFFFF) as i16 as i32;
                    let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                    let action = {
                        let ui = state.settings_ui.lock().unwrap();
                        hit_test_action(&ui, x, y)
                    };

                    // Clicking outside an input unfocuses it (and persists any pending template edits)
                    if !matches!(
                        action,
                        Some(SettingsAction::FocusInput(_)) | Some(SettingsAction::InsertTemplateToken(_))
                    ) {
                        let was_tpl = {
                            let mut ui = state.settings_ui.lock().unwrap();
                            let t = ui.focused_input == InputFocus::Template;
                            ui.focused_input = InputFocus::None;
                            t
                        };
                        if was_tpl {
                            state.save_current_config();
                        }
                    }

                    if let Some(act) = action {
                        match act {
                            SettingsAction::Close => {
                                ShowWindow(hwnd, SW_HIDE);
                            }
                            SettingsAction::Tab(t) => {
                                let mut ui = state.settings_ui.lock().unwrap();
                                ui.active_tab = t;
                                ui.show_folders_recent = false;
                                ui.show_privacy_recent = false;
                                drop(ui);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::SetLang(lang) => {
                                state.set_lang(lang);
                            }
                            SettingsAction::ToggleAutostart => {
                                let cur = is_autostart_enabled();
                                let _ = set_autostart_enabled(!cur);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::ToggleMonitoring => {
                                let prev = state.paused.load(Ordering::Relaxed);
                                state.paused.store(!prev, Ordering::Relaxed);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::ChooseFolder => {
                                let title = strings(state.current_lang()).folder_dialog_title;
                                if let Some(dir) = pick_folder_dialog(hwnd, title) {
                                    *state.output_dir.lock().unwrap() = Some(dir);
                                    state.save_current_config();
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            SettingsAction::OpenFolder => {
                                open_shell_target(&state.effective_output_dir().to_string_lossy());
                            }
                            SettingsAction::SetToastSec(sec) => {
                                state.notify_seconds.store(sec, Ordering::Relaxed);
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::ToggleAutoOpen => {
                                let prev = state.auto_open_editor.load(Ordering::Relaxed);
                                state.auto_open_editor.store(!prev, Ordering::Relaxed);
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::FocusInput(f) => {
                                state.settings_ui.lock().unwrap().focused_input = f;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::SetTemplatePreset(idx) => {
                                if let Some(&preset) = TEMPLATE_PRESETS.get(idx) {
                                    *state.filename_template.lock().unwrap() = preset.to_string();
                                    state.save_current_config();
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            SettingsAction::InsertTemplateToken(idx) => {
                                if let Some(&tok) = TEMPLATE_TOKENS.get(idx) {
                                    let mut tpl = state.filename_template.lock().unwrap();
                                    *tpl = append_template_token(&tpl, tok);
                                    drop(tpl);
                                    state.settings_ui.lock().unwrap().focused_input = InputFocus::Template;
                                    state.save_current_config();
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            SettingsAction::PickFolderForRule => {
                                let draft = state.settings_ui.lock().unwrap().folder_pattern_draft.clone();
                                prompt_folder_for_pattern(hwnd, state, draft);
                            }
                            SettingsAction::ToggleFoldersRecentPicker => {
                                let snap = state.recent_windows.lock().unwrap().clone();
                                let mut ui = state.settings_ui.lock().unwrap();
                                ui.show_folders_recent = !ui.show_folders_recent;
                                if ui.show_folders_recent {
                                    ui.recent_snapshot = snap;
                                }
                                drop(ui);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::PickRecentForFolder(idx) => {
                                let pat = state
                                    .settings_ui
                                    .lock()
                                    .unwrap()
                                    .recent_snapshot
                                    .get(idx)
                                    .map(|e| e.suggested_rule());
                                if let Some(p) = pat {
                                    state.settings_ui.lock().unwrap().folder_pattern_draft = p.clone();
                                    prompt_folder_for_pattern(hwnd, state, p);
                                }
                            }
                            SettingsAction::RemoveFolderRule(idx) => {
                                {
                                    let mut rules = state.folder_rules.lock().unwrap();
                                    if idx < rules.len() {
                                        rules.remove(idx);
                                    }
                                }
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::TogglePrivacyBuiltin => {
                                {
                                    let mut p = state.privacy.lock().unwrap();
                                    p.builtin_preset = !p.builtin_preset;
                                }
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::TogglePrivacyDeleteOs => {
                                {
                                    let mut p = state.privacy.lock().unwrap();
                                    p.delete_os_snip = !p.delete_os_snip;
                                    p.policy_decided = true;
                                }
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::TogglePrivacyToast => {
                                {
                                    let mut p = state.privacy.lock().unwrap();
                                    p.show_toast = !p.show_toast;
                                    p.policy_decided = true;
                                }
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::AddPrivacyRule => {
                                commit_privacy_rule_draft(state);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::TogglePrivacyRecentPicker => {
                                let snap = state.recent_windows.lock().unwrap().clone();
                                let mut ui = state.settings_ui.lock().unwrap();
                                ui.show_privacy_recent = !ui.show_privacy_recent;
                                if ui.show_privacy_recent {
                                    ui.recent_snapshot = snap;
                                }
                                drop(ui);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::PickRecentForPrivacy(idx) => {
                                let pat = state
                                    .settings_ui
                                    .lock()
                                    .unwrap()
                                    .recent_snapshot
                                    .get(idx)
                                    .map(|e| e.suggested_rule());
                                if let Some(p) = pat {
                                    {
                                        let mut priv_cfg = state.privacy.lock().unwrap();
                                        priv_cfg.custom_rules =
                                            add_unique_rule(&priv_cfg.custom_rules, &p);
                                    }
                                    state.settings_ui.lock().unwrap().show_privacy_recent = false;
                                    state.save_current_config();
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                            SettingsAction::RemovePrivacyRule(idx) => {
                                {
                                    let mut priv_cfg = state.privacy.lock().unwrap();
                                    priv_cfg.custom_rules = remove_rule_at(&priv_cfg.custom_rules, idx);
                                }
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::SetDefaultStroke(idx) => {
                                state.default_stroke.store(idx.min(2), Ordering::Relaxed);
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::ToggleOverwriteOriginal => {
                                let prev = state.overwrite_original.load(Ordering::Relaxed);
                                state.overwrite_original.store(!prev, Ordering::Relaxed);
                                state.save_current_config();
                                InvalidateRect(hwnd, null(), 0);
                            }
                            SettingsAction::EditLast => {
                                state.open_last_editor();
                            }
                            SettingsAction::CheckOrInstallUpdate => {
                                state.trigger_update_check();
                            }
                            SettingsAction::OpenGithub => {
                                open_shell_target("https://github.com/88888x88888x88888-ops/pinshot");
                            }
                        }
                    } else {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_PAINT => {
                if let Some(state) = get_state(hwnd) {
                    paint_settings(hwnd, state);
                }
                0
            }
            WM_DESTROY => {
                let ptr = crate::tray::get_raw_userdata(hwnd);
                if ptr != 0 {
                    let state_ref = &*(ptr as *const Arc<TrayState>);
                    *state_ref.settings_hwnd.lock().unwrap() = 0;
                    SetWindowLongPtrW(hwnd, -21, 0);
                    drop(Box::from_raw(ptr as *mut Arc<TrayState>));
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::append_template_token;

    #[test]
    fn appends_template_tokens_with_smart_separators() {
        assert_eq!(append_template_token("", "{site}"), "{site}");
        assert_eq!(append_template_token("{site}", "{date}"), "{site}_{date}");
        assert_eq!(append_template_token("{app}", "/"), "{app}/");
        assert_eq!(append_template_token("{app}/", "{site}"), "{app}/{site}");
        assert_eq!(append_template_token("{app}/", "/"), "{app}/");
        assert_eq!(append_template_token("{site}-", "{time}"), "{site}-{time}");
    }
}
