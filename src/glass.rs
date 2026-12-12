//! Frosted Translucent Glass Win32 backdrop helper, 32-bit premultiplied BGRA compositor
//! (`Canvas32`), high-contrast palette tokens, and crisp 1.4px AA monochrome vector icons.

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::ptr::null_mut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbaCol {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaCol {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

// High-Contrast Frosted Glass Palette (strictly aligned with Cosmic Glass HUD Frosted Desktop)
pub const GLASS_BASE: RgbaCol = RgbaCol::rgba(11, 16, 25, 18);
pub const GLASS_SIDEBAR: RgbaCol = RgbaCol::rgba(6, 10, 18, 68);
pub const GLASS_HOVER: RgbaCol = RgbaCol::rgba(255, 255, 255, 22);
pub const GLASS_ACTIVE_PILL: RgbaCol = RgbaCol::rgba(255, 255, 255, 30);
pub const GLASS_RIM: RgbaCol = RgbaCol::rgba(255, 255, 255, 34);
pub const GLASS_DIVIDER: RgbaCol = RgbaCol::rgba(255, 255, 255, 24);
pub const GLASS_PILL_BG: RgbaCol = RgbaCol::rgba(255, 255, 255, 18);
pub const GLASS_PILL_HOVER: RgbaCol = RgbaCol::rgba(255, 255, 255, 34);

pub const SEG_TRACK: RgbaCol = RgbaCol::rgba(255, 255, 255, 16);
pub const SEG_ACTIVE_BG: RgbaCol = RgbaCol::rgba(241, 245, 249, 255);
pub const SEG_ACTIVE_INK: RgbaCol = RgbaCol::rgba(11, 16, 26, 255);

pub const SWITCH_OFF: RgbaCol = RgbaCol::rgba(255, 255, 255, 38);
pub const SWITCH_OFF_HOVER: RgbaCol = RgbaCol::rgba(255, 255, 255, 56);
pub const SWITCH_ON: RgbaCol = RgbaCol::rgba(34, 197, 94, 255);
pub const SWITCH_ON_HOVER: RgbaCol = RgbaCol::rgba(52, 211, 110, 255);
pub const ACCENT_DOT: RgbaCol = RgbaCol::rgba(34, 197, 94, 255);

pub const TEXT_TITLE: RgbaCol = RgbaCol::rgba(255, 255, 255, 255);
pub const TEXT_PRIMARY: RgbaCol = RgbaCol::rgba(244, 247, 251, 255);
pub const TEXT_SECONDARY: RgbaCol = RgbaCol::rgba(214, 223, 236, 255);
pub const TEXT_EYEBROW: RgbaCol = RgbaCol::rgba(180, 194, 214, 255);
pub const TEXT_MUTED: RgbaCol = RgbaCol::rgba(150, 166, 189, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiIcon {
    Sliders,
    Capture,
    Pen,
    Refresh,
    Info,
    Close,
    Minimize,
    Maximize,
    Folder,
    Arrow,
    Line,
    Rect,
    Ellipse,
    Highlighter,
    Blur,
    Redact,
    Step,
    Text,
    Undo,
    Redo,
    Copy,
    Save,
    ExternalLink,
    Shield,
    Plus,
    Check,
}

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Hdc = *mut c_void;
    pub type Hbitmap = *mut c_void;
    pub type Hfont = *mut c_void;

    #[repr(C)]
    pub struct Margins {
        pub cx_left_width: i32,
        pub cx_right_width: i32,
        pub cy_top_height: i32,
        pub cy_bottom_height: i32,
    }

    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub bi_size: u32,
        pub bi_width: i32,
        pub bi_height: i32,
        pub bi_planes: u16,
        pub bi_bit_count: u16,
        pub bi_compression: u32,
        pub bi_size_image: u32,
        pub bi_x_pels_per_meter: i32,
        pub bi_y_pels_per_meter: i32,
        pub bi_clr_used: u32,
        pub bi_clr_important: u32,
    }

    #[repr(C)]
    pub struct WinRect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    pub struct AccentPolicy {
        pub accent_state: u32,
        pub accent_flags: u32,
        pub gradient_color: u32,
        pub animation_id: u32,
    }

    #[repr(C)]
    pub struct WindowCompositionAttribData {
        pub attrib: u32,
        pub pv_data: *mut c_void,
        pub cb_data: usize,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
        pub fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, p_mar_inset: *const Margins) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn DrawTextW(
            hdc: Hdc,
            lpch_text: *const u16,
            cch_text: i32,
            lprc: *mut WinRect,
            format: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        pub fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        pub fn DeleteDC(hdc: Hdc) -> i32;
        pub fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut u8,
            h_section: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        pub fn SelectObject(hdc: Hdc, h: *mut c_void) -> *mut c_void;
        pub fn DeleteObject(ho: *mut c_void) -> i32;
        pub fn BitBlt(
            hdc_dest: Hdc,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            hdc_src: Hdc,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        pub fn CreateFontW(
            h: i32,
            w: i32,
            esc: i32,
            ori: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out_prec: u32,
            clip_prec: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> Hfont;
        pub fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        pub fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    }
}

/// Applies always-on Dark Frosted Acrylic via `SetWindowCompositionAttribute` (`ACCENT_ENABLE_ACRYLICBLURBEHIND`)
/// so unfocused / `WS_EX_NOACTIVATE` windows stay genuinely translucent, with `DWMSBT_TRANSIENTWINDOW` fallback.
#[cfg(windows)]
pub unsafe fn apply_frosted_backdrop(hwnd: *mut c_void) {
    if hwnd.is_null() {
        return;
    }
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWCP_ROUND: u32 = 2;
    const DWMSBT_TRANSIENTWINDOW: u32 = 3;

    let dark: u32 = 1;
    ffi::DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const u32 as *const c_void,
        4,
    );

    let corner: u32 = DWMWCP_ROUND;
    ffi::DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const u32 as *const c_void,
        4,
    );

    let margins = ffi::Margins {
        cx_left_width: -1,
        cx_right_width: -1,
        cy_top_height: -1,
        cy_bottom_height: -1,
    };
    ffi::DwmExtendFrameIntoClientArea(hwnd, &margins);

    let mut applied_acrylic = false;
    let user32_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let h_mod = ffi::GetModuleHandleW(user32_name.as_ptr());
    if !h_mod.is_null() {
        let proc = ffi::GetProcAddress(h_mod, c"SetWindowCompositionAttribute".as_ptr().cast::<u8>());
        if !proc.is_null() {
            type SetWinCompFn =
                unsafe extern "system" fn(*mut c_void, *mut ffi::WindowCompositionAttribData) -> i32;
            let func: SetWinCompFn = std::mem::transmute(proc);
            let mut accent = ffi::AccentPolicy {
                accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
                accent_flags: 2,
                gradient_color: 0x7A18_100B, // ABGR: ~48% dark smoked navy #0B1018
                animation_id: 0,
            };
            let mut data = ffi::WindowCompositionAttribData {
                attrib: 19, // WCA_ACCENT_POLICY
                pv_data: &mut accent as *mut ffi::AccentPolicy as *mut c_void,
                cb_data: std::mem::size_of::<ffi::AccentPolicy>(),
            };
            applied_acrylic = func(hwnd, &mut data) != 0;
        }
    }

    if !applied_acrylic {
        let backdrop: u32 = DWMSBT_TRANSIENTWINDOW;
        ffi::DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const u32 as *const c_void,
            4,
        );
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn sd_rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, rad: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - rad);
    let qy = (py - cy).abs() - (hy - rad);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

#[inline]
fn dist_point_to_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

/// Top-down 32-bit premultiplied BGRA software canvas for DWM Acrylic windows.
pub struct Canvas32 {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

fn resolve_gdi_font(weight: i32, mono: bool) -> (&'static str, i32) {
    if mono {
        ("Consolas\0", if weight >= 600 { 700 } else { 400 })
    } else if weight >= 700 {
        ("Segoe UI\0", 700)
    } else if weight >= 500 {
        ("Segoe UI Semibold\0", 400)
    } else {
        ("Segoe UI\0", 400)
    }
}

impl Canvas32 {
    pub fn new(width: i32, height: i32, base_tint: RgbaCol) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let a = base_tint.a as u32;
        let pb = ((base_tint.b as u32 * a + 127) / 255) as u8;
        let pg = ((base_tint.g as u32 * a + 127) / 255) as u8;
        let pr = ((base_tint.r as u32 * a + 127) / 255) as u8;
        let pa = base_tint.a;

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for chunk in bgra.as_chunks_mut::<4>().0 {
            chunk[0] = pb;
            chunk[1] = pg;
            chunk[2] = pr;
            chunk[3] = pa;
        }
        Self {
            width: w,
            height: h,
            bgra,
        }
    }

    /// Premultiplied source-over pixel blend (`cov` in `0.0..=1.0`).
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, col: RgbaCol, cov: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || cov <= 0.002 || col.a == 0 {
            return;
        }
        let src_a = (col.a as f32 / 255.0) * cov.clamp(0.0, 1.0);
        if src_a <= 0.002 {
            return;
        }
        let idx = ((y * self.width + x) * 4) as usize;
        if src_a >= 0.998 {
            self.bgra[idx] = col.b;
            self.bgra[idx + 1] = col.g;
            self.bgra[idx + 2] = col.r;
            self.bgra[idx + 3] = 255;
            return;
        }

        let inv = 1.0 - src_a;
        let sb = col.b as f32 * src_a;
        let sg = col.g as f32 * src_a;
        let sr = col.r as f32 * src_a;

        let db = self.bgra[idx] as f32;
        let dg = self.bgra[idx + 1] as f32;
        let dr = self.bgra[idx + 2] as f32;
        let da = self.bgra[idx + 3] as f32;

        self.bgra[idx] = (sb + db * inv).round().clamp(0.0, 255.0) as u8;
        self.bgra[idx + 1] = (sg + dg * inv).round().clamp(0.0, 255.0) as u8;
        self.bgra[idx + 2] = (sr + dr * inv).round().clamp(0.0, 255.0) as u8;
        self.bgra[idx + 3] = (src_a * 255.0 + da * inv).round().clamp(0.0, 255.0) as u8;
    }

    pub fn fill_rect(&mut self, rc: Rect, col: RgbaCol) {
        let x0 = rc.left.max(0);
        let y0 = rc.top.max(0);
        let x1 = rc.right.min(self.width);
        let y1 = rc.bottom.min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend_px(x, y, col, 1.0);
            }
        }
    }

    pub fn fill_round_rect(&mut self, rc: Rect, radius: f32, fill: Option<RgbaCol>, border: Option<RgbaCol>) {
        let rw = rc.width() as f32;
        let rh = rc.height() as f32;
        if rw <= 0.5 || rh <= 0.5 {
            return;
        }
        let rad = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let cx = rc.left as f32 + rw * 0.5;
        let cy = rc.top as f32 + rh * 0.5;
        let hx = rw * 0.5;
        let hy = rh * 0.5;

        let x0 = (rc.left - 1).max(0);
        let y0 = (rc.top - 1).max(0);
        let x1 = (rc.right + 1).min(self.width);
        let y1 = (rc.bottom + 1).min(self.height);

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_rbox(px, py, cx, cy, hx, hy, rad);
                if let Some(fcol) = fill {
                    let cov = smoothstep(0.65, -0.65, d);
                    if cov > 0.002 {
                        self.blend_px(x, y, fcol, cov);
                    }
                }
                if let Some(bcol) = border {
                    let ring_cov = smoothstep(0.65, -0.35, (d + 0.5).abs() - 0.55);
                    if ring_cov > 0.002 {
                        self.blend_px(x, y, bcol, ring_cov);
                    }
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, fill: Option<RgbaCol>, border: Option<RgbaCol>) {
        let x0 = ((cx - r - 2.0).floor() as i32).max(0);
        let y0 = ((cy - r - 2.0).floor() as i32).max(0);
        let x1 = ((cx + r + 2.0).ceil() as i32).min(self.width);
        let y1 = ((cy + r + 2.0).ceil() as i32).min(self.height);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = (px - cx).hypot(py - cy) - r;
                if let Some(fcol) = fill {
                    let cov = smoothstep(0.65, -0.65, d);
                    if cov > 0.002 {
                        self.blend_px(x, y, fcol, cov);
                    }
                }
                if let Some(bcol) = border {
                    let ring_cov = smoothstep(0.65, -0.35, (d + 0.45).abs() - 0.55);
                    if ring_cov > 0.002 {
                        self.blend_px(x, y, bcol, ring_cov);
                    }
                }
            }
        }
    }

    pub fn draw_line_aa(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, col: RgbaCol) {
        let half = (thickness * 0.5).max(0.45);
        let pad = (half + 2.0).ceil() as i32;
        let min_x = (x1.min(x2).floor() as i32 - pad).max(0);
        let max_x = (x1.max(x2).ceil() as i32 + pad).min(self.width - 1);
        let min_y = (y1.min(y2).floor() as i32 - pad).max(0);
        let max_y = (y1.max(y2).ceil() as i32 + pad).min(self.height - 1);

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let d = dist_point_to_seg(px, py, x1, y1, x2, y2);
                let cov = smoothstep(half + 0.65, half - 0.55, d);
                if cov > 0.002 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    pub fn draw_toggle_switch(&mut self, rc: Rect, on: bool, hover: bool) {
        let h = rc.height() as f32;
        let r = h * 0.5;
        let track_col = match (on, hover) {
            (true, true) => SWITCH_ON_HOVER,
            (true, false) => SWITCH_ON,
            (false, true) => SWITCH_OFF_HOVER,
            (false, false) => SWITCH_OFF,
        };
        let border = if on { None } else { Some(GLASS_RIM) };
        self.fill_round_rect(rc, r, Some(track_col), border);

        let knob_r = (h - 6.0) * 0.5;
        let knob_cx = if on {
            rc.right as f32 - r
        } else {
            rc.left as f32 + r
        };
        let knob_cy = rc.top as f32 + r;
        self.fill_circle(knob_cx, knob_cy, knob_r, Some(TEXT_TITLE), None);
    }

    /// Blits straight RGBA image (e.g. screenshot or thumbnail) scaled cleanly into `dst`,
    /// preserving `alpha` (forcing opaque `255` inside `radius` if `force_opaque`).
    pub fn blit_rgba_rounded(
        &mut self,
        dst: Rect,
        src_rgba: &[u8],
        sw: i32,
        sh: i32,
        radius: f32,
        force_opaque: bool,
    ) {
        let dw = dst.width();
        let dh = dst.height();
        if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
            return;
        }
        let expected = (sw * sh * 4) as usize;
        if src_rgba.len() < expected {
            return;
        }

        let cx = dst.left as f32 + dw as f32 * 0.5;
        let cy = dst.top as f32 + dh as f32 * 0.5;
        let hx = dw as f32 * 0.5;
        let hy = dh as f32 * 0.5;
        let rad = radius.min(hx).min(hy).max(0.0);

        let x0 = dst.left.max(0);
        let y0 = dst.top.max(0);
        let x1 = dst.right.min(self.width);
        let y1 = dst.bottom.min(self.height);

        for y in y0..y1 {
            let sy_f = ((y - dst.top) as f32 + 0.5) * sh as f32 / dh as f32 - 0.5;
            let sy0 = (sy_f.floor() as i32).clamp(0, sh - 1);
            let sy1 = (sy0 + 1).clamp(0, sh - 1);
            let fy = (sy_f - sy0 as f32).clamp(0.0, 1.0);

            for x in x0..x1 {
                let cov = if rad > 0.1 {
                    let d = sd_rbox(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, rad);
                    smoothstep(0.65, -0.65, d)
                } else {
                    1.0
                };
                if cov <= 0.002 {
                    continue;
                }

                let sx_f = ((x - dst.left) as f32 + 0.5) * sw as f32 / dw as f32 - 0.5;
                let sx0 = (sx_f.floor() as i32).clamp(0, sw - 1);
                let sx1 = (sx0 + 1).clamp(0, sw - 1);
                let fx = (sx_f - sx0 as f32).clamp(0.0, 1.0);

                let i00 = ((sy0 * sw + sx0) * 4) as usize;
                let i10 = ((sy0 * sw + sx1) * 4) as usize;
                let i01 = ((sy1 * sw + sx0) * 4) as usize;
                let i11 = ((sy1 * sw + sx1) * 4) as usize;

                let bilerp = |ch: usize| -> f32 {
                    let top = src_rgba[i00 + ch] as f32 * (1.0 - fx) + src_rgba[i10 + ch] as f32 * fx;
                    let bot = src_rgba[i01 + ch] as f32 * (1.0 - fx) + src_rgba[i11 + ch] as f32 * fx;
                    top * (1.0 - fy) + bot * fy
                };

                let r = bilerp(0).round().clamp(0.0, 255.0) as u8;
                let g = bilerp(1).round().clamp(0.0, 255.0) as u8;
                let b = bilerp(2).round().clamp(0.0, 255.0) as u8;
                let a = if force_opaque {
                    255
                } else {
                    bilerp(3).round().clamp(0.0, 255.0) as u8
                };

                self.blend_px(x, y, RgbaCol::rgba(r, g, b, a), cov);
            }
        }
    }

    /// Draws crisp 1.4px monochrome vector icons centered at `(cx, cy)`.
    pub fn draw_icon(&mut self, kind: UiIcon, cx: f32, cy: f32, size: f32, col: RgbaCol) {
        let r = size * 0.5;
        let t = (size * 0.088).max(1.25);

        match kind {
            UiIcon::Sliders => {
                for &(y_off, knob_x) in &[(-0.42, -0.25), (0.0, 0.30), (0.42, -0.10)] {
                    let y = cy + r * y_off;
                    let kx = cx + r * knob_x;
                    self.draw_line_aa(cx - r * 0.78, y, kx - r * 0.24, y, t, col);
                    self.draw_line_aa(kx + r * 0.24, y, cx + r * 0.78, y, t, col);
                    self.draw_circle_outline(kx, y, r * 0.22, t, col);
                }
            }
            UiIcon::Capture => {
                let e = r * 0.72;
                let arm = r * 0.42;
                // 4 corner viewfinder brackets
                self.draw_line_aa(cx - e, cy - e, cx - e + arm, cy - e, t, col);
                self.draw_line_aa(cx - e, cy - e, cx - e, cy - e + arm, t, col);
                self.draw_line_aa(cx + e - arm, cy - e, cx + e, cy - e, t, col);
                self.draw_line_aa(cx + e, cy - e, cx + e, cy - e + arm, t, col);
                self.draw_line_aa(cx - e, cy + e, cx - e + arm, cy + e, t, col);
                self.draw_line_aa(cx - e, cy + e - arm, cx - e, cy + e, t, col);
                self.draw_line_aa(cx + e - arm, cy + e, cx + e, cy + e, t, col);
                self.draw_line_aa(cx + e, cy + e - arm, cx + e, cy + e, t, col);
                self.fill_circle(cx, cy, r * 0.16, Some(col), None);
            }
            UiIcon::Pen => {
                self.draw_line_aa(cx - r * 0.55, cy + r * 0.55, cx + r * 0.45, cy - r * 0.45, t, col);
                self.draw_line_aa(cx + r * 0.22, cy - r * 0.68, cx + r * 0.68, cy - r * 0.22, t, col);
                self.draw_line_aa(cx - r * 0.72, cy + r * 0.72, cx - r * 0.55, cy + r * 0.30, t, col);
                self.draw_line_aa(cx - r * 0.72, cy + r * 0.72, cx - r * 0.30, cy + r * 0.55, t, col);
            }
            UiIcon::Refresh => {
                self.draw_arc_aa(cx, cy, r * 0.64, 0.4, std::f32::consts::PI * 1.78, t, col);
                let ax = cx + r * 0.64 * 0.4f32.cos();
                let ay = cy + r * 0.64 * 0.4f32.sin();
                self.draw_line_aa(ax, ay, ax - r * 0.30, ay + r * 0.04, t, col);
                self.draw_line_aa(ax, ay, ax + r * 0.02, ay + r * 0.32, t, col);
            }
            UiIcon::Info => {
                self.draw_circle_outline(cx, cy, r * 0.76, t, col);
                self.fill_circle(cx, cy - r * 0.34, t * 0.62, Some(col), None);
                self.draw_line_aa(cx, cy - r * 0.06, cx, cy + r * 0.40, t, col);
            }
            UiIcon::Close => {
                let e = r * 0.52;
                self.draw_line_aa(cx - e, cy - e, cx + e, cy + e, t, col);
                self.draw_line_aa(cx + e, cy - e, cx - e, cy + e, t, col);
            }
            UiIcon::Minimize => {
                self.draw_line_aa(cx - r * 0.55, cy, cx + r * 0.55, cy, t, col);
            }
            UiIcon::Maximize => {
                let e = r * 0.52;
                self.draw_rect_outline(cx - e, cy - e, cx + e, cy + e, t, col);
            }
            UiIcon::Folder => {
                let l = cx - r * 0.72;
                let rt = cx + r * 0.72;
                let top = cy - r * 0.54;
                let bot = cy + r * 0.58;
                self.draw_line_aa(l, top, l + r * 0.55, top, t, col);
                self.draw_line_aa(l + r * 0.55, top, l + r * 0.75, top + r * 0.24, t, col);
                self.draw_line_aa(l + r * 0.75, top + r * 0.24, rt, top + r * 0.24, t, col);
                self.draw_line_aa(rt, top + r * 0.24, rt, bot, t, col);
                self.draw_line_aa(rt, bot, l, bot, t, col);
                self.draw_line_aa(l, bot, l, top, t, col);
            }
            UiIcon::Arrow => {
                let ax = cx - r * 0.62;
                let ay = cy + r * 0.62;
                let bx = cx + r * 0.62;
                let by = cy - r * 0.62;
                self.draw_line_aa(ax, ay, bx, by, t, col);
                self.draw_line_aa(bx, by, bx - r * 0.55, by, t, col);
                self.draw_line_aa(bx, by, bx, by + r * 0.55, t, col);
            }
            UiIcon::Line => {
                self.draw_line_aa(cx - r * 0.62, cy + r * 0.56, cx + r * 0.62, cy - r * 0.56, t, col);
            }
            UiIcon::Rect => {
                let e = r * 0.64;
                self.draw_rect_outline(cx - e, cy - e * 0.82, cx + e, cy + e * 0.82, t, col);
            }
            UiIcon::Ellipse => {
                self.draw_circle_outline(cx, cy, r * 0.68, t, col);
            }
            UiIcon::Highlighter => {
                self.draw_line_aa(cx - r * 0.58, cy + r * 0.40, cx + r * 0.42, cy - r * 0.46, t * 2.1, col);
                self.draw_line_aa(cx - r * 0.65, cy + r * 0.68, cx + r * 0.65, cy + r * 0.68, t, col);
            }
            UiIcon::Blur => {
                // Clean 3x3 pixel-grid mark
                let step = r * 0.48;
                let dot_r = r * 0.14;
                for gy in -1..=1 {
                    for gx in -1..=1 {
                        if (gx + gy) % 2 == 0 {
                            self.fill_circle(cx + gx as f32 * step, cy + gy as f32 * step, dot_r, Some(col), None);
                        }
                    }
                }
            }
            UiIcon::Redact => {
                // Solid blackout bar with subtle corner frame
                let bx = (cx - r * 0.68).round() as i32;
                let by = (cy - r * 0.42).round() as i32;
                let bx2 = (cx + r * 0.68).round() as i32;
                let by2 = (cy + r * 0.42).round() as i32;
                self.fill_round_rect(Rect::new(bx, by, bx2, by2), (r * 0.22).max(2.0), Some(col), None);
            }
            UiIcon::Step => {
                self.draw_circle_outline(cx, cy, r * 0.72, t, col);
                self.draw_line_aa(cx, cy - r * 0.34, cx, cy + r * 0.34, t, col);
                self.draw_line_aa(cx - r * 0.18, cy - r * 0.18, cx, cy - r * 0.34, t, col);
            }
            UiIcon::Text => {
                self.draw_line_aa(cx - r * 0.58, cy - r * 0.58, cx + r * 0.58, cy - r * 0.58, t, col);
                self.draw_line_aa(cx, cy - r * 0.58, cx, cy + r * 0.62, t, col);
                self.draw_line_aa(cx - r * 0.24, cy + r * 0.62, cx + r * 0.24, cy + r * 0.62, t, col);
            }
            UiIcon::Undo => {
                self.draw_arc_aa(cx + r * 0.08, cy + r * 0.12, r * 0.54, std::f32::consts::PI * 1.15, std::f32::consts::PI * 2.15, t, col);
                let ax = cx - r * 0.44;
                let ay = cy - r * 0.12;
                self.draw_line_aa(ax, ay, ax + r * 0.34, ay - r * 0.22, t, col);
                self.draw_line_aa(ax, ay, ax + r * 0.30, ay + r * 0.26, t, col);
            }
            UiIcon::Redo => {
                self.draw_arc_aa(cx - r * 0.08, cy + r * 0.12, r * 0.54, std::f32::consts::PI * 0.85, std::f32::consts::PI * 1.85, t, col);
                let ax = cx + r * 0.44;
                let ay = cy - r * 0.12;
                self.draw_line_aa(ax, ay, ax - r * 0.34, ay - r * 0.22, t, col);
                self.draw_line_aa(ax, ay, ax - r * 0.30, ay + r * 0.26, t, col);
            }
            UiIcon::Copy => {
                self.draw_rect_outline(cx - r * 0.22, cy - r * 0.22, cx + r * 0.64, cy + r * 0.64, t, col);
                self.draw_line_aa(cx - r * 0.62, cy - r * 0.62, cx + r * 0.24, cy - r * 0.62, t, col);
                self.draw_line_aa(cx - r * 0.62, cy - r * 0.62, cx - r * 0.62, cy + r * 0.24, t, col);
            }
            UiIcon::Save => {
                let e = r * 0.66;
                self.draw_rect_outline(cx - e, cy - e, cx + e, cy + e, t, col);
                self.draw_rect_outline(cx - r * 0.36, cy - e, cx + r * 0.36, cy - r * 0.16, t, col);
                self.draw_rect_outline(cx - r * 0.36, cy + r * 0.14, cx + r * 0.36, cy + e, t, col);
            }
            UiIcon::ExternalLink => {
                self.draw_line_aa(cx + r * 0.55, cy, cx + r * 0.55, cy + r * 0.58, t, col);
                self.draw_line_aa(cx + r * 0.55, cy + r * 0.58, cx - r * 0.58, cy + r * 0.58, t, col);
                self.draw_line_aa(cx - r * 0.58, cy + r * 0.58, cx - r * 0.58, cy - r * 0.55, t, col);
                self.draw_line_aa(cx - r * 0.58, cy - r * 0.55, cx, cy - r * 0.55, t, col);
                self.draw_line_aa(cx - r * 0.08, cy + r * 0.08, cx + r * 0.62, cy - r * 0.62, t, col);
                self.draw_line_aa(cx + r * 0.18, cy - r * 0.62, cx + r * 0.62, cy - r * 0.62, t, col);
                self.draw_line_aa(cx + r * 0.62, cy - r * 0.62, cx + r * 0.62, cy - r * 0.18, t, col);
            }
            UiIcon::Shield => {
                let top = cy - r * 0.72;
                let shoulder = cy - r * 0.44;
                let waist = cy + r * 0.14;
                let tip = cy + r * 0.76;
                let hw = r * 0.64;
                self.draw_line_aa(cx, top, cx + hw, shoulder, t, col);
                self.draw_line_aa(cx + hw, shoulder, cx + hw * 0.86, waist, t, col);
                self.draw_line_aa(cx + hw * 0.86, waist, cx, tip, t, col);
                self.draw_line_aa(cx, tip, cx - hw * 0.86, waist, t, col);
                self.draw_line_aa(cx - hw * 0.86, waist, cx - hw, shoulder, t, col);
                self.draw_line_aa(cx - hw, shoulder, cx, top, t, col);
            }
            UiIcon::Plus => {
                let e = r * 0.56;
                self.draw_line_aa(cx - e, cy, cx + e, cy, t, col);
                self.draw_line_aa(cx, cy - e, cx, cy + e, t, col);
            }
            UiIcon::Check => {
                self.draw_line_aa(cx - r * 0.55, cy + r * 0.04, cx - r * 0.14, cy + r * 0.44, t, col);
                self.draw_line_aa(cx - r * 0.14, cy + r * 0.44, cx + r * 0.58, cy - r * 0.42, t, col);
            }
        }
    }

    fn draw_circle_outline(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, col: RgbaCol) {
        let half = (thickness * 0.5).max(0.45);
        let pad = (radius + half + 2.0).ceil() as i32;
        let x0 = (cx.floor() as i32 - pad).max(0);
        let x1 = (cx.ceil() as i32 + pad).min(self.width - 1);
        let y0 = (cy.floor() as i32 - pad).max(0);
        let y1 = (cy.ceil() as i32 + pad).min(self.height - 1);
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let d = ((px - cx).hypot(py - cy) - radius).abs();
                let cov = smoothstep(half + 0.65, half - 0.55, d);
                if cov > 0.002 {
                    self.blend_px(x, y, col, cov);
                }
            }
        }
    }

    fn draw_rect_outline(&mut self, l: f32, t: f32, r: f32, b: f32, thickness: f32, col: RgbaCol) {
        self.draw_line_aa(l, t, r, t, thickness, col);
        self.draw_line_aa(r, t, r, b, thickness, col);
        self.draw_line_aa(r, b, l, b, thickness, col);
        self.draw_line_aa(l, b, l, t, thickness, col);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_arc_aa(&mut self, cx: f32, cy: f32, radius: f32, start_ang: f32, end_ang: f32, thickness: f32, col: RgbaCol) {
        let steps = 20;
        for i in 0..steps {
            let t0 = start_ang + (end_ang - start_ang) * (i as f32 / steps as f32);
            let t1 = start_ang + (end_ang - start_ang) * ((i + 1) as f32 / steps as f32);
            self.draw_line_aa(
                cx + radius * t0.cos(),
                cy + radius * t0.sin(),
                cx + radius * t1.cos(),
                cy + radius * t1.sin(),
                thickness,
                col,
            );
        }
    }

    /// Renders crisp text with opaque coverage alpha onto the premultiplied `Canvas32`.
    #[allow(clippy::too_many_arguments)]
    #[cfg(windows)]
    pub fn draw_text(
        &mut self,
        rc: Rect,
        text: &str,
        font_px: i32,
        weight: i32,
        mono: bool,
        align: TextAlign,
        wrap: bool,
        col: RgbaCol,
    ) {
        let rw = rc.width();
        let rh = rc.height();
        if rw <= 0 || rh <= 0 || text.is_empty() {
            return;
        }
        let (face_str, gdi_weight) = resolve_gdi_font(weight, mono);
        let face_w: Vec<u16> = face_str.encode_utf16().collect();
        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();

        const DT_LEFT: u32 = 0x0000;
        const DT_CENTER: u32 = 0x0001;
        const DT_RIGHT: u32 = 0x0002;
        const DT_VCENTER: u32 = 0x0004;
        const DT_WORDBREAK: u32 = 0x0010;
        const DT_SINGLELINE: u32 = 0x0020;
        const DT_NOPREFIX: u32 = 0x0800;
        const DT_END_ELLIPSIS: u32 = 0x8000;

        let mut flags = DT_NOPREFIX;
        flags |= match align {
            TextAlign::Left => DT_LEFT,
            TextAlign::Center => DT_CENTER,
            TextAlign::Right => DT_RIGHT,
        };
        if wrap {
            flags |= DT_WORDBREAK;
        } else {
            flags |= DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        }

        unsafe {
            let hdc = ffi::CreateCompatibleDC(null_mut());
            if hdc.is_null() {
                return;
            }
            let font = ffi::CreateFontW(
                -font_px.max(8),
                0,
                0,
                0,
                gdi_weight,
                0,
                0,
                0,
                1,
                0,
                0,
                4, // ANTIALIASED_QUALITY
                0,
                face_w.as_ptr(),
            );
            let old_font = ffi::SelectObject(hdc, font);

            let bmi = ffi::BitmapInfoHeader {
                bi_size: std::mem::size_of::<ffi::BitmapInfoHeader>() as u32,
                bi_width: rw,
                bi_height: -rh,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            };
            let mut bits: *mut u8 = null_mut();
            let hbm = ffi::CreateDIBSection(hdc, &bmi, 0, &mut bits, null_mut(), 0);
            if !hbm.is_null() && !bits.is_null() {
                let old_bm = ffi::SelectObject(hdc, hbm);
                std::ptr::write_bytes(bits, 0, (rw * rh * 4) as usize);
                ffi::SetBkMode(hdc, 1);
                ffi::SetTextColor(hdc, 0x00FF_FFFF);
                let mut draw_rc = ffi::WinRect {
                    left: 0,
                    top: 0,
                    right: rw,
                    bottom: rh,
                };
                ffi::DrawTextW(hdc, text_w.as_ptr(), -1, &mut draw_rc, flags);

                let slice = std::slice::from_raw_parts(bits, (rw * rh * 4) as usize);
                for y in 0..rh {
                    let dy = rc.top + y;
                    if dy < 0 || dy >= self.height {
                        continue;
                    }
                    for x in 0..rw {
                        let dx = rc.left + x;
                        if dx < 0 || dx >= self.width {
                            continue;
                        }
                        let idx = ((y * rw + x) * 4) as usize;
                        let raw = slice[idx + 1] as f32 / 255.0;
                        let cov = raw.powf(1.85);
                        if cov > 0.015 {
                            self.blend_px(dx, dy, col, cov);
                        }
                    }
                }
                ffi::SelectObject(hdc, old_bm);
                ffi::DeleteObject(hbm);
            }

            ffi::SelectObject(hdc, old_font);
            ffi::DeleteObject(font);
            ffi::DeleteDC(hdc);
        }
    }

    #[cfg(windows)]
    pub fn measure_text_width(text: &str, font_px: i32, weight: i32, mono: bool) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let (face_str, gdi_weight) = resolve_gdi_font(weight, mono);
        let face_w: Vec<u16> = face_str.encode_utf16().collect();
        let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let hdc = ffi::CreateCompatibleDC(null_mut());
            if hdc.is_null() {
                return (text.chars().count() as i32) * (font_px / 2);
            }
            let font = ffi::CreateFontW(
                -font_px.max(8),
                0,
                0,
                0,
                gdi_weight,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                face_w.as_ptr(),
            );
            let old_font = ffi::SelectObject(hdc, font);
            let mut calc = ffi::WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            ffi::DrawTextW(hdc, text_w.as_ptr(), -1, &mut calc, 0x0400 | 0x0800 | 0x0020);
            ffi::SelectObject(hdc, old_font);
            ffi::DeleteObject(font);
            ffi::DeleteDC(hdc);
            (calc.right - calc.left).max(1)
        }
    }

    /// Presents the 32-bit premultiplied BGRA buffer onto `hdc_win` via `CreateDIBSection` + `BitBlt(..., SRCCOPY)`.
    #[cfg(windows)]
    pub unsafe fn present(&self, hdc_win: *mut c_void) {
        let mem_dc = ffi::CreateCompatibleDC(hdc_win);
        if mem_dc.is_null() {
            return;
        }
        let bmi = ffi::BitmapInfoHeader {
            bi_size: std::mem::size_of::<ffi::BitmapInfoHeader>() as u32,
            bi_width: self.width,
            bi_height: -self.height,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut bits: *mut u8 = null_mut();
        let hbm = ffi::CreateDIBSection(mem_dc, &bmi, 0, &mut bits, null_mut(), 0);
        if !hbm.is_null() && !bits.is_null() {
            std::ptr::copy_nonoverlapping(self.bgra.as_ptr(), bits, self.bgra.len());
            let old_bm = ffi::SelectObject(mem_dc, hbm);
            ffi::BitBlt(hdc_win, 0, 0, self.width, self.height, mem_dc, 0, 0, 0x00CC_0020);
            ffi::SelectObject(mem_dc, old_bm);
            ffi::DeleteObject(hbm);
        }
        ffi::DeleteDC(mem_dc);
    }
}

/// Draws a frosted segmented pill control and returns the computed hit rect for each segment.
#[cfg(windows)]
pub fn draw_segmented_control(
    canvas: &mut Canvas32,
    rc: Rect,
    labels: &[&str],
    active_idx: usize,
    hover_idx: Option<usize>,
    font_px: i32,
    pad_h: i32,
) -> Vec<Rect> {
    if labels.is_empty() {
        return Vec::new();
    }
    let seg_h = rc.height();
    let rad = seg_h as f32 * 0.5;
    canvas.fill_round_rect(rc, rad, Some(SEG_TRACK), Some(GLASS_RIM));

    let inner_pad = 3;
    let total_w = (rc.width() - inner_pad * 2).max(1);
    let widths: Vec<i32> = labels
        .iter()
        .map(|lbl| Canvas32::measure_text_width(lbl, font_px, 400, false) + pad_h * 2)
        .collect();
    let sum_w: i32 = widths.iter().sum::<i32>().max(1);

    let mut rects = Vec::with_capacity(labels.len());
    let mut x = rc.left + inner_pad;
    let inner_top = rc.top + inner_pad;
    let inner_bot = rc.bottom - inner_pad;
    let inner_r = ((inner_bot - inner_top) as f32) * 0.5;

    for (idx, lbl) in labels.iter().enumerate() {
        let w = if idx + 1 == labels.len() {
            (rc.right - inner_pad - x).max(24)
        } else {
            ((widths[idx] as f32 / sum_w as f32) * total_w as f32).round() as i32
        };
        let seg_rc = Rect::new(x, inner_top, x + w, inner_bot);
        if idx == active_idx {
            canvas.fill_round_rect(seg_rc, inner_r, Some(SEG_ACTIVE_BG), None);
            canvas.draw_text(seg_rc, lbl, font_px, 500, false, TextAlign::Center, false, SEG_ACTIVE_INK);
        } else {
            if hover_idx == Some(idx) {
                canvas.fill_round_rect(seg_rc, inner_r, Some(GLASS_HOVER), None);
            }
            canvas.draw_text(seg_rc, lbl, font_px, 400, false, TextAlign::Center, false, TEXT_PRIMARY);
        }
        rects.push(seg_rc);
        x += w;
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_source_over_computes_exact_alpha_and_rgb() {
        let mut c = Canvas32::new(4, 4, RgbaCol::rgba(0, 0, 0, 128));
        // Base should be premultiplied: (0,0,0,128)
        assert_eq!(c.bgra[3], 128);
        // Blend opaque white at 50% coverage onto black 50% alpha
        c.blend_px(1, 1, RgbaCol::rgba(255, 255, 255, 255), 0.5);
        let idx = (4 + 1) * 4;
        // src_a = 0.5, dst_a = 128 -> out_a = 0.5*255 + 128*0.5 = 191.5 -> 192
        assert!((c.bgra[idx + 3] as i32 - 192).abs() <= 1);
        // premultiplied rgb = 255*0.5 + 0 = 128
        assert!((c.bgra[idx + 2] as i32 - 128).abs() <= 1);
        assert_eq!(c.bgra[idx], c.bgra[idx + 2]);
    }

    #[test]
    fn glass_base_stays_translucent_without_double_tinting() {
        const { assert!(GLASS_BASE.a <= 32) };
    }

    #[test]
    fn resolve_gdi_font_uses_real_semibold_face() {
        assert_eq!(resolve_gdi_font(500, false), ("Segoe UI Semibold\0", 400));
        assert_eq!(resolve_gdi_font(400, false), ("Segoe UI\0", 400));
        assert_eq!(resolve_gdi_font(700, false), ("Segoe UI\0", 700));
    }
}
