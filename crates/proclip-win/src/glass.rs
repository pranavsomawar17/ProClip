//! Liquid Glass visual primitives, color blending, and OS Acrylic backdrop helpers.

use crate::win32::*;
use std::ffi::c_void;
use std::ptr::null_mut;

pub const BACKDROP_PRESETS: [(&str, u8, u8); 6] = [
    ("Liquid Glass 82% (Default)", 210, 165),
    ("Ultra Airy 60% (Clear)", 153, 105),
    ("Airy Glass 72% (Light)", 184, 130),
    ("Frosted 90% (Balanced)", 230, 195),
    ("Frosted Dense 95% (Crisp)", 242, 220),
    ("Solid Matte 100% (Opaque)", 255, 255),
];

/// Splits a Win32 `COLORREF` (`0x00BBGGRR`) into `(r, g, b)`.
pub fn rgb_parts(color: DWORD) -> (u8, u8, u8) {
    (
        (color & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        ((color >> 16) & 0xFF) as u8,
    )
}

/// Blends two `COLORREF` values by `weight_b / denom` (`0..=denom`).
pub fn mix_rgb(a: DWORD, b: DWORD, weight_b: i32, denom: i32) -> DWORD {
    let (ar, ag, ab) = rgb_parts(a);
    let (br, bg, bb) = rgb_parts(b);
    let d = denom.max(1);
    let w = weight_b.clamp(0, d);
    let lerp = |ca: u8, cb: u8| -> u8 {
        (((ca as i32) * (d - w) + (cb as i32) * w) / d).clamp(0, 255) as u8
    };
    rgb(lerp(ar, br), lerp(ag, bg), lerp(ab, bb))
}

/// Renders a smooth vertical linear gradient across `rc` via `msimg32::GradientFill`.
pub unsafe fn fill_vertical_gradient(hdc: HDC, rc: &RECT, top: DWORD, bot: DWORD) {
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return;
    }
    let (tr, tg, tb) = rgb_parts(top);
    let (br, bg, bb) = rgb_parts(bot);
    let verts = [
        TRIVERTEX {
            x: rc.left,
            y: rc.top,
            Red: (tr as u16) << 8,
            Green: (tg as u16) << 8,
            Blue: (tb as u16) << 8,
            Alpha: 0xFF00,
        },
        TRIVERTEX {
            x: rc.right,
            y: rc.bottom,
            Red: (br as u16) << 8,
            Green: (bg as u16) << 8,
            Blue: (bb as u16) << 8,
            Alpha: 0xFF00,
        },
    ];
    let rect_mesh = GRADIENT_RECT {
        UpperLeft: 0,
        LowerRight: 1,
    };
    GradientFill(
        hdc,
        verts.as_ptr(),
        2,
        &rect_mesh as *const GRADIENT_RECT as *const c_void,
        1,
        GRADIENT_FILL_RECT_V,
    );
}

/// Draws a clean flat rounded/square surface without glass sheen or gradient gloss.
pub unsafe fn draw_flat_surface(
    hdc: HDC,
    rc: &RECT,
    radius: i32,
    brush_base: HBRUSH,
    pen_border: HPEN,
) {
    let old_b = SelectObject(hdc, brush_base);
    let old_p = SelectObject(hdc, pen_border);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius.max(1), radius.max(1));
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
}

/// Dispatches between Liquid Glass gradient/rim styling and clean flat matte surface styling.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_surface(
    hdc: HDC,
    rc: &RECT,
    radius: i32,
    glass_style: bool,
    brush_base: HBRUSH,
    pen_border: HPEN,
    top_tint: DWORD,
    bot_tint: DWORD,
    brush_sheen: HBRUSH,
) {
    if glass_style {
        draw_glass_surface(hdc, rc, radius, brush_base, pen_border, top_tint, bot_tint, brush_sheen);
    } else {
        draw_flat_surface(hdc, rc, radius, brush_base, pen_border);
    }
}

/// Draws a rounded Liquid Glass card/pill with subtle vertical glass gradient and a 1px specular top rim.
pub unsafe fn draw_glass_surface(
    hdc: HDC,
    rc: &RECT,
    radius: i32,
    brush_base: HBRUSH,
    pen_border: HPEN,
    top_tint: DWORD,
    bot_tint: DWORD,
    brush_sheen: HBRUSH,
) {
    let old_b = SelectObject(hdc, brush_base);
    let old_p = SelectObject(hdc, pen_border);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);

    let inset_x = (radius / 3).max(4);
    if (rc.right - rc.left) > inset_x * 2 + 4 && (rc.bottom - rc.top) > 10 {
        let grad_rc = RECT {
            left: rc.left + 2,
            top: rc.top + 2,
            right: rc.right - 2,
            bottom: rc.bottom - 2,
        };
        if radius <= 4 {
            fill_vertical_gradient(hdc, &grad_rc, top_tint, bot_tint);
        } else {
            // Paint a gentle upper-half liquid sheen safely inside the rounded corners.
            let sheen_band = RECT {
                left: rc.left + inset_x,
                top: rc.top + 2,
                right: rc.right - inset_x,
                bottom: rc.top + ((rc.bottom - rc.top) / 2).clamp(4, 24),
            };
            fill_vertical_gradient(hdc, &sheen_band, top_tint, bot_tint);
        }
        let rim = RECT {
            left: rc.left + inset_x,
            top: rc.top + 1,
            right: rc.right - inset_x,
            bottom: rc.top + 2,
        };
        FillRect(hdc, &rim, brush_sheen);
    }
}

/// Draws a small centered downward chevron indicator on owner-drawn ComboBox controls.
pub unsafe fn draw_dropdown_chevron(hdc: HDC, rc: &RECT, dpi: i32, brush_fg: HBRUSH) {
    let cx = rc.right - scale_px(16, dpi);
    let cy = rc.top + (rc.bottom - rc.top) / 2;
    let bar_h = scale_px(2, dpi).max(1);
    for step in 0..4 {
        let half_w = scale_px(4 - step, dpi).max(1);
        let seg = RECT {
            left: cx - half_w,
            top: cy - scale_px(2, dpi) + step * bar_h,
            right: cx + half_w,
            bottom: cy - scale_px(2, dpi) + (step + 1) * bar_h,
        };
        FillRect(hdc, &seg, brush_fg);
    }
}

unsafe extern "system" fn backdrop_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Creates a passive, non-focusable, click-through OS Acrylic backdrop window placed
/// behind the main ProClip popup so background desktop/windows blur smoothly.
pub unsafe fn create_backdrop_window(instance: HINSTANCE) -> HWND {
    let class_name = to_wide("ProClipGlassBackdrop");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
        style: 0,
        lpfnWndProc: backdrop_wnd_proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: GetStockObject(NULL_BRUSH),
        lpszMenuName: null_ptr(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: null_mut(),
    };
    let _ = RegisterClassExW(&wc);
    create_window_simple(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
        "ProClipGlassBackdrop",
        "",
        WS_POPUP,
        0,
        0,
        10,
        10,
        null_mut(),
        0,
        instance,
    )
}

/// Applies Liquid Glass translucency (`LWA_ALPHA`), exact corner radius, DWM styling,
/// and OS Acrylic blur-behind.
pub unsafe fn configure_glass_appearance(
    hwnd_main: HWND,
    hwnd_glass: HWND,
    win_w: i32,
    win_h: i32,
    dpi: i32,
    bg_color: DWORD,
    border_color: DWORD,
    corner_radius: i32,
    dark_mode: bool,
    backdrop_idx: usize,
    custom_opacity_pct: Option<u8>,
) -> bool {
    let (win_alpha, acrylic_alpha) = if let Some(pct) = custom_opacity_pct {
        let p = pct.clamp(35, 100) as u16;
        let wa = ((p * 255 + 50) / 100).min(255) as u8;
        let aa = if p >= 100 { 255 } else { ((p * 215) / 100) as u8 };
        (wa, aa)
    } else {
        let (_, wa, aa) = BACKDROP_PRESETS[backdrop_idx % BACKDROP_PRESETS.len()];
        (wa, aa)
    };

    let dwm_handled = apply_dwm_window_style(hwnd_main, border_color, corner_radius, dark_mode);
    apply_window_opacity(hwnd_main, win_alpha);

    if !dwm_handled && corner_radius > 0 {
        let diam = scale_px(corner_radius * 2, dpi).max(4);
        let rgn = CreateRoundRectRgn(0, 0, win_w + 1, win_h + 1, diam, diam);
        if !rgn.is_null() {
            SetWindowRgn(hwnd_main, rgn, 1);
        }
    } else {
        SetWindowRgn(hwnd_main, null_mut(), 1);
    }

    if !hwnd_glass.is_null() {
        let want_acrylic = win_alpha < 255;
        let glass_dwm =
            apply_dwm_window_style(hwnd_glass, border_color, corner_radius, dark_mode);
        if !glass_dwm && corner_radius > 0 {
            let diam = scale_px(corner_radius * 2, dpi).max(4);
            let rgn = CreateRoundRectRgn(0, 0, win_w + 1, win_h + 1, diam, diam);
            if !rgn.is_null() {
                SetWindowRgn(hwnd_glass, rgn, 1);
            }
        } else {
            SetWindowRgn(hwnd_glass, null_mut(), 1);
        }
        let abgr_tint = ((acrylic_alpha as DWORD) << 24) | (bg_color & 0x00FF_FFFF);
        let _ = apply_acrylic_composition(hwnd_glass, want_acrylic, abgr_tint);
    }

    dwm_handled
}

/// Keeps the Acrylic backdrop window aligned directly underneath `hwnd_main`.
pub unsafe fn sync_backdrop_window(
    hwnd_glass: HWND,
    hwnd_main: HWND,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    show: bool,
) {
    if hwnd_glass.is_null() {
        return;
    }
    if show {
        SetWindowPos(
            hwnd_glass,
            hwnd_main,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE,
        );
        ShowWindow(hwnd_glass, SW_SHOW);
        // Ensure hwnd_glass sits immediately below hwnd_main in Z-order.
        SetWindowPos(hwnd_main, null_mut(), x, y, w, h, SWP_NOACTIVATE);
    } else {
        ShowWindow(hwnd_glass, SW_HIDE);
    }
}
