//! Modern Frosted Viewfinder + Luminous Shutter Aperture Ring icon renderer.
//! Provides both the squircle Master Icon (for window titlebars and Settings view)
//! and the 100% transparent-background Tray Icon (for dark and light taskbars).

#[cfg(windows)]
use std::ffi::c_void;

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

#[inline]
fn blend(bg: (f32, f32, f32, f32), fg: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let a = fg.3 + bg.3 * (1.0 - fg.3);
    if a <= 0.0001 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let r = (fg.0 * fg.3 + bg.0 * bg.3 * (1.0 - fg.3)) / a;
    let g = (fg.1 * fg.3 + bg.1 * bg.3 * (1.0 - fg.3)) / a;
    let b = (fg.2 * fg.3 + bg.2 * bg.3 * (1.0 - fg.3)) / a;
    (r, g, b, a)
}

#[inline]
fn sd_rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, rad: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - rad);
    let qy = (py - cy).abs() - (hy - rad);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad
}

/// Signed distance to the 4-corner precision viewfinder brackets.
fn sd_viewfinder_brackets(px: f32, py: f32, half_extent: f32, corner_r: f32, half_stroke: f32, mid_gap: f32) -> f32 {
    let d_box = sd_rbox(px, py, 16.0, 16.0, half_extent, half_extent, corner_r);
    let d_ring = d_box.abs() - half_stroke;
    let gap_x = (px - 16.0).abs() - mid_gap;
    let gap_y = (py - 16.0).abs() - mid_gap;
    let d_mid_cut = gap_x.min(gap_y);
    d_ring.max(-d_mid_cut)
}

/// Renders the Master Icon as top-down straight RGBA (`size * size * 4` bytes).
pub fn render_master_icon_rgba(size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let scale = 32.0 / size as f32;
    let aa = (scale * 0.85).max(0.14);
    let ss = if size <= 32 { 6 } else if size <= 64 { 4 } else { 2 };
    let ss_f = ss as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss_f) * scale;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss_f) * scale;
                    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

                    // 1. Unified obsidian smoked glass squircle (#111A2E -> #070B14)
                    let d_sq = sd_rbox(px, py, 16.0, 16.0, 14.6, 14.6, 6.8);
                    let cov_sq = smoothstep(aa, -aa, d_sq);
                    if cov_sq > 0.001 {
                        let ty = ((py - 1.4) / 29.2).clamp(0.0, 1.0);
                        let mut bg_r = lerp(17.0, 7.0, ty);
                        let mut bg_g = lerp(26.0, 11.0, ty);
                        let mut bg_b = lerp(46.0, 20.0, ty);

                        let d_tl = (px - 8.5).hypot(py - 8.0);
                        let glow_tl = (1.0 - (d_tl / 16.5)).clamp(0.0, 1.0).powi(2) * 0.16;
                        bg_r = lerp(bg_r, 56.0, glow_tl);
                        bg_g = lerp(bg_g, 189.0, glow_tl);
                        bg_b = lerp(bg_b, 248.0, glow_tl);

                        let d_br = (px - 23.5).hypot(py - 23.5);
                        let glow_br = (1.0 - (d_br / 15.0)).clamp(0.0, 1.0).powi(2) * 0.12;
                        bg_r = lerp(bg_r, 94.0, glow_br);
                        bg_g = lerp(bg_g, 234.0, glow_br);
                        bg_b = lerp(bg_b, 212.0, glow_br);

                        col = (bg_r, bg_g, bg_b, cov_sq);

                        if d_sq > -1.35 {
                            let rim_cov = smoothstep(-1.15, -0.35, d_sq) * cov_sq;
                            let top_highlight = lerp(0.28, 0.07, ty);
                            col = blend(col, (255.0, 255.0, 255.0, rim_cov * top_highlight));
                        }

                        // Frosted inner lens
                        let d_lens = sd_rbox(px, py, 16.0, 16.0, 8.6, 8.6, 3.0);
                        let cov_lens = smoothstep(aa, -aa, d_lens);
                        if cov_lens > 0.001 {
                            col = blend(col, (255.0, 255.0, 255.0, cov_lens * 0.055));
                        }
                    }

                    // 2. Bold symmetric 4-corner Viewfinder Brackets (#FFFFFF -> #CBD5E1)
                    let d_vf = sd_viewfinder_brackets(px, py, 8.6, 3.2, 1.25, 3.4);
                    let cov_vf = smoothstep(aa, -aa, d_vf);
                    if cov_vf > 0.001 {
                        let t_vf = ((px + py - 14.0) / 28.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(255.0, 203.0, t_vf),
                                lerp(255.0, 213.0, t_vf),
                                lerp(255.0, 225.0, t_vf),
                                cov_vf,
                            ),
                        );
                    }

                    // 3. Centered luminous shutter aperture ring (#5EEAD4 -> #38BDF8) + soft halo
                    let r_center = (px - 16.0).hypot(py - 16.0);
                    let halo = (1.0 - ((r_center - 3.6).abs() / 3.8)).clamp(0.0, 1.0).powi(2) * 0.22;
                    if halo > 0.001 && cov_sq > 0.001 {
                        col = blend(col, (94.0, 234.0, 212.0, halo));
                    }
                    let d_ring = (r_center - 3.6).abs() - 0.95;
                    let cov_ring = smoothstep(aa, -aa, d_ring);
                    if cov_ring > 0.001 {
                        let t_ring = ((px - 11.4 + (py - 11.4)) / 18.4).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(94.0, 56.0, t_ring),
                                lerp(234.0, 189.0, t_ring),
                                lerp(212.0, 248.0, t_ring),
                                cov_ring,
                            ),
                        );
                    }

                    // 4. Crisp offset lens glint (14.7, 14.7)
                    let d_glint = (px - 14.7).hypot(py - 14.7) - 0.85;
                    let cov_glint = smoothstep(aa, -aa, d_glint);
                    if cov_glint > 0.001 {
                        col = blend(col, (255.0, 255.0, 255.0, cov_glint * 0.92));
                    }

                    // 5. Signature emerald (#22C55E) capture indicator dot at (21.4, 10.6)
                    let d_dot = (px - 21.4).hypot(py - 10.6) - 1.35;
                    let cov_dot = smoothstep(aa, -aa, d_dot);
                    if cov_dot > 0.001 {
                        col = blend(col, (34.0, 197.0, 94.0, cov_dot));
                    }

                    acc.0 += col.0 * col.3;
                    acc.1 += col.1 * col.3;
                    acc.2 += col.2 * col.3;
                    acc.3 += col.3;
                }
            }

            let samples = (ss * ss) as f32;
            let a = (acc.3 / samples).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            if a > 0.001 {
                out[idx] = (acc.0 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc.1 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc.2 / acc.3).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Transparent-background 32x32 Tray Icon (NO squircle): bold symmetric white Viewfinder +
/// luminous Mint-Cyan Aperture Ring + Emerald capture dot with a dark contrast keyline.
#[cfg(windows)]
pub unsafe fn create_tray_icon() -> *mut c_void {
    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: *mut c_void,
        hbm_color: *mut c_void,
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateIconIndirect(piconinfo: *const IconInfo) -> *mut c_void;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    let w = 32usize;
    let h = 32usize;
    let mut pixels = vec![0u32; w * h];
    let aa = 0.25f32;

    for y in 0..h {
        for x in 0..w {
            let mut acc = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) * 0.25;
                    let py = y as f32 + (sy as f32 + 0.5) * 0.25;
                    let mut col = (0.0f32, 0.0f32, 0.0f32, 0.0f32);

                    // 1. Symmetric crisp white viewfinder brackets + dark contrast keyline
                    let d_vf = sd_viewfinder_brackets(px, py, 11.4, 3.8, 1.65, 4.2);
                    let cov_vf_key = smoothstep(aa, -aa, d_vf - 0.65);
                    if cov_vf_key > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_vf_key * 0.65));
                    }
                    let cov_vf = smoothstep(aa, -aa, d_vf);
                    if cov_vf > 0.001 {
                        let t_vf = ((px + py - 10.0) / 36.0).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(255.0, 226.0, t_vf),
                                lerp(255.0, 232.0, t_vf),
                                lerp(255.0, 240.0, t_vf),
                                cov_vf,
                            ),
                        );
                    }

                    // 2. Centered luminous shutter aperture ring (#5EEAD4 -> #38BDF8) + keyline
                    let r_center = (px - 16.0).hypot(py - 16.0);
                    let d_ring = (r_center - 4.15).abs() - 1.25;
                    let cov_ring_key = smoothstep(aa, -aa, d_ring - 0.65);
                    if cov_ring_key > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_ring_key * 0.65));
                    }
                    let cov_ring = smoothstep(aa, -aa, d_ring);
                    if cov_ring > 0.001 {
                        let t_ring = ((px - 10.6 + (py - 10.6)) / 21.6).clamp(0.0, 1.0);
                        col = blend(
                            col,
                            (
                                lerp(94.0, 56.0, t_ring),
                                lerp(234.0, 189.0, t_ring),
                                lerp(212.0, 248.0, t_ring),
                                cov_ring,
                            ),
                        );
                    }

                    // 3. Signature emerald capture dot (23.6, 8.4)
                    let d_dot = (px - 23.6).hypot(py - 8.4) - 1.75;
                    let cov_dot_key = smoothstep(aa, -aa, d_dot - 0.55);
                    if cov_dot_key > 0.001 {
                        col = blend(col, (6.0, 10.0, 18.0, cov_dot_key * 0.65));
                    }
                    let cov_dot = smoothstep(aa, -aa, d_dot);
                    if cov_dot > 0.001 {
                        col = blend(col, (34.0, 197.0, 94.0, cov_dot));
                    }

                    acc.0 += col.0 * col.3;
                    acc.1 += col.1 * col.3;
                    acc.2 += col.2 * col.3;
                    acc.3 += col.3;
                }
            }
            let a = (acc.3 / 16.0).clamp(0.0, 1.0);
            if a > 0.001 {
                let r = (acc.0 / acc.3).round().clamp(0.0, 255.0) as u32;
                let g = (acc.1 / acc.3).round().clamp(0.0, 255.0) as u32;
                let b = (acc.2 / acc.3).round().clamp(0.0, 255.0) as u32;
                let au = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                // Premultiplied BGRA in memory (little-endian u32 ARGB)
                let pr = (r * au + 127) / 255;
                let pg = (g * au + 127) / 255;
                let pb = (b * au + 127) / 255;
                pixels[y * w + x] = (au << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }
    }

    let mask = vec![0u8; (w * h) / 8];
    let hbm_color = CreateBitmap(w as i32, h as i32, 1, 32, pixels.as_ptr() as *const c_void);
    let hbm_mask = CreateBitmap(w as i32, h as i32, 1, 1, mask.as_ptr() as *const c_void);
    let info = IconInfo {
        f_icon: 1,
        x_hotspot: 0,
        y_hotspot: 0,
        hbm_mask,
        hbm_color,
    };
    let icon = CreateIconIndirect(&info);
    DeleteObject(hbm_color);
    DeleteObject(hbm_mask);
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_icon_renders_squircle_with_transparent_corners_and_opaque_center() {
        let rgba = render_master_icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        // Corner (0,0) should be outside squircle -> transparent
        assert_eq!(rgba[3], 0);
        // Center (16,16) should be inside squircle -> opaque
        let center_idx = (16 * 32 + 16) * 4;
        assert_eq!(rgba[center_idx + 3], 255);
    }
}
