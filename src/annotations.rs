//! Immutable annotation model, Undo/Redo document state, and anti-aliased RGBA renderer
//! supporting all 9 tools: Arrow, Line, Rect, Ellipse, Highlighter, Pixelate Blur, Step ①②③, Text, and solid Redact.

use image::{Rgba, RgbaImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Line,
    Rect,
    Ellipse,
    Highlighter,
    Blur,
    Step,
    Text,
    Redact,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Arrow,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Highlighter,
        Tool::Blur,
        Tool::Step,
        Tool::Text,
        Tool::Redact,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const INK_BLACK_IDX: usize = 6;
    pub const PALETTE: [RgbColor; 7] = [
        RgbColor { r: 255, g: 75, b: 75 },   // Coral Red
        RgbColor { r: 255, g: 153, b: 0 },   // Amber Orange
        RgbColor { r: 255, g: 214, b: 10 },  // Highlighter Yellow
        RgbColor { r: 0, g: 230, b: 118 },   // Emerald Green
        RgbColor { r: 56, g: 189, b: 248 },  // Electric Cyan
        RgbColor { r: 245, g: 247, b: 255 }, // Crisp White
        RgbColor { r: 11, g: 15, b: 25 },    // Ink Black (solid redact)
    ];
}

#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Arrow {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: RgbColor,
        width: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: RgbColor,
        width: f32,
    },
    Rect {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: RgbColor,
        width: f32,
    },
    Ellipse {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: RgbColor,
        width: f32,
    },
    Highlighter {
        points: Vec<(f32, f32)>,
        color: RgbColor,
        width: f32,
    },
    Blur {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        block_size: u32,
    },
    Redact {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: RgbColor,
    },
    Step {
        x: f32,
        y: f32,
        number: u32,
        color: RgbColor,
        radius: f32,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: RgbColor,
        font_size: f32,
    },
}

/// Manages the base screenshot image and undo/redo history of annotations.
#[derive(Clone)]
pub struct EditorDocument {
    pub base: RgbaImage,
    pub items: Vec<Annotation>,
    pub redo_stack: Vec<Annotation>,
}

impl EditorDocument {
    pub fn new(base: RgbaImage) -> Self {
        Self {
            base,
            items: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn push(&mut self, ann: Annotation) {
        self.items.push(ann);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(last) = self.items.pop() {
            self.redo_stack.push(last);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.items.push(next);
            true
        } else {
            false
        }
    }

    pub fn next_step_number(&self) -> u32 {
        self.items
            .iter()
            .filter_map(|a| match a {
                Annotation::Step { number, .. } => Some(*number),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Renders base image + committed items + optional live preview into a fresh `RgbaImage`.
    pub fn render(&self, preview: Option<&Annotation>) -> RgbaImage {
        let mut out = self.base.clone();
        for item in &self.items {
            render_annotation(&mut out, item);
        }
        if let Some(p) = preview {
            render_annotation(&mut out, p);
        }
        out
    }
}

/// Snaps endpoint `(x2, y2)` relative to `(x1, y1)` when Shift is held.
pub fn snap_endpoint(tool: Tool, x1: f32, y1: f32, x2: f32, y2: f32) -> (f32, f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    match tool {
        Tool::Arrow | Tool::Line => {
            let angle = dy.atan2(dx);
            let step = std::f32::consts::FRAC_PI_4; // 45 deg
            let snapped = (angle / step).round() * step;
            let len = (dx * dx + dy * dy).sqrt();
            (x1 + snapped.cos() * len, y1 + snapped.sin() * len)
        }
        Tool::Rect | Tool::Ellipse | Tool::Blur | Tool::Redact => {
            let side = dx.abs().max(dy.abs());
            (x1 + side * dx.signum(), y1 + side * dy.signum())
        }
        _ => (x2, y2),
    }
}

#[inline]
fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, col: RgbColor, alpha: f32) {
    if alpha <= 0.002 || x < 0 || y < 0 {
        return;
    }
    let ux = x as u32;
    let uy = y as u32;
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let dst = img.get_pixel(ux, uy);
    let inv = 1.0 - a;
    let r = (col.r as f32 * a + dst[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    let g = (col.g as f32 * a + dst[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    let b = (col.b as f32 * a + dst[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    img.put_pixel(ux, uy, Rgba([r, g, b, 255]));
}

fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 0.0001 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[allow(clippy::too_many_arguments)]
fn draw_segment_aa(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, col: RgbColor, width: f32, opacity: f32) {
    let half = (width * 0.5).max(0.45);
    let pad = (half + 2.0).ceil() as i32;
    let min_x = (x1.min(x2).floor() as i32 - pad).max(0);
    let max_x = (x1.max(x2).ceil() as i32 + pad).min(img.width() as i32 - 1);
    let min_y = (y1.min(y2).floor() as i32 - pad).max(0);
    let max_y = (y1.max(y2).ceil() as i32 + pad).min(img.height() as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = dist_point_to_segment(x as f32 + 0.5, y as f32 + 0.5, x1, y1, x2, y2);
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, col, cov * opacity);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn point_in_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> bool {
    let d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
    let d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
    let d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

fn draw_arrow_aa(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, col: RgbColor, width: f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 2.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let head_len = (width * 4.4).clamp(8.5, 22.0).min(len * 0.60);
    let head_half_w = head_len * 0.42;

    let base_x = x2 - ux * head_len;
    let base_y = y2 - uy * head_len;
    let shaft_end_x = x2 - ux * (head_len * 0.72);
    let shaft_end_y = y2 - uy * (head_len * 0.72);

    // Subtle dark halo for contrast on bright backgrounds
    let halo = RgbColor { r: 10, g: 14, b: 24 };
    draw_segment_aa(img, x1, y1, shaft_end_x, shaft_end_y, halo, width + 1.4, 0.28);
    draw_segment_aa(img, x1, y1, shaft_end_x, shaft_end_y, col, width, 1.0);

    let px = -uy;
    let py = ux;
    let left_x = base_x + px * head_half_w;
    let left_y = base_y + py * head_half_w;
    let right_x = base_x - px * head_half_w;
    let right_y = base_y - py * head_half_w;

    let min_x = (x2.min(left_x).min(right_x).floor() as i32 - 2).max(0);
    let max_x = (x2.max(left_x).max(right_x).ceil() as i32 + 2).min(img.width() as i32 - 1);
    let min_y = (y2.min(left_y).min(right_y).floor() as i32 - 2).max(0);
    let max_y = (y2.max(left_y).max(right_y).ceil() as i32 + 2).min(img.height() as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let mut hits = 0u8;
            for sy in 0..2 {
                for sx in 0..2 {
                    let fx = x as f32 + (sx as f32 + 0.5) * 0.5;
                    let fy = y as f32 + (sy as f32 + 0.5) * 0.5;
                    if point_in_triangle(fx, fy, x2, y2, left_x, left_y, right_x, right_y) {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                blend_pixel(img, x, y, col, hits as f32 * 0.25);
            }
        }
    }
}

fn draw_rect_aa(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, col: RgbColor, width: f32) {
    let lx = x1.min(x2);
    let rx = x1.max(x2);
    let ty = y1.min(y2);
    let by = y1.max(y2);
    if rx - lx < 2.0 || by - ty < 2.0 {
        return;
    }
    let cx = (lx + rx) * 0.5;
    let cy = (ty + by) * 0.5;
    let hx = (rx - lx) * 0.5;
    let hy = (by - ty) * 0.5;
    let rad = (width * 1.8).clamp(2.0, 6.0).min(hx * 0.4).min(hy * 0.4);
    let half = (width * 0.5).max(0.5);
    let pad = (half + 2.0).ceil() as i32;

    let min_x = (lx.floor() as i32 - pad).max(0);
    let max_x = (rx.ceil() as i32 + pad).min(img.width() as i32 - 1);
    let min_y = (ty.floor() as i32 - pad).max(0);
    let max_y = (by.ceil() as i32 + pad).min(img.height() as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let qx = (x as f32 + 0.5 - cx).abs() - (hx - rad);
            let qy = (y as f32 + 0.5 - cy).abs() - (hy - rad);
            let ox = qx.max(0.0);
            let oy = qy.max(0.0);
            let sd = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad;
            let cov = (half + 0.5 - sd.abs()).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, col, cov);
            }
        }
    }
}

fn draw_ellipse_aa(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, col: RgbColor, width: f32) {
    let lx = x1.min(x2);
    let rx = x1.max(x2);
    let ty = y1.min(y2);
    let by = y1.max(y2);
    let a = ((rx - lx) * 0.5).max(1.0);
    let b = ((by - ty) * 0.5).max(1.0);
    let cx = (lx + rx) * 0.5;
    let cy = (ty + by) * 0.5;
    let half = (width * 0.5).max(0.5);
    let pad = (half + 3.0).ceil() as i32;

    let min_x = (lx.floor() as i32 - pad).max(0);
    let max_x = (rx.ceil() as i32 + pad).min(img.width() as i32 - 1);
    let min_y = (ty.floor() as i32 - pad).max(0);
    let max_y = (by.ceil() as i32 + pad).min(img.height() as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5 - cx;
            let py = y as f32 + 0.5 - cy;
            let nx = px / a;
            let ny = py / b;
            let f = (nx * nx + ny * ny).sqrt() - 1.0;
            let gx = nx / a;
            let gy = ny / b;
            let grad = (gx * gx + gy * gy).sqrt().max(0.0001);
            let dist = (f / grad).abs();
            let cov = (half + 0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, col, cov);
            }
        }
    }
}

fn draw_highlighter(img: &mut RgbaImage, points: &[(f32, f32)], col: RgbColor, width: f32) {
    if points.is_empty() {
        return;
    }
    let stroke_w = (width * 5.0).clamp(10.0, 26.0);
    if points.len() == 1 {
        let (x, y) = points[0];
        draw_segment_aa(img, x, y, x + 0.1, y, col, stroke_w, 0.36);
        return;
    }
    // Render mask to avoid double-blending overlapping segments
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for &(px, py) in points {
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    let half = stroke_w * 0.5;
    let pad = (half + 2.0).ceil() as i32;
    let x0 = (min_x.floor() as i32 - pad).max(0);
    let x1 = (max_x.ceil() as i32 + pad).min(img.width() as i32 - 1);
    let y0 = (min_y.floor() as i32 - pad).max(0);
    let y1 = (max_y.ceil() as i32 + pad).min(img.height() as i32 - 1);

    for y in y0..=y1 {
        for x in x0..=x1 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let mut min_d = f32::MAX;
            for seg in points.windows(2) {
                let d = dist_point_to_segment(fx, fy, seg[0].0, seg[0].1, seg[1].0, seg[1].1);
                if d < min_d {
                    min_d = d;
                }
            }
            let cov = (half + 0.6 - min_d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(img, x, y, col, cov * 0.38);
            }
        }
    }
}

fn apply_pixelate(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, block_size: u32) {
    let lx = (x1.min(x2).floor() as i32).max(0) as u32;
    let rx = (x1.max(x2).ceil() as i32).clamp(0, img.width() as i32) as u32;
    let ty = (y1.min(y2).floor() as i32).max(0) as u32;
    let by = (y1.max(y2).ceil() as i32).clamp(0, img.height() as i32) as u32;
    if rx <= lx || by <= ty {
        return;
    }
    let bs = block_size.max(6);

    let mut y = ty;
    while y < by {
        let bh = (by - y).min(bs);
        let mut x = lx;
        while x < rx {
            let bw = (rx - x).min(bs);
            let mut sr = 0u64;
            let mut sg = 0u64;
            let mut sb = 0u64;
            let count = (bw * bh) as u64;
            for py in y..(y + bh) {
                for px in x..(x + bw) {
                    let p = img.get_pixel(px, py);
                    sr += p[0] as u64;
                    sg += p[1] as u64;
                    sb += p[2] as u64;
                }
            }
            let avg = Rgba([(sr / count) as u8, (sg / count) as u8, (sb / count) as u8, 255]);
            for py in y..(y + bh) {
                for px in x..(x + bw) {
                    img.put_pixel(px, py, avg);
                }
            }
            x += bs;
        }
        y += bs;
    }
}

fn apply_redact(img: &mut RgbaImage, x1: f32, y1: f32, x2: f32, y2: f32, col: RgbColor) {
    let lx = (x1.min(x2).floor() as i32).max(0) as u32;
    let rx = (x1.max(x2).ceil() as i32).clamp(0, img.width() as i32) as u32;
    let ty = (y1.min(y2).floor() as i32).max(0) as u32;
    let by = (y1.max(y2).ceil() as i32).clamp(0, img.height() as i32) as u32;
    if rx <= lx || by <= ty {
        return;
    }
    let solid = Rgba([col.r, col.g, col.b, 255]);
    for y in ty..by {
        for x in lx..rx {
            img.put_pixel(x, y, solid);
        }
    }
}

fn draw_step_badge(img: &mut RgbaImage, cx: f32, cy: f32, number: u32, col: RgbColor, radius: f32) {
    let r = radius.max(12.0);
    let pad = (r + 4.0).ceil() as i32;
    let min_x = (cx.floor() as i32 - pad).max(0);
    let max_x = (cx.ceil() as i32 + pad).min(img.width() as i32 - 1);
    let min_y = (cy.floor() as i32 - pad).max(0);
    let max_y = (cy.ceil() as i32 + pad).min(img.height() as i32 - 1);
    let white = RgbColor { r: 255, g: 255, b: 255 };
    let shadow = RgbColor { r: 8, g: 10, b: 18 };

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            // Soft drop shadow
            let ds = ((fx - cx).powi(2) + (fy - (cy + 2.0)).powi(2)).sqrt();
            if ds < r + 2.5 {
                let sa = ((r + 2.5 - ds) / 3.0).clamp(0.0, 1.0) * 0.35;
                blend_pixel(img, x, y, shadow, sa);
            }

            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            if d <= r + 1.0 {
                let outer_cov = (r + 0.7 - d).clamp(0.0, 1.0);
                if d >= r - 1.4 {
                    blend_pixel(img, x, y, white, outer_cov);
                } else {
                    blend_pixel(img, x, y, col, 1.0);
                }
            }
        }
    }

    let label = number.to_string();
    let text_col = if col.r as u32 * 299 + col.g as u32 * 587 + col.b as u32 * 114 > 170_000 {
        RgbColor { r: 18, g: 22, b: 34 }
    } else {
        white
    };
    render_gdi_text_centered(img, cx, cy, &label, text_col, (r * 1.15) as i32);
}

fn draw_text_label(img: &mut RgbaImage, x: f32, y: f32, text: &str, col: RgbColor, font_size: f32) {
    if text.trim().is_empty() {
        return;
    }
    render_gdi_text_pill(img, x, y, text, col, font_size.max(14.0) as i32);
}

#[cfg(windows)]
fn render_gdi_text_centered(img: &mut RgbaImage, cx: f32, cy: f32, text: &str, col: RgbColor, font_px: i32) {
    render_gdi_text_internal(img, cx, cy, text, col, font_px, true, false);
}

#[cfg(windows)]
fn render_gdi_text_pill(img: &mut RgbaImage, x: f32, y: f32, text: &str, col: RgbColor, font_px: i32) {
    render_gdi_text_internal(img, x, y, text, col, font_px, false, true);
}

#[cfg(not(windows))]
fn render_gdi_text_centered(_img: &mut RgbaImage, _cx: f32, _cy: f32, _text: &str, _col: RgbColor, _font_px: i32) {}

#[cfg(not(windows))]
fn render_gdi_text_pill(_img: &mut RgbaImage, _x: f32, _y: f32, _text: &str, _col: RgbColor, _font_px: i32) {}

/// Renders crisp Windows `Segoe UI Bold` text via a temporary 32-bit DIBSection and alpha-blends it onto `img`.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn render_gdi_text_internal(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    text: &str,
    col: RgbColor,
    font_px: i32,
    centered: bool,
    with_pill: bool,
) {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn DeleteDC(hdc: *mut c_void) -> i32;
        fn CreateDIBSection(
            hdc: *mut c_void,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut u8,
            h_section: *mut c_void,
            offset: u32,
        ) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn DeleteObject(h: *mut c_void) -> i32;
        fn CreateFontW(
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
        ) -> *mut c_void;
        fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
        fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn DrawTextW(hdc: *mut c_void, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    }

    const DT_CALCRECT: u32 = 0x0400;
    const DT_NOPREFIX: u32 = 0x0800;
    const DT_SINGLELINE: u32 = 0x0020;

    let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let face_w: Vec<u16> = "Segoe UI".encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            return;
        }
        let font = CreateFontW(
            -font_px,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            1,
            0,
            0,
            4, // ANTIALIASED_QUALITY (clean grayscale mask, no RGB subpixel fringing)
            0,
            face_w.as_ptr(),
        );
        let old_font = SelectObject(hdc, font);

        let mut calc = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        DrawTextW(hdc, text_w.as_ptr(), -1, &mut calc, DT_CALCRECT | DT_NOPREFIX | DT_SINGLELINE);
        let tw = (calc.right - calc.left).max(1) + 4;
        let th = (calc.bottom - calc.top).max(1) + 4;

        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: tw,
            bi_height: -th, // top-down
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
        let hbm = CreateDIBSection(hdc, &bmi, 0, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            SelectObject(hdc, old_font);
            DeleteObject(font);
            DeleteDC(hdc);
            return;
        }

        let old_bm = SelectObject(hdc, hbm);
        // Zero buffer (black background) and draw white text to extract clean coverage alpha
        std::ptr::write_bytes(bits, 0, (tw * th * 4) as usize);
        SetBkMode(hdc, 1);
        SetTextColor(hdc, 0x00FF_FFFF);
        let mut draw_rc = Rect {
            left: 2,
            top: 2,
            right: tw,
            bottom: th,
        };
        DrawTextW(hdc, text_w.as_ptr(), -1, &mut draw_rc, DT_NOPREFIX | DT_SINGLELINE);

        let origin_x = if centered { (x - tw as f32 * 0.5).round() as i32 } else { x.round() as i32 };
        let origin_y = if centered { (y - th as f32 * 0.5).round() as i32 } else { y.round() as i32 };

        if with_pill {
            let px1 = origin_x as f32 - 8.0;
            let py1 = origin_y as f32 - 4.0;
            let px2 = (origin_x + tw) as f32 + 8.0;
            let py2 = (origin_y + th) as f32 + 4.0;
            let dark_bg = RgbColor { r: 12, g: 16, b: 28 };
            for py in (py1.floor() as i32)..=(py2.ceil() as i32) {
                for px in (px1.floor() as i32)..=(px2.ceil() as i32) {
                    blend_pixel(img, px, py, dark_bg, 0.84);
                }
            }
            draw_rect_aa(img, px1, py1, px2, py2, col, 1.2);
        }

        let slice = std::slice::from_raw_parts(bits, (tw * th * 4) as usize);
        for row in 0..th {
            for col_x in 0..tw {
                let idx = ((row * tw + col_x) * 4) as usize;
                let cov = slice[idx + 1] as f32 / 255.0;
                if cov > 0.02 {
                    blend_pixel(img, origin_x + col_x, origin_y + row, col, cov);
                }
            }
        }

        SelectObject(hdc, old_bm);
        SelectObject(hdc, old_font);
        DeleteObject(hbm);
        DeleteObject(font);
        DeleteDC(hdc);
    }
}

pub fn render_annotation(img: &mut RgbaImage, ann: &Annotation) {
    match ann {
        Annotation::Arrow { x1, y1, x2, y2, color, width } => {
            draw_arrow_aa(img, *x1, *y1, *x2, *y2, *color, *width);
        }
        Annotation::Line { x1, y1, x2, y2, color, width } => {
            draw_segment_aa(img, *x1, *y1, *x2, *y2, *color, *width, 1.0);
        }
        Annotation::Rect { x1, y1, x2, y2, color, width } => {
            draw_rect_aa(img, *x1, *y1, *x2, *y2, *color, *width);
        }
        Annotation::Ellipse { x1, y1, x2, y2, color, width } => {
            draw_ellipse_aa(img, *x1, *y1, *x2, *y2, *color, *width);
        }
        Annotation::Highlighter { points, color, width } => {
            draw_highlighter(img, points, *color, *width);
        }
        Annotation::Blur { x1, y1, x2, y2, block_size } => {
            apply_pixelate(img, *x1, *y1, *x2, *y2, *block_size);
        }
        Annotation::Redact { x1, y1, x2, y2, color } => {
            apply_redact(img, *x1, *y1, *x2, *y2, *color);
        }
        Annotation::Step { x, y, number, color, radius } => {
            draw_step_badge(img, *x, *y, *number, *color, *radius);
        }
        Annotation::Text { x, y, text, color, font_size } => {
            draw_text_label(img, *x, *y, text, *color, *font_size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_step_numbering_work() {
        let img = RgbaImage::from_pixel(100, 100, Rgba([20, 20, 30, 255]));
        let mut doc = EditorDocument::new(img);
        assert_eq!(doc.next_step_number(), 1);

        doc.push(Annotation::Step {
            x: 20.0,
            y: 20.0,
            number: 1,
            color: RgbColor::PALETTE[0],
            radius: 16.0,
        });
        assert_eq!(doc.next_step_number(), 2);

        assert!(doc.undo());
        assert_eq!(doc.next_step_number(), 1);
        assert!(doc.redo());
        assert_eq!(doc.next_step_number(), 2);
    }

    #[test]
    fn renders_shapes_and_pixelates_region() {
        let mut img = RgbaImage::from_pixel(120, 120, Rgba([255, 255, 255, 255]));
        // Paint half black so pixelation averages to gray
        for y in 0..40 {
            for x in 0..20 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let mut doc = EditorDocument::new(img);
        doc.push(Annotation::Arrow {
            x1: 50.0,
            y1: 50.0,
            x2: 100.0,
            y2: 100.0,
            color: RgbColor::PALETTE[0],
            width: 4.0,
        });
        doc.push(Annotation::Blur {
            x1: 0.0,
            y1: 0.0,
            x2: 40.0,
            y2: 40.0,
            block_size: 40,
        });
        let rendered = doc.render(None);
        // Pixelated corner should now be ~127 gray instead of pure 0 black
        assert!(rendered.get_pixel(5, 5)[0] > 80);
        // Arrow midpoint should have red tint
        assert!(rendered.get_pixel(75, 75)[0] > 200);
        assert!(rendered.get_pixel(75, 75)[1] < 150);
    }

    #[test]
    fn thin_stroke_renders_narrow_line() {
        let img = RgbaImage::from_pixel(60, 20, Rgba([0, 0, 0, 255]));
        let mut doc = EditorDocument::new(img);
        doc.push(Annotation::Line {
            x1: 10.0,
            y1: 10.0,
            x2: 50.0,
            y2: 10.0,
            color: RgbColor::PALETTE[5],
            width: 1.4,
        });
        let rendered = doc.render(None);
        let painted_rows = (0..20)
            .filter(|&y| rendered.get_pixel(30, y)[0] > 16)
            .count();
        assert!(painted_rows <= 3, "expected narrow <=3px line, got {painted_rows}px");
    }

    #[test]
    fn solid_redact_irreversibly_replaces_pixels() {
        let mut img = RgbaImage::from_pixel(40, 40, Rgba([250, 120, 40, 255]));
        img.put_pixel(15, 15, Rgba([10, 250, 10, 255]));
        let mut doc = EditorDocument::new(img);
        doc.push(Annotation::Redact {
            x1: 10.0,
            y1: 10.0,
            x2: 25.0,
            y2: 25.0,
            color: RgbColor::PALETTE[RgbColor::INK_BLACK_IDX],
        });
        let rendered = doc.render(None);
        assert_eq!(*rendered.get_pixel(15, 15), Rgba([11, 15, 25, 255]));
        assert_eq!(*rendered.get_pixel(5, 5), Rgba([250, 120, 40, 255]));
    }
}
