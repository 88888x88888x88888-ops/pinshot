//! Frameless Frosted Translucent Glass annotation editor for PinShot.

#![cfg(windows)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;

use crate::annotations::{snap_endpoint, Annotation, EditorDocument, RgbColor, Tool};
use crate::clipboard::copy_image_to_clipboard;
use crate::glass::{
    apply_frosted_backdrop, draw_segmented_control, Canvas32, Rect, RgbaCol, TextAlign, UiIcon,
    ACCENT_DOT, GLASS_BASE, GLASS_DIVIDER, GLASS_HOVER, GLASS_PILL_BG, GLASS_PILL_HOVER, GLASS_RIM,
    GLASS_SIDEBAR, SEG_ACTIVE_BG, SEG_ACTIVE_INK, SEG_TRACK, TEXT_EYEBROW, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, TEXT_TITLE,
};
use crate::i18n::{strings, Lang};
use crate::icon::render_master_icon_rgba;
use crate::renamer::build_annotated_path;
use crate::win32::{load_arrow_cursor, load_cross_cursor, load_hand_cursor, to_wide};

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hdc = *mut c_void;
type Hmenu = *mut c_void;

const TITLEBAR_H: i32 = 38;
const TOOLBAR_H: i32 = 48;
const STATUS_H: i32 = 30;
const CANVAS_PAD: i32 = 16;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSELEAVE: u32 = 0x02A3;

const WS_POPUP: u32 = 0x8000_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;

const GWLP_USERDATA: i32 = -21;
const SW_MINIMIZE: i32 = 6;
const SW_MAXIMIZE: i32 = 3;
const SW_RESTORE: i32 = 9;

const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const HTLEFT: isize = 10;
const HTRIGHT: isize = 11;
const HTTOP: isize = 12;
const HTTOPLEFT: isize = 13;
const HTTOPRIGHT: isize = 14;
const HTBOTTOM: isize = 15;
const HTBOTTOMLEFT: isize = 16;
const HTBOTTOMRIGHT: isize = 17;

const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_ESCAPE: usize = 0x1B;

const SPI_GETWORKAREA: u32 = 0x0030;
const SM_CXFRAME: i32 = 32;
const SM_CYFRAME: i32 = 33;
const SM_CXPADDEDBORDER: i32 = 92;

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
struct NcCalcSizeParams {
    rgrc: [Rect; 3],
    lppos: *mut c_void,
}

#[repr(C)]
struct MinMaxInfo {
    pt_reserved: Point,
    pt_max_size: Point,
    pt_max_position: Point,
    pt_min_track_size: Point,
    pt_max_track_size: Point,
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
    fn DestroyWindow(h_wnd: Hwnd) -> i32;
    fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
    fn IsZoomed(h_wnd: Hwnd) -> i32;
    fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
    fn GetClientRect(h_wnd: Hwnd, lp_rect: *mut Rect) -> i32;
    fn ScreenToClient(h_wnd: Hwnd, lp_point: *mut Point) -> i32;
    fn InvalidateRect(h_wnd: Hwnd, lp_rect: *const Rect, b_erase: i32) -> i32;
    fn BeginPaint(h_wnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(h_wnd: Hwnd, lp_paint: *const PaintStruct) -> i32;
    fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
    fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
    fn SetCapture(h_wnd: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> i32;
    fn GetKeyState(n_virt_key: i32) -> i16;
    fn SetCursor(h_cursor: *mut c_void) -> *mut c_void;
    fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut c_void, f_win_ini: u32) -> i32;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn LoadIconW(h_inst: Hinstance, name: *const u16) -> *mut c_void;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetCursorPos(lp_point: *mut Point) -> i32;
    fn TrackMouseEvent(lp_event_track: *mut TrackMouseEvent) -> i32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UiAction {
    WinMin,
    WinMax,
    WinClose,
    Tool(Tool),
    Color(usize),
    Stroke(usize),
    Undo,
    Redo,
    CopyOnly,
    ToggleOverwrite,
    SaveAndCopy,
}

struct HitButton {
    rect: Rect,
    action: UiAction,
}

#[derive(Clone)]
pub enum EditorOutcome {
    SavedAndCopied {
        annotated_path: PathBuf,
        clipboard_seq: u32,
    },
    OverwrittenAndCopied {
        path: PathBuf,
        clipboard_seq: u32,
    },
    CopiedOnly {
        clipboard_seq: u32,
    },
}

struct EditorState {
    original_path: PathBuf,
    file_name: String,
    lang: Lang,
    doc: EditorDocument,
    cached_rgba: Vec<u8>,
    dirty: bool,
    master_icon_36: Vec<u8>,

    tool: Tool,
    color_idx: usize,
    saved_draw_color_idx: usize,
    stroke_idx: usize, // 0 = 1.4, 1 = 2.4, 2 = 3.8
    overwrite_original: bool,

    dragging: bool,
    drag_start: (f32, f32),
    live_preview: Option<Annotation>,
    active_text: Option<((f32, f32), String)>,

    titlebar_h: i32,
    toolbar_rect: Rect,
    canvas_rect: Rect,
    buttons: Vec<HitButton>,
    hover_action: Option<UiAction>,

    on_outcome: Arc<dyn Fn(EditorOutcome) + Send + Sync>,
}

impl EditorState {
    /// Halved stroke widths (2x thinner than v1.0.0) for crisp annotations.
    fn stroke_width(&self) -> f32 {
        match self.stroke_idx {
            0 => 1.4,
            1 => 2.4,
            _ => 3.8,
        }
    }

    fn select_tool(&mut self, next: Tool) {
        if next == Tool::Redact && self.tool != Tool::Redact {
            self.saved_draw_color_idx = self.color_idx;
            self.color_idx = RgbColor::INK_BLACK_IDX;
        } else if self.tool == Tool::Redact
            && next != Tool::Redact
            && self.color_idx == RgbColor::INK_BLACK_IDX
        {
            self.color_idx = self.saved_draw_color_idx;
        }
        self.tool = next;
    }

    fn current_color(&self) -> RgbColor {
        RgbColor::PALETTE[self.color_idx.min(RgbColor::PALETTE.len() - 1)]
    }

    fn rebuild_cache_if_needed(&mut self) {
        if !self.dirty {
            return;
        }
        let text_preview = self.active_text.as_ref().map(|&(pos, ref txt)| {
            let font_size = match self.stroke_idx {
                0 => 16.0,
                1 => 21.0,
                _ => 28.0,
            };
            Annotation::Text {
                x: pos.0,
                y: pos.1,
                text: format!("{txt}|"),
                color: self.current_color(),
                font_size,
            }
        });
        let preview = self.live_preview.as_ref().or(text_preview.as_ref());
        let img = self.doc.render(preview);
        self.cached_rgba = img.into_raw();
        self.dirty = false;
    }

    fn client_to_image(&self, cx: i32, cy: i32) -> (f32, f32) {
        let cw = self.canvas_rect.width().max(1) as f32;
        let ch = self.canvas_rect.height().max(1) as f32;
        let iw = self.doc.base.width() as f32;
        let ih = self.doc.base.height() as f32;
        let ix = ((cx - self.canvas_rect.left) as f32 / cw * iw).clamp(0.0, (iw - 1.0).max(0.0));
        let iy = ((cy - self.canvas_rect.top) as f32 / ch * ih).clamp(0.0, (ih - 1.0).max(0.0));
        (ix, iy)
    }

    fn commit_active_text(&mut self, commit: bool) {
        if let Some((pos, txt)) = self.active_text.take() {
            if commit && !txt.trim().is_empty() {
                let font_size = match self.stroke_idx {
                    0 => 16.0,
                    1 => 21.0,
                    _ => 28.0,
                };
                self.doc.push(Annotation::Text {
                    x: pos.0,
                    y: pos.1,
                    text: txt,
                    color: self.current_color(),
                    font_size,
                });
            }
            self.dirty = true;
        }
    }

    fn compute_layout(&mut self, client_w: i32, client_h: i32, scale: f32) {
        self.buttons.clear();
        let sc = |v: i32| -> i32 { (v as f32 * scale).round() as i32 };

        let tb_h = sc(TITLEBAR_H);
        let bar_h = sc(TOOLBAR_H);
        let st_h = sc(STATUS_H);
        let pad = sc(CANVAS_PAD);
        self.titlebar_h = tb_h;
        self.toolbar_rect = Rect::new(0, tb_h, client_w, tb_h + bar_h);

        // Titlebar window buttons (right-aligned)
        let wbtn_w = sc(32);
        let wbtn_h = sc(26);
        let wbtn_y = (tb_h - wbtn_h) / 2;
        let mut wr = client_w - sc(10);
        for act in [UiAction::WinClose, UiAction::WinMax, UiAction::WinMin] {
            self.buttons.push(HitButton {
                rect: Rect::new(wr - wbtn_w, wbtn_y, wr, wbtn_y + wbtn_h),
                action: act,
            });
            wr -= wbtn_w + sc(4);
        }

        // Toolbar left: 8 compact vector tool icon pills
        let mut x = sc(12);
        let btn_sz = sc(32);
        let btn_y = tb_h + (bar_h - btn_sz) / 2;

        for &tool in &Tool::ALL {
            self.buttons.push(HitButton {
                rect: Rect::new(x, btn_y, x + btn_sz, btn_y + btn_sz),
                action: UiAction::Tool(tool),
            });
            x += btn_sz + sc(4);
        }

        x += sc(12);
        // 6 color swatches
        let sw_sz = sc(20);
        let sw_y = tb_h + (bar_h - sw_sz) / 2;
        for idx in 0..RgbColor::PALETTE.len() {
            self.buttons.push(HitButton {
                rect: Rect::new(x, sw_y, x + sw_sz, sw_y + sw_sz),
                action: UiAction::Color(idx),
            });
            x += sw_sz + sc(6);
        }

        x += sc(12);
        // Stroke segmented pill (S / M / L)
        let seg_w = sc(106);
        let seg_h = sc(30);
        let seg_y = tb_h + (bar_h - seg_h) / 2;
        let seg_inner = (seg_w - 6) / 3;
        for idx in 0..3 {
            let sx = x + 3 + idx as i32 * seg_inner;
            let sr = if idx == 2 { x + seg_w - 3 } else { sx + seg_inner };
            self.buttons.push(HitButton {
                rect: Rect::new(sx, seg_y + 3, sr, seg_y + seg_h - 3),
                action: UiAction::Stroke(idx),
            });
        }

        // Toolbar right: Undo, Redo, Copy, Replace toggle, Save
        let s = strings(self.lang);
        let f_btn = sc(13);
        let save_w = (Canvas32::measure_text_width(s.btn_save, f_btn, 500, false) + sc(42)).max(sc(98));
        let ovw_w = (Canvas32::measure_text_width(s.btn_overwrite_toggle, f_btn, 400, false) + sc(38)).max(sc(92));
        let copy_w = (Canvas32::measure_text_width(s.btn_copy, f_btn, 400, false) + sc(38)).max(sc(92));
        let ur_w = sc(32);
        let mut rx = client_w - sc(12);

        self.buttons.push(HitButton {
            rect: Rect::new(rx - save_w, btn_y, rx, btn_y + btn_sz),
            action: UiAction::SaveAndCopy,
        });
        rx -= save_w + sc(6);

        self.buttons.push(HitButton {
            rect: Rect::new(rx - ovw_w, btn_y, rx, btn_y + btn_sz),
            action: UiAction::ToggleOverwrite,
        });
        rx -= ovw_w + sc(6);

        self.buttons.push(HitButton {
            rect: Rect::new(rx - copy_w, btn_y, rx, btn_y + btn_sz),
            action: UiAction::CopyOnly,
        });
        rx -= copy_w + sc(8);

        self.buttons.push(HitButton {
            rect: Rect::new(rx - ur_w, btn_y, rx, btn_y + btn_sz),
            action: UiAction::Redo,
        });
        rx -= ur_w + sc(4);

        self.buttons.push(HitButton {
            rect: Rect::new(rx - ur_w, btn_y, rx, btn_y + btn_sz),
            action: UiAction::Undo,
        });

        // Canvas rect: fit screenshot preserving aspect ratio
        let avail_w = (client_w - pad * 2).max(64) as f32;
        let avail_h = (client_h - tb_h - bar_h - st_h - pad * 2).max(64) as f32;
        let iw = self.doc.base.width().max(1) as f32;
        let ih = self.doc.base.height().max(1) as f32;
        let fit_scale = (avail_w / iw).min(avail_h / ih).min(1.5);
        let draw_w = (iw * fit_scale).round() as i32;
        let draw_h = (ih * fit_scale).round() as i32;
        let cx = (client_w - draw_w) / 2;
        let cy = tb_h + bar_h + pad + ((avail_h as i32) - draw_h) / 2;
        self.canvas_rect = Rect::new(cx, cy, cx + draw_w, cy + draw_h);
    }

    fn hit_test(&self, x: i32, y: i32) -> Option<UiAction> {
        self.buttons
            .iter()
            .find(|b| b.rect.contains(x, y))
            .map(|b| b.action)
    }

    fn tool_icon(tool: Tool) -> UiIcon {
        match tool {
            Tool::Arrow => UiIcon::Arrow,
            Tool::Line => UiIcon::Line,
            Tool::Rect => UiIcon::Rect,
            Tool::Ellipse => UiIcon::Ellipse,
            Tool::Highlighter => UiIcon::Highlighter,
            Tool::Blur => UiIcon::Blur,
            Tool::Redact => UiIcon::Redact,
            Tool::Step => UiIcon::Step,
            Tool::Text => UiIcon::Text,
        }
    }

    fn tool_label(&self, tool: Tool) -> &'static str {
        let s = strings(self.lang);
        match tool {
            Tool::Arrow => s.tool_arrow,
            Tool::Line => s.tool_line,
            Tool::Rect => s.tool_rect,
            Tool::Ellipse => s.tool_ellipse,
            Tool::Highlighter => s.tool_marker,
            Tool::Blur => s.tool_blur,
            Tool::Redact => s.tool_redact,
            Tool::Step => s.tool_step,
            Tool::Text => s.tool_text,
        }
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

unsafe fn get_editor_state<'a>(hwnd: Hwnd) -> Option<&'a mut EditorState> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorState;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

fn save_image_matching_ext(img: &image::RgbaImage, dst: &std::path::Path) -> Result<(), String> {
    let ext = dst
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    if ext == "jpg" || ext == "jpeg" {
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        rgb.save(dst).map_err(|e| e.to_string())
    } else {
        img.save(dst).map_err(|e| e.to_string())
    }
}

fn save_overwrite_atomic(img: &image::RgbaImage, dst: &std::path::Path) -> Result<(), String> {
    let ext = dst
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    let stem = dst
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pinshot");
    let tmp = dst.with_file_name(format!(".{stem}.pinshot_tmp.{ext}"));
    save_image_matching_ext(img, &tmp)?;
    for attempt in 0..5 {
        if crate::win32::move_file_replace_existing(&tmp, dst) || std::fs::rename(&tmp, dst).is_ok()
        {
            return Ok(());
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(format!("Failed to replace {}", dst.display()))
}

unsafe fn perform_save_and_copy(hwnd: Hwnd, state: &mut EditorState, force_overwrite: bool) {
    state.commit_active_text(true);
    let final_img = state.doc.render(None);
    if force_overwrite || state.overwrite_original {
        if save_overwrite_atomic(&final_img, &state.original_path).is_err() {
            // Keep editor open on disk error so edits are never lost
            return;
        }
        let seq = copy_image_to_clipboard(&final_img).unwrap_or(0);
        (state.on_outcome)(EditorOutcome::OverwrittenAndCopied {
            path: state.original_path.clone(),
            clipboard_seq: seq,
        });
    } else {
        let annotated_path = build_annotated_path(&state.original_path);
        if final_img.save(&annotated_path).is_err() {
            return;
        }
        let seq = copy_image_to_clipboard(&final_img).unwrap_or(0);
        (state.on_outcome)(EditorOutcome::SavedAndCopied {
            annotated_path,
            clipboard_seq: seq,
        });
    }
    DestroyWindow(hwnd);
}

unsafe fn perform_copy_only(state: &mut EditorState) {
    state.commit_active_text(true);
    let final_img = state.doc.render(None);
    let seq = copy_image_to_clipboard(&final_img).unwrap_or(0);
    (state.on_outcome)(EditorOutcome::CopiedOnly { clipboard_seq: seq });
}

fn draw_editor_pill_btn(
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

    let font_px = (13.0 * scale).round() as i32;
    let weight = if primary { 500 } else { 400 };
    let ic_sz = 13.0 * scale;
    let gap = (6.0 * scale).round() as i32;
    let text_w = Canvas32::measure_text_width(label, font_px, weight, false);
    let ic_box = (14.0 * scale).round() as i32;
    let total_w = ic_box + gap + text_w;
    let start_x = rc.left + (rc.width() - total_w) / 2;
    canvas.draw_icon(
        icon,
        start_x as f32 + ic_sz * 0.5,
        (rc.top + rc.bottom) as f32 * 0.5,
        ic_sz,
        text_col,
    );
    let text_rc = Rect::new(start_x + ic_box + gap, rc.top, rc.right - 4, rc.bottom);
    canvas.draw_text(text_rc, label, font_px, weight, false, TextAlign::Left, false, text_col);
}

unsafe fn paint_editor(hwnd: Hwnd, state: &mut EditorState) {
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
    let sc = |v: i32| -> i32 { (v as f32 * scale).round() as i32 };

    state.compute_layout(cw, ch, scale);
    state.rebuild_cache_if_needed();

    let tb_h = state.titlebar_h;
    let bar_b = state.toolbar_rect.bottom;
    let st_h = sc(STATUS_H);
    let s = strings(state.lang);

    let mut canvas = Canvas32::new(cw, ch, GLASS_BASE);

    // Subtle darker glass veil for top bars & bottom status strip
    canvas.fill_rect(Rect::new(0, 0, cw, bar_b), GLASS_SIDEBAR);
    canvas.fill_rect(Rect::new(0, tb_h, cw, tb_h + 1), GLASS_DIVIDER);
    canvas.fill_rect(Rect::new(0, bar_b, cw, bar_b + 1), GLASS_DIVIDER);
    canvas.fill_rect(Rect::new(0, ch - st_h, cw, ch), GLASS_SIDEBAR);
    canvas.fill_rect(Rect::new(0, ch - st_h, cw, ch - st_h + 1), GLASS_DIVIDER);

    // 1. Custom Frameless Titlebar
    let ic_sz = sc(18);
    let ic_y = (tb_h - ic_sz) / 2;
    canvas.blit_rgba_rounded(
        Rect::new(sc(14), ic_y, sc(14) + ic_sz, ic_y + ic_sz),
        &state.master_icon_36,
        36,
        36,
        4.0 * scale,
        false,
    );
    canvas.draw_text(
        Rect::new(sc(40), 0, sc(115), tb_h),
        "PinShot",
        sc(13),
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_TITLE,
    );
    canvas.draw_text(
        Rect::new(sc(102), 0, cw - sc(130), tb_h),
        &state.file_name,
        sc(13),
        400,
        false,
        TextAlign::Left,
        false,
        TEXT_EYEBROW,
    );

    // 2. Toolbar grouped rail behind 9 tool buttons
    if let (Some(first_t), Some(last_t)) = (
        state.buttons.iter().find(|b| matches!(b.action, UiAction::Tool(Tool::Arrow))),
        state.buttons.iter().find(|b| matches!(b.action, UiAction::Tool(Tool::Redact))),
    ) {
        let rail = Rect::new(
            first_t.rect.left - 3,
            first_t.rect.top - 3,
            last_t.rect.right + 3,
            first_t.rect.bottom + 3,
        );
        canvas.fill_round_rect(rail, 10.0 * scale, Some(SEG_TRACK), Some(GLASS_RIM));
    }

    // Draw stroke segmented container behind S / M / L
    if let (Some(s0), Some(s2)) = (
        state.buttons.iter().find(|b| b.action == UiAction::Stroke(0)),
        state.buttons.iter().find(|b| b.action == UiAction::Stroke(2)),
    ) {
        let seg_outer = Rect::new(s0.rect.left - 3, s0.rect.top - 3, s2.rect.right + 3, s2.rect.bottom + 3);
        let hov_s = match state.hover_action {
            Some(UiAction::Stroke(i)) => Some(i),
            _ => None,
        };
        draw_segmented_control(
            &mut canvas,
            seg_outer,
            &["S", "M", "L"],
            state.stroke_idx,
            hov_s,
            sc(13),
            sc(6),
        );
    }

    // 3. Draw all buttons
    for btn in &state.buttons {
        let is_hover = state.hover_action == Some(btn.action);
        match btn.action {
            UiAction::WinMin | UiAction::WinMax | UiAction::WinClose => {
                if is_hover {
                    let fill = if btn.action == UiAction::WinClose {
                        RgbaCol::rgba(239, 68, 68, 190)
                    } else {
                        GLASS_HOVER
                    };
                    canvas.fill_round_rect(btn.rect, 6.0 * scale, Some(fill), None);
                }
                let ic = match btn.action {
                    UiAction::WinMin => UiIcon::Minimize,
                    UiAction::WinMax => UiIcon::Maximize,
                    _ => UiIcon::Close,
                };
                let col = if is_hover { TEXT_TITLE } else { TEXT_SECONDARY };
                canvas.draw_icon(
                    ic,
                    (btn.rect.left + btn.rect.right) as f32 * 0.5,
                    (btn.rect.top + btn.rect.bottom) as f32 * 0.5,
                    11.0 * scale,
                    col,
                );
            }
            UiAction::Tool(t) => {
                let selected = state.tool == t;
                if selected {
                    canvas.fill_round_rect(btn.rect, 7.0 * scale, Some(SEG_ACTIVE_BG), None);
                } else if is_hover {
                    canvas.fill_round_rect(btn.rect, 7.0 * scale, Some(GLASS_HOVER), None);
                }
                let col = if selected { SEG_ACTIVE_INK } else { TEXT_PRIMARY };
                canvas.draw_icon(
                    EditorState::tool_icon(t),
                    (btn.rect.left + btn.rect.right) as f32 * 0.5,
                    (btn.rect.top + btn.rect.bottom) as f32 * 0.5,
                    15.0 * scale,
                    col,
                );
            }
            UiAction::Color(idx) => {
                let c = RgbColor::PALETTE[idx];
                let selected = state.color_idx == idx;
                let cx = (btn.rect.left + btn.rect.right) as f32 * 0.5;
                let cy = (btn.rect.top + btn.rect.bottom) as f32 * 0.5;
                let r = (btn.rect.width() as f32 * 0.5) - (if selected { 1.5 } else { 2.5 });
                if selected {
                    canvas.fill_circle(cx, cy, r + 2.4 * scale, None, Some(TEXT_TITLE));
                } else if is_hover {
                    canvas.fill_circle(cx, cy, r + 2.0 * scale, None, Some(GLASS_RIM));
                }
                let rim = if idx == RgbColor::INK_BLACK_IDX { Some(GLASS_RIM) } else { None };
                canvas.fill_circle(cx, cy, r, Some(RgbaCol::rgba(c.r, c.g, c.b, 255)), rim);
            }
            UiAction::Stroke(_) => {} // Rendered via draw_segmented_control above
            UiAction::Undo => {
                let enabled = !state.doc.items.is_empty();
                let fill = if enabled && is_hover { Some(GLASS_PILL_HOVER) } else { Some(GLASS_PILL_BG) };
                canvas.fill_round_rect(btn.rect, 8.0 * scale, fill, Some(GLASS_DIVIDER));
                let col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
                canvas.draw_icon(
                    UiIcon::Undo,
                    (btn.rect.left + btn.rect.right) as f32 * 0.5,
                    (btn.rect.top + btn.rect.bottom) as f32 * 0.5,
                    14.0 * scale,
                    col,
                );
            }
            UiAction::Redo => {
                let enabled = !state.doc.redo_stack.is_empty();
                let fill = if enabled && is_hover { Some(GLASS_PILL_HOVER) } else { Some(GLASS_PILL_BG) };
                canvas.fill_round_rect(btn.rect, 8.0 * scale, fill, Some(GLASS_DIVIDER));
                let col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
                canvas.draw_icon(
                    UiIcon::Redo,
                    (btn.rect.left + btn.rect.right) as f32 * 0.5,
                    (btn.rect.top + btn.rect.bottom) as f32 * 0.5,
                    14.0 * scale,
                    col,
                );
            }
            UiAction::CopyOnly => {
                draw_editor_pill_btn(&mut canvas, btn.rect, UiIcon::Copy, s.btn_copy, false, is_hover, scale);
            }
            UiAction::ToggleOverwrite => {
                let rad = (btn.rect.height() as f32) * 0.5;
                let (bg, border, fg) = if state.overwrite_original {
                    (
                        RgbaCol::rgba(34, 197, 94, if is_hover { 74 } else { 52 }),
                        Some(ACCENT_DOT),
                        TEXT_TITLE,
                    )
                } else {
                    (
                        if is_hover { GLASS_PILL_HOVER } else { GLASS_PILL_BG },
                        Some(GLASS_RIM),
                        TEXT_SECONDARY,
                    )
                };
                canvas.fill_round_rect(btn.rect, rad, Some(bg), border);
                let ic = if state.overwrite_original { UiIcon::Check } else { UiIcon::Shield };
                let ic_col = if state.overwrite_original { ACCENT_DOT } else { TEXT_SECONDARY };
                let font_px = sc(13);
                let weight = if state.overwrite_original { 500 } else { 400 };
                let text_w = Canvas32::measure_text_width(s.btn_overwrite_toggle, font_px, weight, false);
                let ic_box = sc(14);
                let gap = sc(5);
                let total_w = ic_box + gap + text_w;
                let sx = btn.rect.left + (btn.rect.width() - total_w) / 2;
                canvas.draw_icon(
                    ic,
                    sx as f32 + 6.5 * scale,
                    (btn.rect.top + btn.rect.bottom) as f32 * 0.5,
                    12.5 * scale,
                    ic_col,
                );
                canvas.draw_text(
                    Rect::new(sx + ic_box + gap, btn.rect.top, btn.rect.right - 4, btn.rect.bottom),
                    s.btn_overwrite_toggle,
                    font_px,
                    weight,
                    false,
                    TextAlign::Left,
                    false,
                    fg,
                );
            }
            UiAction::SaveAndCopy => {
                draw_editor_pill_btn(&mut canvas, btn.rect, UiIcon::Save, s.btn_save, true, is_hover, scale);
            }
        }
    }

    // 4. Screenshot Canvas (opaque image framed by crisp 1px glass hairline)
    let frame = Rect::new(
        state.canvas_rect.left - 1,
        state.canvas_rect.top - 1,
        state.canvas_rect.right + 1,
        state.canvas_rect.bottom + 1,
    );
    canvas.fill_round_rect(frame, 0.0, None, Some(GLASS_RIM));
    canvas.blit_rgba_rounded(
        state.canvas_rect,
        &state.cached_rgba,
        state.doc.base.width() as i32,
        state.doc.base.height() as i32,
        0.0,
        true,
    );

    // 5. Status Bar (active/hovered tool label + calm shortcut hint)
    let active_lbl = match state.hover_action {
        Some(UiAction::Tool(t)) => state.tool_label(t),
        Some(UiAction::Undo) => s.btn_undo,
        Some(UiAction::Redo) => s.btn_redo,
        Some(UiAction::CopyOnly) => s.btn_copy,
        Some(UiAction::ToggleOverwrite) => s.btn_overwrite_toggle,
        Some(UiAction::SaveAndCopy) => s.btn_save,
        _ => state.tool_label(state.tool),
    };
    canvas.draw_text(
        Rect::new(sc(14), ch - st_h, sc(136), ch),
        active_lbl,
        sc(13),
        500,
        false,
        TextAlign::Left,
        false,
        TEXT_PRIMARY,
    );
    canvas.draw_text(
        Rect::new(sc(140), ch - st_h, cw - sc(14), ch),
        s.editor_hint,
        sc(12),
        400,
        false,
        TextAlign::Right,
        false,
        TEXT_EYEBROW,
    );

    canvas.fill_round_rect(Rect::new(0, 0, cw, ch), 12.0 * scale, None, Some(GLASS_RIM));
    canvas.present(hdc_win);
    EndPaint(hwnd, &ps);
}

fn loword_i32(lp: isize) -> i32 {
    (lp & 0xFFFF) as i16 as i32
}
fn hiword_i32(lp: isize) -> i32 {
    ((lp >> 16) & 0xFFFF) as i16 as i32
}

extern "system" fn editor_wnd_proc(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_NCCALCSIZE => {
                if w_param != 0 && IsZoomed(hwnd) != 0 {
                    let params = &mut *(l_param as *mut NcCalcSizeParams);
                    let pad = GetSystemMetrics(SM_CXPADDEDBORDER);
                    let cx = GetSystemMetrics(SM_CXFRAME) + pad;
                    let cy = GetSystemMetrics(SM_CYFRAME) + pad;
                    params.rgrc[0].left += cx;
                    params.rgrc[0].right -= cx;
                    params.rgrc[0].top += cy;
                    params.rgrc[0].bottom -= cy;
                }
                0
            }
            WM_NCHITTEST => {
                let mut pt = Point {
                    x: loword_i32(l_param),
                    y: hiword_i32(l_param),
                };
                ScreenToClient(hwnd, &mut pt);
                let mut rc = Rect::new(0, 0, 0, 0);
                GetClientRect(hwnd, &mut rc);

                if IsZoomed(hwnd) == 0 {
                    let b = 6;
                    let left = pt.x < b;
                    let right = pt.x >= rc.right - b;
                    let top = pt.y < b;
                    let bottom = pt.y >= rc.bottom - b;
                    match (left, top, right, bottom) {
                        (true, true, _, _) => return HTTOPLEFT,
                        (_, true, true, _) => return HTTOPRIGHT,
                        (true, _, _, true) => return HTBOTTOMLEFT,
                        (_, _, true, true) => return HTBOTTOMRIGHT,
                        (true, _, _, _) => return HTLEFT,
                        (_, _, true, _) => return HTRIGHT,
                        (_, true, _, _) => return HTTOP,
                        (_, _, _, true) => return HTBOTTOM,
                        _ => {}
                    }
                }

                if let Some(state) = get_editor_state(hwnd) {
                    if pt.y >= 0 && pt.y < state.titlebar_h {
                        if let Some(act) = state.hit_test(pt.x, pt.y) {
                            if matches!(act, UiAction::WinMin | UiAction::WinMax | UiAction::WinClose) {
                                return HTCLIENT;
                            }
                        }
                        return HTCAPTION;
                    }
                }
                HTCLIENT
            }
            WM_GETMINMAXINFO => {
                let mmi = &mut *(l_param as *mut MinMaxInfo);
                let scale = dpi_scale(hwnd);
                mmi.pt_min_track_size.x = (1080.0 * scale).round() as i32;
                mmi.pt_min_track_size.y = (520.0 * scale).round() as i32;
                0
            }
            WM_SIZE => {
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SETCURSOR => {
                if (l_param & 0xFFFF) == 1 {
                    if let Some(state) = get_editor_state(hwnd) {
                        if state.hover_action.is_some() {
                            SetCursor(load_hand_cursor());
                        } else if state.dragging {
                            SetCursor(load_cross_cursor());
                        } else {
                            let mut pt = Point { x: 0, y: 0 };
                            if GetCursorPos(&mut pt) != 0 {
                                ScreenToClient(hwnd, &mut pt);
                                if state.canvas_rect.contains(pt.x, pt.y) {
                                    SetCursor(load_cross_cursor());
                                    return 1;
                                }
                            }
                            SetCursor(load_arrow_cursor());
                        }
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_PAINT => {
                if let Some(state) = get_editor_state(hwnd) {
                    paint_editor(hwnd, state);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Some(state) = get_editor_state(hwnd) {
                    let x = loword_i32(l_param);
                    let y = hiword_i32(l_param);

                    if let Some(action) = state.hit_test(x, y) {
                        state.commit_active_text(true);
                        match action {
                            UiAction::WinMin => {
                                ShowWindow(hwnd, SW_MINIMIZE);
                                return 0;
                            }
                            UiAction::WinMax => {
                                if IsZoomed(hwnd) != 0 {
                                    ShowWindow(hwnd, SW_RESTORE);
                                } else {
                                    ShowWindow(hwnd, SW_MAXIMIZE);
                                }
                                return 0;
                            }
                            UiAction::WinClose => {
                                DestroyWindow(hwnd);
                                return 0;
                            }
                            UiAction::Tool(t) => state.select_tool(t),
                            UiAction::Color(i) => {
                                state.color_idx = i;
                                if state.tool != Tool::Redact {
                                    state.saved_draw_color_idx = i;
                                }
                            }
                            UiAction::Stroke(i) => state.stroke_idx = i,
                            UiAction::Undo => {
                                if state.doc.undo() {
                                    state.dirty = true;
                                }
                            }
                            UiAction::Redo => {
                                if state.doc.redo() {
                                    state.dirty = true;
                                }
                            }
                            UiAction::CopyOnly => perform_copy_only(state),
                            UiAction::ToggleOverwrite => {
                                state.overwrite_original = !state.overwrite_original;
                            }
                            UiAction::SaveAndCopy => {
                                perform_save_and_copy(hwnd, state, false);
                                return 0;
                            }
                        }
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }

                    if state.canvas_rect.contains(x, y) {
                        let img_pt = state.client_to_image(x, y);
                        match state.tool {
                            Tool::Step => {
                                state.commit_active_text(true);
                                let num = state.doc.next_step_number();
                                let rad = match state.stroke_idx {
                                    0 => 11.0,
                                    1 => 14.0,
                                    _ => 18.0,
                                };
                                state.doc.push(Annotation::Step {
                                    x: img_pt.0,
                                    y: img_pt.1,
                                    number: num,
                                    color: state.current_color(),
                                    radius: rad,
                                });
                                state.dirty = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            Tool::Text => {
                                state.commit_active_text(true);
                                state.active_text = Some((img_pt, String::new()));
                                state.dirty = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                            _ => {
                                state.commit_active_text(true);
                                state.dragging = true;
                                state.drag_start = img_pt;
                                if state.tool == Tool::Highlighter {
                                    state.live_preview = Some(Annotation::Highlighter {
                                        points: vec![img_pt],
                                        color: state.current_color(),
                                        width: state.stroke_width(),
                                    });
                                    state.dirty = true;
                                }
                                SetCapture(hwnd);
                            }
                        }
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                let mut tme = TrackMouseEvent {
                    cb_size: std::mem::size_of::<TrackMouseEvent>() as u32,
                    dw_flags: 0x0000_0002,
                    hwnd_track: hwnd,
                    dw_hover_time: 0,
                };
                TrackMouseEvent(&mut tme);

                if let Some(state) = get_editor_state(hwnd) {
                    let x = loword_i32(l_param);
                    let y = hiword_i32(l_param);

                    if state.dragging {
                        let mut end_pt = state.client_to_image(x, y);
                        let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
                        if shift {
                            end_pt = snap_endpoint(
                                state.tool,
                                state.drag_start.0,
                                state.drag_start.1,
                                end_pt.0,
                                end_pt.1,
                            );
                        }
                        let (x1, y1) = state.drag_start;
                        let (x2, y2) = end_pt;
                        let col = state.current_color();
                        let w = state.stroke_width();

                        match state.tool {
                            Tool::Arrow => {
                                state.live_preview = Some(Annotation::Arrow { x1, y1, x2, y2, color: col, width: w });
                            }
                            Tool::Line => {
                                state.live_preview = Some(Annotation::Line { x1, y1, x2, y2, color: col, width: w });
                            }
                            Tool::Rect => {
                                state.live_preview = Some(Annotation::Rect { x1, y1, x2, y2, color: col, width: w });
                            }
                            Tool::Ellipse => {
                                state.live_preview = Some(Annotation::Ellipse { x1, y1, x2, y2, color: col, width: w });
                            }
                            Tool::Blur => {
                                let bs = match state.stroke_idx {
                                    0 => 10,
                                    1 => 14,
                                    _ => 20,
                                };
                                state.live_preview = Some(Annotation::Blur { x1, y1, x2, y2, block_size: bs });
                            }
                            Tool::Redact => {
                                state.live_preview = Some(Annotation::Redact { x1, y1, x2, y2, color: col });
                            }
                            Tool::Highlighter => {
                                if let Some(Annotation::Highlighter { points, .. }) = &mut state.live_preview {
                                    if let Some(&(lx, ly)) = points.last() {
                                        if (x2 - lx).hypot(y2 - ly) >= 3.0 {
                                            points.push((x2, y2));
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                        state.dirty = true;
                        InvalidateRect(hwnd, null(), 0);
                    } else {
                        let new_hover = state.hit_test(x, y);
                        if new_hover != state.hover_action {
                            state.hover_action = new_hover;
                            InvalidateRect(hwnd, null(), 0);
                        }
                        if state.canvas_rect.contains(x, y) && new_hover.is_none() {
                            SetCursor(load_cross_cursor());
                        }
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(state) = get_editor_state(hwnd) {
                    if state.hover_action.is_some() {
                        state.hover_action = None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = get_editor_state(hwnd) {
                    if state.dragging {
                        state.dragging = false;
                        ReleaseCapture();
                        if let Some(ann) = state.live_preview.take() {
                            state.doc.push(ann);
                            state.dirty = true;
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                }
                0
            }
            WM_CHAR => {
                if let Some(state) = get_editor_state(hwnd) {
                    if let Some((_, ref mut txt)) = state.active_text {
                        let ch_code = w_param as u32;
                        if ch_code >= 0x20 {
                            if let Some(ch) = char::from_u32(ch_code) {
                                if !ch.is_control() {
                                    txt.push(ch);
                                    state.dirty = true;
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
                if let Some(state) = get_editor_state(hwnd) {
                    if state.active_text.is_some() {
                        match w_param {
                            VK_RETURN => {
                                state.commit_active_text(true);
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            VK_ESCAPE => {
                                state.commit_active_text(false);
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            VK_BACK => {
                                if let Some((_, ref mut txt)) = state.active_text {
                                    txt.pop();
                                    state.dirty = true;
                                    InvalidateRect(hwnd, null(), 0);
                                }
                                return 0;
                            }
                            _ => {}
                        }
                    }

                    let ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
                    match w_param {
                        VK_ESCAPE => {
                            DestroyWindow(hwnd);
                        }
                        0x5A /* Z */ if ctrl => {
                            if state.doc.undo() {
                                state.dirty = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                        0x59 /* Y */ if ctrl => {
                            if state.doc.redo() {
                                state.dirty = true;
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                        0x53 /* S */ if ctrl => {
                            let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
                            perform_save_and_copy(hwnd, state, shift);
                        }
                        0x43 /* C */ if ctrl => {
                            perform_copy_only(state);
                        }
                        0x31..=0x39 if !ctrl && state.active_text.is_none() => {
                            let idx = w_param - 0x31;
                            if let Some(&t) = Tool::ALL.get(idx) {
                                state.select_tool(t);
                                InvalidateRect(hwnd, null(), 0);
                            }
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_DESTROY => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorState;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

/// Spawns the PinShot annotation editor on its own UI thread for `image_path`.
pub fn open_editor_async(
    image_path: PathBuf,
    lang: Lang,
    default_stroke: u8,
    default_overwrite: bool,
    on_outcome: Arc<dyn Fn(EditorOutcome) + Send + Sync>,
) {
    thread::spawn(move || {
        let Ok(dyn_img) = image::open(&image_path) else {
            return;
        };
        let rgba = dyn_img.to_rgba8();
        let img_w = rgba.width() as i32;
        let img_h = rgba.height() as i32;

        unsafe {
            let h_inst = GetModuleHandleW(null());
            let class_name = to_wide("PinShotEditorWindow");
            let wc = WndClassW {
                style: 0x0008, // CS_DBLCLKS
                lpfn_wnd_proc: editor_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: h_inst,
                h_icon: LoadIconW(h_inst, std::ptr::dangling::<u16>()),
                h_cursor: load_arrow_cursor(),
                hbr_background: null_mut(),
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let mut work = Rect::new(0, 0, 1920, 1040);
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut Rect as *mut c_void, 0);
            let max_w = ((work.width() as f32) * 0.90) as i32;
            let max_h = ((work.height() as f32) * 0.90) as i32;
            let win_w = (img_w + CANVAS_PAD * 2 + 24).clamp(1160, max_w.max(1160));
            let win_h = (img_h + TITLEBAR_H + TOOLBAR_H + STATUS_H + CANVAS_PAD * 2 + 12)
                .clamp(580, max_h.max(580));
            let win_x = work.left + (work.width() - win_w) / 2;
            let win_y = work.top + (work.height() - win_h) / 2;

            let fname = image_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("screenshot.png")
                .to_string();
            let title_str = format!("PinShot — {} — {}", strings(lang).editor_title_prefix, fname);
            let title_w = to_wide(&title_str);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title_w.as_ptr(),
                WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
                win_x,
                win_y,
                win_w,
                win_h,
                null_mut(),
                null_mut(),
                h_inst,
                null_mut(),
            );
            if hwnd.is_null() {
                return;
            }

            apply_frosted_backdrop(hwnd);

            let doc = EditorDocument::new(rgba);
            let state = Box::new(EditorState {
                original_path: image_path,
                file_name: fname,
                lang,
                doc,
                cached_rgba: Vec::new(),
                dirty: true,
                master_icon_36: render_master_icon_rgba(36),
                tool: Tool::Arrow,
                color_idx: 0,
                saved_draw_color_idx: 0,
                stroke_idx: (default_stroke as usize).min(2),
                overwrite_original: default_overwrite,
                dragging: false,
                drag_start: (0.0, 0.0),
                live_preview: None,
                active_text: None,
                titlebar_h: TITLEBAR_H,
                toolbar_rect: Rect::new(0, 0, win_w, TOOLBAR_H),
                canvas_rect: Rect::new(0, 0, 100, 100),
                buttons: Vec::new(),
                hover_action: None,
                on_outcome,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);

            ShowWindow(hwnd, 5);
            SetForegroundWindow(hwnd);
            InvalidateRect(hwnd, null(), 0);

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
        }
    });
}
