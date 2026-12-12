//! First-use Frosted Translucent Acrylic modal dialog asking the user how PinShot
//! should handle matched private windows (banks, Gosuslugi, password managers, incognito).

#![cfg(windows)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;

use crate::glass::{
    apply_frosted_backdrop, Canvas32, Rect, RgbaCol, TextAlign, UiIcon, ACCENT_DOT,
    GLASS_ACTIVE_PILL, GLASS_BASE, GLASS_DIVIDER, GLASS_HOVER, GLASS_PILL_BG, GLASS_RIM,
    SEG_ACTIVE_BG, SEG_ACTIVE_INK, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TITLE,
};
use crate::i18n::{strings, Lang};
use crate::privacy::{PrivacyCategory, PrivacyMatch};
use crate::tray::{get_state, remove_file_with_retry, TrayState};
use crate::win32::{load_arrow_cursor, load_hand_cursor, to_wide};

pub const PRIVACY_PROMPT_CLASS: &str = "PinShotPrivacyPromptClass";

const PROMPT_W: i32 = 548;
const PROMPT_H: i32 = 418;
const TITLEBAR_H: i32 = 44;

const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCHITTEST: u32 = 0x0084;
const WM_KEYDOWN: u32 = 0x0100;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSELEAVE: u32 = 0x02A3;

const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const VK_ESCAPE: usize = 0x1B;
const VK_RETURN: usize = 0x0D;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PromptAction {
    Close,
    SelectClipOnly,
    SelectStrictDelete,
    ToggleToast,
    Confirm,
}

#[derive(Clone)]
struct HitZone {
    rect: Rect,
    action: PromptAction,
}

pub struct PrivacyPromptState {
    pub is_open: bool,
    pub matched: Option<PrivacyMatch>,
    pub pending_os_snip_paths: Vec<PathBuf>,
    pub selected_delete_os_snip: bool,
    pub selected_show_toast: bool,
    hover: Option<PromptAction>,
    hits: Vec<HitZone>,
    close_rect: Rect,
    titlebar_h: i32,
}

impl Default for PrivacyPromptState {
    fn default() -> Self {
        Self {
            is_open: false,
            matched: None,
            pending_os_snip_paths: Vec::new(),
            selected_delete_os_snip: false,
            selected_show_toast: true,
            hover: None,
            hits: Vec::new(),
            close_rect: Rect::new(0, 0, 0, 0),
            titlebar_h: TITLEBAR_H,
        }
    }
}

pub fn category_label(lang: Lang, cat: PrivacyCategory) -> &'static str {
    let s = strings(lang);
    match cat {
        PrivacyCategory::Bank => s.cat_bank,
        PrivacyCategory::Gov => s.cat_gov,
        PrivacyCategory::PasswordManager => s.cat_password,
        PrivacyCategory::Incognito => s.cat_incognito,
        PrivacyCategory::Custom => s.cat_custom,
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

pub unsafe fn register_privacy_prompt_class(h_inst: Hinstance) {
    let cls = to_wide(PRIVACY_PROMPT_CLASS);
    let wc = WndClassW {
        style: 0,
        lpfn_wnd_proc: privacy_prompt_wnd_proc,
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

pub unsafe fn open_privacy_prompt(state: &Arc<TrayState>) {
    let mut hwnd = *state.privacy_prompt_hwnd.lock().unwrap() as Hwnd;
    if hwnd.is_null() {
        let h_inst = GetModuleHandleW(null());
        register_privacy_prompt_class(h_inst);
        let cls = to_wide(PRIVACY_PROMPT_CLASS);
        let title = to_wide("PinShot — Privacy");
        hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            100,
            100,
            PROMPT_W,
            PROMPT_H,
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
        *state.privacy_prompt_hwnd.lock().unwrap() = hwnd as isize;
        apply_frosted_backdrop(hwnd);
    }

    {
        let mut pr = state.privacy_prompt.lock().unwrap();
        pr.is_open = true;
        pr.hover = None;
    }

    let scale = dpi_scale(hwnd);
    let ww = sc(PROMPT_W, scale);
    let wh = sc(PROMPT_H, scale);
    let mut work = Rect::new(0, 0, 1920, 1040);
    SystemParametersInfoW(0x0030, 0, &mut work as *mut Rect as *mut c_void, 0);
    let wx = work.left + (work.width() - ww) / 2;
    let wy = work.top + (work.height() - wh) / 2;

    SetWindowPos(hwnd, (-1isize) as Hwnd, wx, wy, ww, wh, 0x0040);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    InvalidateRect(hwnd, null(), 0);
}

fn draw_option_card(
    canvas: &mut Canvas32,
    rc: Rect,
    title: &str,
    desc: &str,
    selected: bool,
    hovered: bool,
    scale: f32,
) {
    let bg = if selected {
        GLASS_ACTIVE_PILL
    } else if hovered {
        GLASS_HOVER
    } else {
        GLASS_PILL_BG
    };
    let border = if selected {
        ACCENT_DOT
    } else {
        GLASS_RIM
    };
    canvas.fill_round_rect(rc, 10.0 * scale, Some(bg), Some(border));

    // Radio circle on left
    let r_cx = (rc.left + sc(22, scale)) as f32;
    let r_cy = (rc.top + rc.bottom) as f32 * 0.5;
    let outer_r = 8.0 * scale;
    canvas.fill_circle(
        r_cx,
        r_cy,
        outer_r,
        Some(if selected { ACCENT_DOT } else { RgbaCol::rgba(255, 255, 255, 18) }),
        Some(if selected { ACCENT_DOT } else { GLASS_RIM }),
    );
    if selected {
        canvas.draw_icon(UiIcon::Check, r_cx, r_cy, 10.0 * scale, SEG_ACTIVE_INK);
    }

    let tx = rc.left + sc(42, scale);
    let tr = rc.right - sc(14, scale);
    canvas.draw_text(
        Rect::new(tx, rc.top + sc(10, scale), tr, rc.top + sc(30, scale)),
        title,
        sc(13, scale),
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );
    canvas.draw_text(
        Rect::new(tx, rc.top + sc(32, scale), tr, rc.bottom - sc(8, scale)),
        desc,
        sc(12, scale),
        400,
        false,
        TextAlign::Left,
        true,
        TEXT_SECONDARY,
    );
}

unsafe fn hide_prompt(hwnd: Hwnd, state: &Arc<TrayState>) {
    {
        let mut pr = state.privacy_prompt.lock().unwrap();
        pr.is_open = false;
        pr.hover = None;
    }
    ShowWindow(hwnd, SW_HIDE);
}

unsafe fn commit_choice(hwnd: Hwnd, state: &Arc<TrayState>) {
    let (delete_os, show_toast, pending_paths) = {
        let mut pr = state.privacy_prompt.lock().unwrap();
        pr.is_open = false;
        pr.hover = None;
        (
            pr.selected_delete_os_snip,
            pr.selected_show_toast,
            std::mem::take(&mut pr.pending_os_snip_paths),
        )
    };
    {
        let mut priv_cfg = state.privacy.lock().unwrap();
        priv_cfg.delete_os_snip = delete_os;
        priv_cfg.show_toast = show_toast;
        priv_cfg.policy_decided = true;
    }
    state.save_current_config();
    state.refresh_settings_window();

    if delete_os && !pending_paths.is_empty() {
        std::thread::spawn(move || {
            for p in pending_paths {
                remove_file_with_retry(&p);
            }
        });
    }

    ShowWindow(hwnd, SW_HIDE);
}

unsafe fn paint_prompt(hwnd: Hwnd, state: &Arc<TrayState>) {
    let mut ps = PaintStruct {
        hdc: null_mut(),
        f_erase: 0,
        rc_paint: Rect::new(0, 0, 0, 0),
        f_restore: 0,
        f_inc_update: 0,
        rgb_reserved: [0; 32],
    };
    let hdc = BeginPaint(hwnd, &mut ps);

    let mut rc = Rect::new(0, 0, 0, 0);
    GetClientRect(hwnd, &mut rc);
    let cw = rc.width().max(1);
    let ch = rc.height().max(1);
    {
        let mut pr = state.privacy_prompt.lock().unwrap();
        pr.is_open = true;
        pr.hover = None;
    }

    let scale = dpi_scale(hwnd);
    let lang = state.current_lang();
    let s = strings(lang);

    let (hover, sel_del, sel_toast, matched) = {
        let pr = state.privacy_prompt.lock().unwrap();
        (
            pr.hover,
            pr.selected_delete_os_snip,
            pr.selected_show_toast,
            pr.matched.clone(),
        )
    };
    let tb_h = sc(TITLEBAR_H, scale);
    let mut local_hits: Vec<HitZone> = Vec::with_capacity(6);

    let mut canvas = Canvas32::new(cw, ch, GLASS_BASE);
    canvas.fill_rect(Rect::new(0, tb_h, cw, tb_h + 1), GLASS_DIVIDER);

    // Titlebar
    canvas.draw_icon(
        UiIcon::Shield,
        sc(26, scale) as f32,
        (tb_h as f32) * 0.5,
        16.0 * scale,
        ACCENT_DOT,
    );
    canvas.draw_text(
        Rect::new(sc(44, scale), 0, cw - sc(48, scale), tb_h),
        s.modal_priv_title,
        sc(14, scale),
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );

    let close_sz = sc(28, scale);
    let close_rc = Rect::new(
        cw - sc(10, scale) - close_sz,
        (tb_h - close_sz) / 2,
        cw - sc(10, scale),
        (tb_h + close_sz) / 2,
    );
    if hover == Some(PromptAction::Close) {
        canvas.fill_round_rect(close_rc, 7.0 * scale, Some(GLASS_HOVER), None);
    }
    canvas.draw_icon(
        UiIcon::Close,
        (close_rc.left + close_rc.right) as f32 * 0.5,
        (close_rc.top + close_rc.bottom) as f32 * 0.5,
        11.0 * scale,
        TEXT_PRIMARY,
    );
    local_hits.push(HitZone {
        rect: close_rc,
        action: PromptAction::Close,
    });

    let pad = sc(22, scale);
    let mut y = tb_h + sc(14, scale);

    // Detected badge
    if let Some(m) = matched {
        let cat = category_label(lang, m.category);
        let badge_txt = format!("{} {} ({})", s.modal_priv_detected, m.trigger, cat);
        let badge_rc = Rect::new(pad, y, cw - pad, y + sc(30, scale));
        canvas.fill_round_rect(
            badge_rc,
            8.0 * scale,
            Some(RgbaCol::rgba(34, 197, 94, 30)),
            Some(RgbaCol::rgba(34, 197, 94, 95)),
        );
        canvas.draw_text(
            Rect::new(badge_rc.left + sc(12, scale), badge_rc.top, badge_rc.right - sc(10, scale), badge_rc.bottom),
            &badge_txt,
            sc(13, scale),
            500,
            false,
            TextAlign::Left,
            false,
            TEXT_TITLE,
        );
        y += sc(38, scale);
    }

    canvas.draw_text(
        Rect::new(pad, y, cw - pad, y + sc(38, scale)),
        s.modal_priv_sub,
        sc(13, scale),
        400,
        false,
        TextAlign::Left,
        true,
        TEXT_SECONDARY,
    );
    y += sc(44, scale);

    // Option 1: Clipboard only
    let card_h = sc(74, scale);
    let card1 = Rect::new(pad, y, cw - pad, y + card_h);
    draw_option_card(
        &mut canvas,
        card1,
        s.modal_opt_clip_title,
        s.modal_opt_clip_desc,
        !sel_del,
        hover == Some(PromptAction::SelectClipOnly),
        scale,
    );
    local_hits.push(HitZone {
        rect: card1,
        action: PromptAction::SelectClipOnly,
    });
    y += card_h + sc(10, scale);

    // Option 2: Strict delete Windows Snipping Tool file
    let card2 = Rect::new(pad, y, cw - pad, y + card_h);
    draw_option_card(
        &mut canvas,
        card2,
        s.modal_opt_strict_title,
        s.modal_opt_strict_desc,
        sel_del,
        hover == Some(PromptAction::SelectStrictDelete),
        scale,
    );
    local_hits.push(HitZone {
        rect: card2,
        action: PromptAction::SelectStrictDelete,
    });
    y += card_h + sc(14, scale);

    // Toast toggle row
    let sw_w = sc(42, scale);
    let sw_h = sc(24, scale);
    let row_h = sc(34, scale);
    canvas.draw_text(
        Rect::new(pad, y, cw - pad - sw_w - sc(12, scale), y + row_h),
        s.modal_opt_toast,
        sc(13, scale),
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_PRIMARY,
    );
    let sw_rc = Rect::new(cw - pad - sw_w, y + (row_h - sw_h) / 2, cw - pad, y + (row_h + sw_h) / 2);
    canvas.draw_toggle_switch(sw_rc, sel_toast, hover == Some(PromptAction::ToggleToast));
    local_hits.push(HitZone {
        rect: Rect::new(pad, y, cw - pad, y + row_h),
        action: PromptAction::ToggleToast,
    });

    // Footer + Confirm button
    let btn_h = sc(34, scale);
    let btn_w = (Canvas32::measure_text_width(s.modal_btn_save, sc(13, scale), 500, false) + sc(36, scale))
        .max(sc(146, scale));
    let foot_y = ch - sc(18, scale) - btn_h;
    canvas.draw_text(
        Rect::new(pad, foot_y, cw - pad - btn_w - sc(12, scale), foot_y + btn_h),
        s.modal_footer_note,
        sc(11, scale),
        400,
        false,
        TextAlign::Left,
        true,
        TEXT_MUTED,
    );
    let confirm_rc = Rect::new(cw - pad - btn_w, foot_y, cw - pad, foot_y + btn_h);
    let confirm_bg = if hover == Some(PromptAction::Confirm) {
        RgbaCol::rgba(255, 255, 255, 255)
    } else {
        SEG_ACTIVE_BG
    };
    canvas.fill_round_rect(confirm_rc, (btn_h as f32) * 0.5, Some(confirm_bg), None);
    canvas.draw_text(
        confirm_rc,
        s.modal_btn_save,
        sc(13, scale),
        500,
        false,
        TextAlign::Center,
        false,
        SEG_ACTIVE_INK,
    );
    local_hits.push(HitZone {
        rect: confirm_rc,
        action: PromptAction::Confirm,
    });

    {
        let mut pr = state.privacy_prompt.lock().unwrap();
        pr.titlebar_h = tb_h;
        pr.close_rect = close_rc;
        pr.hits = local_hits;
    }

    canvas.fill_round_rect(Rect::new(0, 0, cw, ch), 12.0 * scale, None, Some(GLASS_RIM));
    canvas.present(hdc);
    EndPaint(hwnd, &ps);
}

extern "system" fn privacy_prompt_wnd_proc(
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
                    hide_prompt(hwnd, state);
                } else {
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_KEYDOWN => {
                if w_param == VK_ESCAPE {
                    if let Some(state) = get_state(hwnd) {
                        hide_prompt(hwnd, state);
                    } else {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    return 0;
                }
                if w_param == VK_RETURN {
                    if let Some(state) = get_state(hwnd) {
                        commit_choice(hwnd, state);
                    }
                    return 0;
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_NCHITTEST => {
                let mut pt = Point {
                    x: (l_param & 0xFFFF) as i16 as i32,
                    y: ((l_param >> 16) & 0xFFFF) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                if let Some(state) = get_state(hwnd) {
                    let pr = state.privacy_prompt.lock().unwrap();
                    if pt.y >= 0 && pt.y < pr.titlebar_h && !pr.close_rect.contains(pt.x, pt.y) {
                        return HTCAPTION;
                    }
                }
                HTCLIENT
            }
            WM_SETCURSOR => {
                if (l_param & 0xFFFF) == 1 {
                    if let Some(state) = get_state(hwnd) {
                        let hov = state.privacy_prompt.lock().unwrap().hover;
                        if hov.is_some() {
                            SetCursor(load_hand_cursor());
                        } else {
                            SetCursor(load_arrow_cursor());
                        }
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
                    let mut pr = state.privacy_prompt.lock().unwrap();
                    let next = pr.hits.iter().find(|h| h.rect.contains(x, y)).map(|h| h.action);
                    if pr.hover != next {
                        pr.hover = next;
                        drop(pr);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(state) = get_state(hwnd) {
                    let mut pr = state.privacy_prompt.lock().unwrap();
                    if pr.hover.is_some() {
                        pr.hover = None;
                        drop(pr);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = get_state(hwnd) {
                    let x = (l_param & 0xFFFF) as i16 as i32;
                    let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
                    let act = {
                        let pr = state.privacy_prompt.lock().unwrap();
                        pr.hits.iter().find(|h| h.rect.contains(x, y)).map(|h| h.action)
                    };
                    if let Some(action) = act {
                        match action {
                            PromptAction::Close => {
                                hide_prompt(hwnd, state);
                            }
                            PromptAction::SelectClipOnly => {
                                state.privacy_prompt.lock().unwrap().selected_delete_os_snip = false;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            PromptAction::SelectStrictDelete => {
                                state.privacy_prompt.lock().unwrap().selected_delete_os_snip = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            PromptAction::ToggleToast => {
                                let mut pr = state.privacy_prompt.lock().unwrap();
                                pr.selected_show_toast = !pr.selected_show_toast;
                                drop(pr);
                                InvalidateRect(hwnd, null(), 0);
                            }
                            PromptAction::Confirm => {
                                commit_choice(hwnd, state);
                            }
                        }
                    }
                }
                0
            }
            WM_PAINT => {
                if let Some(state) = get_state(hwnd) {
                    paint_prompt(hwnd, state);
                }
                0
            }
            WM_DESTROY => {
                let ptr = crate::tray::get_raw_userdata(hwnd);
                if ptr != 0 {
                    let state_ref = &*(ptr as *const Arc<TrayState>);
                    *state_ref.privacy_prompt_hwnd.lock().unwrap() = 0;
                    state_ref.privacy_prompt.lock().unwrap().is_open = false;
                    SetWindowLongPtrW(hwnd, -21, 0);
                    drop(Box::from_raw(ptr as *mut Arc<TrayState>));
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}
