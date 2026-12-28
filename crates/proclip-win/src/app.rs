//! ProClip Windows GUI — curved dark/customizable Win32 UI with large readable
//! fonts, image + animated GIF capture/preview/restore, Expand-only auto-paste,
//! click-outside dismissal, dedicated Expand key-value GUI, and Settings + Help.
//!
//! # Re-entrancy Safety
//! Every access to `STATE` (`RefCell<Option<AppState>>`) follows a strict
//! two-phase rule:
//! 1. Acquire `try_borrow()` / `try_borrow_mut()`, read/mutate pure Rust/SQLite
//!    state, copy small scalars/strings out, and **drop** the guard.
//! 2. Perform all Win32 message-sending calls (`SetWindowTextW`, `SendMessageW`,
//!    `ShowWindow`, `SetFocus`, `InvalidateRect`, `MoveWindow`) outside the borrow.
//!
//! Copyable Win32 handles, theme/brushes, and layout rectangles live in separate
//! `thread_local! Cell`s so `WM_PAINT`, `WM_DRAWITEM`, `WM_CTLCOLOR*`, and
//! subclassed `WNDPROC`s never contend with `STATE`.

use crate::glass::{
    configure_glass_appearance, create_backdrop_window, draw_surface, fill_vertical_gradient,
    mix_rgb, sync_backdrop_window, BACKDROP_PRESETS,
};
use crate::win32::*;
use proclip_core::imgutil::{decode_preview_frames, dib_to_png, image_to_dib, DecodedFrame};
use proclip_core::store::compute_hash;
use proclip_core::{sensitive, Config, EntryKind, EntrySummary, Expansion, ListFilter, Store};
use std::cell::{Cell, RefCell};
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ── hotkey & timer IDs ──────────────────────────────────────────────────────
const HOTKEY_HISTORY: i32 = 1; // Win + J
const HOTKEY_PINNED: i32 = 2;  // Win + Alt + J
const TIMER_GIF_FRAME: usize = 1;
const TIMER_SEARCH_DEBOUNCE: usize = 2;
const TIMER_PREVIEW_FULL: usize = 3;

// ── control IDs ─────────────────────────────────────────────────────────────
const ID_BTN_HISTORY: usize = 101;
const ID_BTN_PINNED: usize = 102;
const ID_BTN_EXPAND: usize = 103;
const ID_BTN_SETTINGS: usize = 104;
const ID_SEARCH: usize = 105;
const ID_LIST: usize = 106;
const ID_META: usize = 107;
const ID_PIN_BTN: usize = 108;
const ID_PREVIEW: usize = 109;
const ID_IMG_PREVIEW: usize = 110;
const ID_FOOTER: usize = 111;
const ID_BRAND_LBL: usize = 112;
const ID_COPY_BTN: usize = 113;
const ID_DEL_BTN: usize = 114;

const ID_EXP_KEY: usize = 201;
const ID_EXP_PIPE: usize = 202;
const ID_EXP_VAL: usize = 203;
const ID_EXP_ADD: usize = 204;
const ID_EXP_LIST: usize = 205;
const ID_EXP_STATUS: usize = 206;

const ID_SET_THEME_CB: usize = 301;
const ID_SET_BACKDROP_CB: usize = 302;
const ID_SET_FONT_CB: usize = 303;
const ID_SET_SIZE_CB: usize = 304;
const ID_SET_CORNER_CB: usize = 305;
const ID_SET_LISTW_CB: usize = 306;
const ID_SET_AUTOSTART_CB: usize = 307;
const ID_SET_RESET_BTN: usize = 308;
const ID_SET_STATUS: usize = 309;
const ID_HELP_TITLE: usize = 310;
const ID_HELP_TEXT: usize = 311;
const ID_SET_LBL_THEME: usize = 312;
const ID_SET_LBL_BACKDROP: usize = 313;
const ID_SET_LBL_FONT: usize = 314;
const ID_SET_LBL_SIZE: usize = 315;
const ID_SET_LBL_CORNER: usize = 316;
const ID_SET_LBL_LISTW: usize = 317;
const ID_SET_LBL_AUTOSTART: usize = 318;
const ID_SET_SURFACE_CB: usize = 319;
const ID_SET_BORDER_CB: usize = 320;
const ID_SET_BRAND_CB: usize = 321;
const ID_SET_MAXITEMS_CB: usize = 322;
const ID_SET_CAPTURE_IMG_CB: usize = 323;
const ID_SET_AUTOPASTE_CB: usize = 324;
const ID_SET_LBL_SURFACE: usize = 325;
const ID_SET_LBL_BORDER: usize = 326;
const ID_SET_LBL_BRAND: usize = 327;
const ID_SET_LBL_MAXITEMS: usize = 328;
const ID_SET_LBL_CAPTURE_IMG: usize = 329;
const ID_SET_LBL_AUTOPASTE: usize = 330;
const ID_SET_TAB_APPEAR: usize = 331;
const ID_SET_TAB_LAYOUT: usize = 332;
const ID_SET_TAB_BEHAVIOR: usize = 333;
const ID_SET_TAB_HELP: usize = 334;

const VK_J: i32 = 0x4A;
const VK_E: i32 = 0x45;
const LB_GETTOPINDEX: UINT = 0x018E;

// ── Theme & UI Preferences ──────────────────────────────────────────────────
#[derive(Copy, Clone)]
struct ThemePalette {
    name: &'static str,
    is_dark: bool,
    bg: DWORD,
    bg_bot: DWORD,
    panel: DWORD,
    card_top: DWORD,
    card_bot: DWORD,
    input: DWORD,
    btn: DWORD,
    btn_top: DWORD,
    btn_bot: DWORD,
    border: DWORD,
    sheen: DWORD,
    accent: DWORD,
    accent_bot: DWORD,
    text: DWORD,
    muted: DWORD,
    dark_fg: DWORD,
    gold: DWORD,
}

fn make_palette(
    name: &'static str,
    is_dark: bool,
    bg: DWORD,
    panel: DWORD,
    input: DWORD,
    btn: DWORD,
    border: DWORD,
    accent: DWORD,
    text: DWORD,
    muted: DWORD,
    dark_fg: DWORD,
    gold: DWORD,
) -> ThemePalette {
    let highlight = if is_dark { rgb(255, 255, 255) } else { rgb(255, 255, 255) };
    let depth = if is_dark { rgb(6, 8, 14) } else { rgb(210, 218, 232) };
    ThemePalette {
        name,
        is_dark,
        bg,
        bg_bot: mix_rgb(bg, depth, 22, 100),
        panel,
        card_top: mix_rgb(panel, highlight, if is_dark { 7 } else { 28 }, 100),
        card_bot: mix_rgb(panel, depth, if is_dark { 18 } else { 10 }, 100),
        input,
        btn,
        btn_top: mix_rgb(btn, highlight, if is_dark { 11 } else { 32 }, 100),
        btn_bot: mix_rgb(btn, depth, if is_dark { 16 } else { 8 }, 100),
        border,
        sheen: mix_rgb(border, highlight, if is_dark { 42 } else { 75 }, 100),
        accent,
        accent_bot: mix_rgb(accent, depth, 20, 100),
        text,
        muted,
        dark_fg,
        gold,
    }
}

fn palettes() -> [ThemePalette; 7] {
    [
        make_palette(
            "Liquid Obsidian",
            true,
            rgb(15, 22, 38),
            rgb(23, 33, 54),
            rgb(11, 17, 32),
            rgb(28, 39, 63),
            rgb(62, 118, 182),
            rgb(36, 164, 232),
            rgb(232, 241, 255),
            rgb(139, 163, 199),
            rgb(255, 255, 255),
            rgb(251, 191, 36),
        ),
        make_palette(
            "Kanagawa Dark",
            true,
            rgb(31, 31, 40),
            rgb(42, 42, 55),
            rgb(36, 36, 48),
            rgb(52, 54, 72),
            rgb(66, 70, 92),
            rgb(126, 156, 216),
            rgb(220, 215, 186),
            rgb(147, 153, 178),
            rgb(24, 24, 34),
            rgb(230, 195, 132),
        ),
        make_palette(
            "Midnight Blue",
            true,
            rgb(15, 23, 42),
            rgb(30, 41, 59),
            rgb(22, 32, 50),
            rgb(51, 65, 85),
            rgb(71, 85, 105),
            rgb(56, 189, 248),
            rgb(226, 232, 240),
            rgb(148, 163, 184),
            rgb(15, 23, 42),
            rgb(250, 204, 21),
        ),
        make_palette(
            "Nord Slate",
            true,
            rgb(46, 52, 64),
            rgb(59, 66, 82),
            rgb(52, 58, 72),
            rgb(67, 76, 94),
            rgb(76, 86, 106),
            rgb(136, 192, 208),
            rgb(236, 239, 244),
            rgb(163, 174, 192),
            rgb(36, 41, 51),
            rgb(235, 203, 139),
        ),
        make_palette(
            "Catppuccin Mocha",
            true,
            rgb(30, 30, 46),
            rgb(49, 50, 68),
            rgb(36, 39, 58),
            rgb(69, 71, 90),
            rgb(88, 91, 112),
            rgb(180, 190, 254),
            rgb(205, 214, 244),
            rgb(166, 173, 200),
            rgb(24, 24, 37),
            rgb(249, 226, 175),
        ),
        make_palette(
            "Emerald Dark",
            true,
            rgb(18, 26, 24),
            rgb(27, 40, 36),
            rgb(22, 33, 30),
            rgb(38, 56, 50),
            rgb(55, 80, 72),
            rgb(52, 211, 153),
            rgb(224, 242, 234),
            rgb(148, 176, 165),
            rgb(14, 22, 19),
            rgb(252, 211, 77),
        ),
        make_palette(
            "Light Clean",
            false,
            rgb(240, 244, 250),
            rgb(255, 255, 255),
            rgb(235, 239, 246),
            rgb(226, 232, 242),
            rgb(184, 196, 218),
            rgb(59, 130, 246),
            rgb(24, 30, 42),
            rgb(100, 110, 130),
            rgb(255, 255, 255),
            rgb(180, 100, 10),
        ),
    ]
}

const FONT_PRESETS: [(&str, i32, i32); 5] = [
    ("11 pt (Compact)", 11, 38),
    ("12 pt (Default)", 12, 42),
    ("13 pt (Comfortable)", 13, 45),
    ("14 pt (Large)", 14, 48),
    ("16 pt (XL)", 16, 54),
];

const SIZE_PRESETS: [(&str, i32, i32); 4] = [
    ("780 x 480 (Compact)", 780, 480),
    ("900 x 560 (Default)", 900, 560),
    ("1040 x 640 (Large)", 1040, 640),
    ("1160 x 700 (Wide)", 1160, 700),
];

const CORNER_PRESETS: [(&str, i32); 6] = [
    ("18 px (Liquid Glass)", 18),
    ("24 px (Ultra Curved)", 24),
    ("12 px (Rounded)", 12),
    ("6 px (Subtle)", 6),
    ("28 px (Pill Curve)", 28),
    ("0 px (Square)", 0),
];

const LIST_SPLIT_PRESETS: [(&str, i32); 4] = [
    ("42% (Balanced)", 42),
    ("34% (Compact)", 34),
    ("30% (Narrow)", 30),
    ("48% (Wide)", 48),
];

const SURFACE_PRESETS: [&str; 3] = [
    "Auto (Theme Default)",
    "Clean Solid (No Glass)",
    "Liquid Glass (All Themes)",
];

const BORDER_PRESETS: [(&str, i32); 4] = [
    ("1 px (Default)", 1),
    ("0 px (Borderless)", 0),
    ("2 px (Medium)", 2),
    ("3 px (Bold)", 3),
];

const BRAND_PRESETS: [(&str, bool); 2] = [
    ("Show ProClip Header", true),
    ("Hide Header Badge", false),
];

const MAX_ITEMS_PRESETS: [(&str, usize); 4] = [
    ("50 items (Default)", 50),
    ("25 items", 25),
    ("100 items", 100),
    ("200 items", 200),
];

const CAPTURE_IMG_PRESETS: [(&str, bool); 2] = [
    ("Enabled (PNG / GIF)", true),
    ("Disabled (Text only)", false),
];

const AUTOPASTE_PRESETS: [(&str, bool); 2] = [
    ("Auto-Paste (;expand)", true),
    ("Copy Only (No Paste)", false),
];

fn format_bytes(n: i64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum SettingsCategory {
    Appear,
    Layout,
    Behavior,
    Help,
}

#[derive(Copy, Clone)]
struct UiPrefs {
    theme_idx: usize,
    surface_idx: usize,
    backdrop_idx: usize,
    opacity_pct: Option<u8>,
    font_idx: usize,
    custom_font_pt: Option<i32>,
    size_idx: usize,
    custom_win_w: Option<i32>,
    custom_win_h: Option<i32>,
    corner_idx: usize,
    custom_corner_px: Option<i32>,
    border_w_idx: usize,
    custom_border_px: Option<i32>,
    list_split_idx: usize,
    custom_list_pct: Option<i32>,
    show_brand: bool,
    max_items_idx: usize,
    capture_images: bool,
    auto_paste_expand: bool,
}

impl UiPrefs {
    const fn const_default() -> Self {
        Self {
            theme_idx: 0,
            surface_idx: 0,
            backdrop_idx: 0,
            opacity_pct: None,
            font_idx: 1,
            custom_font_pt: None,
            size_idx: 1,
            custom_win_w: None,
            custom_win_h: None,
            corner_idx: 0,
            custom_corner_px: None,
            border_w_idx: 0,
            custom_border_px: None,
            list_split_idx: 0,
            custom_list_pct: None,
            show_brand: true,
            max_items_idx: 0,
            capture_images: true,
            auto_paste_expand: true,
        }
    }
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self::const_default()
    }
}

impl UiPrefs {
    fn path() -> Option<PathBuf> {
        std::env::var("LOCALAPPDATA")
            .ok()
            .map(|b| PathBuf::from(b).join("proclip").join("win-ui.conf"))
    }

    fn load() -> Self {
        let mut p = Self::default();
        let Some(path) = Self::path() else { return p };
        let Ok(raw) = std::fs::read_to_string(path) else { return p };
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim();
                match k.trim() {
                    "theme" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.theme_idx = n % palettes().len();
                        }
                    }
                    "surface" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.surface_idx = n % SURFACE_PRESETS.len();
                        }
                    }
                    "backdrop" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.backdrop_idx = n % BACKDROP_PRESETS.len();
                        }
                    }
                    "opacity_pct" => {
                        if let Ok(n) = v.parse::<u8>() {
                            p.opacity_pct = Some(n.clamp(35, 100));
                        }
                    }
                    "font" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.font_idx = n % FONT_PRESETS.len();
                        }
                    }
                    "font_pt" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_font_pt = Some(n.clamp(9, 22));
                        }
                    }
                    "size" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.size_idx = n % SIZE_PRESETS.len();
                        }
                    }
                    "win_width" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_win_w = Some(n.clamp(560, 1600));
                        }
                    }
                    "win_height" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_win_h = Some(n.clamp(340, 1000));
                        }
                    }
                    "corner" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.corner_idx = n % CORNER_PRESETS.len();
                        }
                    }
                    "corner_radius" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_corner_px = Some(n.clamp(0, 36));
                        }
                    }
                    "border_idx" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.border_w_idx = n % BORDER_PRESETS.len();
                        }
                    }
                    "border_width" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_border_px = Some(n.clamp(0, 4));
                        }
                    }
                    "list_split" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.list_split_idx = n % LIST_SPLIT_PRESETS.len();
                        }
                    }
                    "list_pct" => {
                        if let Ok(n) = v.parse::<i32>() {
                            p.custom_list_pct = Some(n.clamp(25, 65));
                        }
                    }
                    "show_brand" => {
                        p.show_brand = v != "0" && v != "false";
                    }
                    "max_items_idx" => {
                        if let Ok(n) = v.parse::<usize>() {
                            p.max_items_idx = n % MAX_ITEMS_PRESETS.len();
                        }
                    }
                    "capture_images" => {
                        p.capture_images = v != "0" && v != "false";
                    }
                    "auto_paste_expand" => {
                        p.auto_paste_expand = v != "0" && v != "false";
                    }
                    "curved" => {
                        if v == "0" || v == "false" {
                            p.corner_idx = 5;
                        }
                    }
                    _ => {}
                }
            }
        }
        p
    }

    fn save(self) {
        if let Some(path) = Self::path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut content = format!(
                "theme={}\nsurface={}\nbackdrop={}\nfont={}\nsize={}\ncorner={}\nborder_idx={}\nlist_split={}\nshow_brand={}\nmax_items_idx={}\ncapture_images={}\nauto_paste_expand={}\n",
                self.theme_idx,
                self.surface_idx,
                self.backdrop_idx,
                self.font_idx,
                self.size_idx,
                self.corner_idx,
                self.border_w_idx,
                self.list_split_idx,
                if self.show_brand { 1 } else { 0 },
                self.max_items_idx,
                if self.capture_images { 1 } else { 0 },
                if self.auto_paste_expand { 1 } else { 0 },
            );
            if let Some(pct) = self.opacity_pct {
                content.push_str(&format!("opacity_pct={pct}\n"));
            }
            if let Some(pt) = self.custom_font_pt {
                content.push_str(&format!("font_pt={pt}\n"));
            }
            if let (Some(w), Some(h)) = (self.custom_win_w, self.custom_win_h) {
                content.push_str(&format!("win_width={w}\nwin_height={h}\n"));
            }
            if let Some(cr) = self.custom_corner_px {
                content.push_str(&format!("corner_radius={cr}\n"));
            }
            if let Some(bw) = self.custom_border_px {
                content.push_str(&format!("border_width={bw}\n"));
            }
            if let Some(lp) = self.custom_list_pct {
                content.push_str(&format!("list_pct={lp}\n"));
            }
            let _ = std::fs::write(path, content);
        }
    }

    fn palette(self) -> ThemePalette {
        palettes()[self.theme_idx % palettes().len()]
    }

    fn is_glass_enabled(self) -> bool {
        match self.surface_idx {
            1 => false,
            2 => true,
            _ => self.theme_idx == 0,
        }
    }

    fn font_spec(self) -> (i32, i32) {
        if let Some(pt) = self.custom_font_pt {
            let pt = pt.clamp(9, 22);
            (pt, (pt * 3 + 6).max(34))
        } else {
            let (_, pt, row_h) = FONT_PRESETS[self.font_idx % FONT_PRESETS.len()];
            (pt, row_h)
        }
    }

    fn size_spec(self) -> (i32, i32) {
        let (_, dw, dh) = SIZE_PRESETS[self.size_idx % SIZE_PRESETS.len()];
        (
            self.custom_win_w.unwrap_or(dw).clamp(560, 1600),
            self.custom_win_h.unwrap_or(dh).clamp(340, 1000),
        )
    }

    fn corner_radius(self) -> i32 {
        self.custom_corner_px
            .unwrap_or_else(|| CORNER_PRESETS[self.corner_idx % CORNER_PRESETS.len()].1)
            .clamp(0, 36)
    }

    fn border_width(self) -> i32 {
        self.custom_border_px
            .unwrap_or_else(|| BORDER_PRESETS[self.border_w_idx % BORDER_PRESETS.len()].1)
            .clamp(0, 4)
    }

    fn list_pct(self) -> i32 {
        self.custom_list_pct
            .unwrap_or_else(|| LIST_SPLIT_PRESETS[self.list_split_idx % LIST_SPLIT_PRESETS.len()].1)
            .clamp(25, 65)
    }

    fn max_items(self) -> usize {
        MAX_ITEMS_PRESETS[self.max_items_idx % MAX_ITEMS_PRESETS.len()].1
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum ViewMode {
    History,
    Pinned,
    Expand,
    Settings,
}

#[derive(Clone)]
enum ListRow {
    Entry(EntrySummary),
    Expansion(Expansion),
}

impl ListRow {
    fn display_text(&self) -> String {
        match self {
            ListRow::Entry(e) => {
                let prefix = if e.is_pinned { "[PIN] " } else { "" };
                let clean = e.preview.replace(['\r', '\n'], " ");
                format!("{prefix}{clean}")
            }
            ListRow::Expansion(exp) => {
                let rep = exp.replacement.replace(['\r', '\n'], " ");
                format!("{}  ->  {rep}", exp.trigger)
            }
        }
    }
}

#[derive(Copy, Clone)]
struct UiHandles {
    dpi: i32,
    dwm_rounded: bool,
    win_w: i32,
    win_h: i32,
    row_h: i32,
    preview_w: i32,
    preview_h: i32,
    palette: ThemePalette,
    instance: HINSTANCE,
    hwnd_main: HWND,
    hwnd_glass: HWND,
    last_win_x: i32,
    last_win_y: i32,
    hwnd_brand_lbl: HWND,
    hwnd_btn_history: HWND,
    hwnd_btn_pinned: HWND,
    hwnd_btn_expand: HWND,
    hwnd_btn_settings: HWND,
    hwnd_search: HWND,
    hwnd_list: HWND,
    hwnd_meta: HWND,
    hwnd_copy_btn: HWND,
    hwnd_pin_btn: HWND,
    hwnd_del_btn: HWND,
    hwnd_preview: HWND,
    hwnd_img_preview: HWND,
    hwnd_footer: HWND,
    hwnd_exp_key: HWND,
    hwnd_exp_pipe: HWND,
    hwnd_exp_val: HWND,
    hwnd_exp_add: HWND,
    hwnd_exp_list: HWND,
    hwnd_exp_status: HWND,
    hwnd_set_tab_appear: HWND,
    hwnd_set_tab_layout: HWND,
    hwnd_set_tab_behavior: HWND,
    hwnd_set_tab_help: HWND,
    hwnd_set_theme: HWND,
    hwnd_set_surface: HWND,
    hwnd_set_backdrop: HWND,
    hwnd_set_brand: HWND,
    hwnd_set_font: HWND,
    hwnd_set_size: HWND,
    hwnd_set_corner: HWND,
    hwnd_set_border: HWND,
    hwnd_set_listw: HWND,
    hwnd_set_maxitems: HWND,
    hwnd_set_capture_img: HWND,
    hwnd_set_autopaste: HWND,
    hwnd_set_autostart: HWND,
    hwnd_lbl_theme: HWND,
    hwnd_lbl_surface: HWND,
    hwnd_lbl_backdrop: HWND,
    hwnd_lbl_brand: HWND,
    hwnd_lbl_font: HWND,
    hwnd_lbl_size: HWND,
    hwnd_lbl_corner: HWND,
    hwnd_lbl_border: HWND,
    hwnd_lbl_listw: HWND,
    hwnd_lbl_maxitems: HWND,
    hwnd_lbl_capture_img: HWND,
    hwnd_lbl_autopaste: HWND,
    hwnd_lbl_autostart: HWND,
    hwnd_set_reset: HWND,
    hwnd_set_status: HWND,
    hwnd_help_title: HWND,
    hwnd_help_text: HWND,
    font_ui: HFONT,
    font_bold: HFONT,
    font_small: HFONT,
    brush_bg: HBRUSH,
    brush_panel: HBRUSH,
    brush_input: HBRUSH,
    brush_accent: HBRUSH,
    brush_btn: HBRUSH,
    brush_sheen: HBRUSH,
    brush_dark_fg: HBRUSH,
    brush_text: HBRUSH,
    pen_border: HPEN,
    pen_accent: HPEN,
    rc_search: RECT,
    rc_left: RECT,
    rc_right: RECT,
    rc_preview_box: RECT,
    rc_exp_top: RECT,
    rc_exp_key: RECT,
    rc_exp_val: RECT,
    rc_exp_list: RECT,
    rc_set_left: RECT,
    rc_set_right: RECT,
    fmt_png: UINT,
    fmt_gif: UINT,
}

enum PreparedCapture {
    Text(String),
    Blob { mime: String, bytes: Vec<u8> },
}

struct StoreReadyPayload {
    store: Store,
    rows: Vec<ListRow>,
    expansions: Vec<Expansion>,
}

struct AppState {
    store: Option<Store>,
    pending_captures: Vec<PreparedCapture>,
    rows: Vec<ListRow>,
    expansions: Vec<Expansion>,
    current_is_pinned: bool,
    preview_frames: Vec<DecodedFrame>,
    preview_frame_idx: usize,
    preview_seq: usize,
    pending_media: Option<(String, String)>,
    loaded_mode: Option<ViewMode>,
    dirty_history: bool,
    dirty_pinned: bool,
    dirty_expand: bool,
    last_restored_hashes: Vec<(String, Instant)>,
    prev_foreground: Option<HWND>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static UI: Cell<Option<UiHandles>> = const { Cell::new(None) };
    static PREFS: Cell<UiPrefs> = const { Cell::new(UiPrefs::const_default()) };
    static VIEW: Cell<ViewMode> = const { Cell::new(ViewMode::History) };
    static SETTINGS_TAB: Cell<SettingsCategory> = const { Cell::new(SettingsCategory::Appear) };
    static IS_ACTIVATED: Cell<bool> = const { Cell::new(false) };
    static IN_MODAL: Cell<bool> = const { Cell::new(false) };
    static DROPDOWN_OPEN: Cell<bool> = const { Cell::new(false) };
    static IGNORE_SEARCH_CHANGE: Cell<bool> = const { Cell::new(false) };
    static SEARCH_DEBOUNCE_PENDING: Cell<bool> = const { Cell::new(false) };

    static ORIG_SEARCH_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_LIST_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_LIST_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_KEY_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_VAL_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_IMG_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
}

static PREVIEW_RESULT: Mutex<Option<(usize, Vec<DecodedFrame>)>> = Mutex::new(None);
static STORE_READY_RESULT: Mutex<Option<Result<StoreReadyPayload, String>>> = Mutex::new(None);

// ── diagnostics & panic helpers ─────────────────────────────────────────────
fn log_msg(msg: &str) {
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(&base).join("proclip");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("proclip-win.log");
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(f, "[{}] {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        }
    }
}

fn log_panic(where_str: &str, payload: Box<dyn std::any::Any + Send>) {
    let msg = if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    };
    log_msg(&format!("PANIC caught in {where_str}: {msg}"));
}

fn help_text_body() -> &'static str {
    "PROCLIP WINDOWS GUIDE & SHORTCUTS\r\n\
     =====================================\r\n\
     \r\n\
     Global Hotkeys:\r\n\
     • Win + J         : Open / Hide Clipboard History\r\n\
     • Win + Alt + J   : Open Pinned Snippets\r\n\
     \r\n\
     Inside ProClip:\r\n\
     • History / Pinned : Enter or Double-Click COPIES item (no auto-paste)\r\n\
     • Expand           : Triggering an Expand entry COPIES & AUTO-PASTES (Ctrl+V)\r\n\
     • Ctrl + P         : Pin / Unpin selected item\r\n\
     • Ctrl + E         : Switch to Expand tab\r\n\
     • Right-Click/Del  : Delete item or expansion immediately\r\n\
     • Esc / Click away : Close popup without disturbing external clicks\r\n\
     \r\n\
     Appearance, Glass & Behavior Settings:\r\n\
     • Click the gear icon and choose a category on the left:\r\n\
       1) Appearance        : Theme, Surface Look (Solid vs Liquid Glass),\r\n\
                              Transparency %, Header Badge.\r\n\
       2) Layout & Shape    : Corner Radius (0-28px), Border Width (0-3px),\r\n\
                              Text Size, Window Size, List Split %.\r\n\
       3) Clipboard & Expand: Max History Items, Capture Images,\r\n\
                              Expand Auto-Paste, Auto-Start.\r\n\
     • Exact custom overrides in %LOCALAPPDATA%\\proclip\\win-ui.conf:\r\n\
       opacity_pct=78, corner_radius=20, border_width=2, win_width=980,\r\n\
       win_height=600, list_pct=38, font_pt=13, show_brand=1\r\n\
     \r\n\
     Disable Windows Built-in Win+V:\r\n\
     • Windows Settings -> System -> Clipboard -> Clipboard history -> Off\r\n\
     \r\n\
     Files & Uninstall:\r\n\
     • Database & UI tweaks : %LOCALAPPDATA%\\proclip\\\r\n\
     • Config (optional)    : %APPDATA%\\proclip\\config.toml\r\n\
     • Diagnostic log       : %LOCALAPPDATA%\\proclip\\proclip-win.log\r\n\
     • Uninstall            : Run uninstall.bat in the ProClip folder"
}

// ── entry point ─────────────────────────────────────────────────────────────
pub fn run() -> anyhow::Result<()> {
    enable_dpi_awareness();
    log_msg("ProClip starting up");

    unsafe {
        let instance = GetModuleHandleW(null_ptr());
        if instance.is_null() {
            log_msg("FATAL: GetModuleHandleW returned null");
            anyhow::bail!("GetModuleHandleW failed");
        }
        let class_name = to_wide("ProClipWinClass");

        let existing = FindWindowW(class_name.as_ptr(), null_ptr());
        if !existing.is_null() {
            PostMessageW(existing, WM_APP_SHOW, 0, 0);
            return Ok(());
        }

        let prefs = UiPrefs::load();
        PREFS.set(prefs);

        let dpi = get_system_dpi();
        let sc = |v: i32| scale_px(v, dpi);
        let (base_w, base_h) = prefs.size_spec();
        let (pt_size, base_row_h) = prefs.font_spec();
        let win_w = sc(base_w);
        let win_h = sc(base_h);
        let row_h = sc(base_row_h);
        let pal = prefs.palette();

        let brush_bg = CreateSolidBrush(pal.bg);
        let brush_panel = CreateSolidBrush(pal.panel);
        let brush_input = CreateSolidBrush(pal.input);
        let brush_accent = CreateSolidBrush(pal.accent);
        let brush_btn = CreateSolidBrush(pal.btn);
        let brush_sheen = CreateSolidBrush(pal.sheen);
        let brush_dark_fg = CreateSolidBrush(pal.dark_fg);
        let brush_text = CreateSolidBrush(pal.text);
        let bw = prefs.border_width();
        let pen_border = if bw == 0 {
            CreatePen(5 /* PS_NULL */, 0, 0)
        } else {
            CreatePen(PS_SOLID, sc(bw).max(1), pal.border)
        };
        let pen_accent = CreatePen(PS_SOLID, sc(bw.max(1) + 1).max(1), pal.accent);

        let font_ui = make_ui_font("Segoe UI", pt_size, dpi, FW_NORMAL);
        let font_bold = make_ui_font("Segoe UI", pt_size, dpi, FW_SEMIBOLD);
        let font_small = make_ui_font("Segoe UI", (pt_size - 2).max(9), dpi, FW_NORMAL);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: brush_bg,
            lpszMenuName: null_ptr(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: null_mut(),
        };
        if RegisterClassExW(&wc) == 0 {
            log_msg("FATAL: RegisterClassExW returned 0");
            anyhow::bail!("RegisterClassExW failed");
        }

        let (x, y) = centered_origin(win_w, win_h);
        let hwnd_glass = create_backdrop_window(instance);
        let hwnd = create_window_simple(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            "ProClipWinClass",
            "ProClip",
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            0,
            instance,
        );
        if hwnd.is_null() {
            log_msg("FATAL: CreateWindowExW (main) returned null");
            anyhow::bail!("CreateWindowExW for main window failed");
        }

        // Register hotkeys and clipboard listener immediately so Win+J and Ctrl+C work right away
        // while SQLite opens in the background thread.
        if AddClipboardFormatListener(hwnd) == 0 {
            log_msg("WARNING: AddClipboardFormatListener failed");
        }

        let hk1 = RegisterHotKey(hwnd, HOTKEY_HISTORY, MOD_WIN | MOD_NOREPEAT, VK_J as UINT);
        let hk2 = RegisterHotKey(
            hwnd,
            HOTKEY_PINNED,
            MOD_WIN | MOD_ALT | MOD_NOREPEAT,
            VK_J as UINT,
        );
        if hk1 == 0 || hk2 == 0 {
            log_msg("WARNING: hotkey registration failed");
            IN_MODAL.set(true);
            let msg = to_wide(
                "Could not register Win+J or Win+Alt+J hotkey.\n\
                 Another app may be using this combination.",
            );
            let title = to_wide("ProClip Hotkey Warning");
            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
            IN_MODAL.set(false);
        }

        let hwnd_brand_lbl = create_window_simple(
            0, "STATIC", "ProClip", WS_CHILD | WS_VISIBLE,
            0, 0, 10, 10, hwnd, ID_BRAND_LBL, instance,
        );
        let hwnd_btn_history = create_window_simple(
            0, "BUTTON", "History", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_BTN_HISTORY, instance,
        );
        let hwnd_btn_pinned = create_window_simple(
            0, "BUTTON", "Pinned", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_BTN_PINNED, instance,
        );
        let hwnd_btn_expand = create_window_simple(
            0, "BUTTON", "Expand", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_BTN_EXPAND, instance,
        );
        let hwnd_btn_settings = create_window_simple(
            0, "BUTTON", "\u{2699}", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_BTN_SETTINGS, instance,
        );

        let hwnd_search = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | WS_VISIBLE | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            0, 0, 10, 10, hwnd, ID_SEARCH, instance,
        );
        let hwnd_list = create_window_simple(
            0, "LISTBOX", "",
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
            0, 0, 10, 10, hwnd, ID_LIST, instance,
        );
        apply_dark_scrollbar(hwnd_list);

        let hwnd_meta = create_window_simple(
            0, "STATIC", "", WS_CHILD | WS_VISIBLE,
            0, 0, 10, 10, hwnd, ID_META, instance,
        );
        let hwnd_copy_btn = create_window_simple(
            0, "BUTTON", "Copy", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_COPY_BTN, instance,
        );
        let hwnd_pin_btn = create_window_simple(
            0, "BUTTON", "Pin", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_PIN_BTN, instance,
        );
        let hwnd_del_btn = create_window_simple(
            0, "BUTTON", "Delete", WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            0, 0, 10, 10, hwnd, ID_DEL_BTN, instance,
        );
        let hwnd_preview = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
            0, 0, 10, 10, hwnd, ID_PREVIEW, instance,
        );
        apply_dark_scrollbar(hwnd_preview);

        let hwnd_img_preview = create_window_simple(
            0, "STATIC", "", WS_CHILD | SS_NOTIFY,
            0, 0, 10, 10, hwnd, ID_IMG_PREVIEW, instance,
        );

        // Secondary tabs (Expand / Settings) are created lazily on first open for fast startup.
        let hwnd_footer = create_window_simple(
            0, "STATIC", "", WS_CHILD | WS_VISIBLE,
            0, 0, 10, 10, hwnd, ID_FOOTER, instance,
        );

        subclass_ctrl(hwnd_search, search_proc, &ORIG_SEARCH_PROC);
        subclass_ctrl(hwnd_list, list_proc, &ORIG_LIST_PROC);
        subclass_ctrl(hwnd_img_preview, img_preview_proc, &ORIG_IMG_PROC);

        let fmt_png = RegisterClipboardFormatW(to_wide("PNG").as_ptr());
        let fmt_gif = RegisterClipboardFormatW(to_wide("GIF").as_ptr());

        UI.set(Some(UiHandles {
            dpi,
            dwm_rounded: false,
            win_w,
            win_h,
            row_h,
            preview_w: 100,
            preview_h: 100,
            palette: pal,
            instance,
            hwnd_main: hwnd,
            hwnd_glass,
            last_win_x: x,
            last_win_y: y,
            hwnd_brand_lbl,
            hwnd_btn_history,
            hwnd_btn_pinned,
            hwnd_btn_expand,
            hwnd_btn_settings,
            hwnd_search,
            hwnd_list,
            hwnd_meta,
            hwnd_copy_btn,
            hwnd_pin_btn,
            hwnd_del_btn,
            hwnd_preview,
            hwnd_img_preview,
            hwnd_footer,
            hwnd_exp_key: null_mut(),
            hwnd_exp_pipe: null_mut(),
            hwnd_exp_val: null_mut(),
            hwnd_exp_add: null_mut(),
            hwnd_exp_list: null_mut(),
            hwnd_exp_status: null_mut(),
            hwnd_set_tab_appear: null_mut(),
            hwnd_set_tab_layout: null_mut(),
            hwnd_set_tab_behavior: null_mut(),
            hwnd_set_tab_help: null_mut(),
            hwnd_set_theme: null_mut(),
            hwnd_set_surface: null_mut(),
            hwnd_set_backdrop: null_mut(),
            hwnd_set_brand: null_mut(),
            hwnd_set_font: null_mut(),
            hwnd_set_size: null_mut(),
            hwnd_set_corner: null_mut(),
            hwnd_set_border: null_mut(),
            hwnd_set_listw: null_mut(),
            hwnd_set_maxitems: null_mut(),
            hwnd_set_capture_img: null_mut(),
            hwnd_set_autopaste: null_mut(),
            hwnd_set_autostart: null_mut(),
            hwnd_lbl_theme: null_mut(),
            hwnd_lbl_surface: null_mut(),
            hwnd_lbl_backdrop: null_mut(),
            hwnd_lbl_brand: null_mut(),
            hwnd_lbl_font: null_mut(),
            hwnd_lbl_size: null_mut(),
            hwnd_lbl_corner: null_mut(),
            hwnd_lbl_border: null_mut(),
            hwnd_lbl_listw: null_mut(),
            hwnd_lbl_maxitems: null_mut(),
            hwnd_lbl_capture_img: null_mut(),
            hwnd_lbl_autopaste: null_mut(),
            hwnd_lbl_autostart: null_mut(),
            hwnd_set_reset: null_mut(),
            hwnd_set_status: null_mut(),
            hwnd_help_title: null_mut(),
            hwnd_help_text: null_mut(),
            font_ui,
            font_bold,
            font_small,
            brush_bg,
            brush_panel,
            brush_input,
            brush_accent,
            brush_btn,
            brush_sheen,
            brush_dark_fg,
            brush_text,
            pen_border,
            pen_accent,
            rc_search: RECT::default(),
            rc_left: RECT::default(),
            rc_right: RECT::default(),
            rc_preview_box: RECT::default(),
            rc_exp_top: RECT::default(),
            rc_exp_key: RECT::default(),
            rc_exp_val: RECT::default(),
            rc_exp_list: RECT::default(),
            rc_set_left: RECT::default(),
            rc_set_right: RECT::default(),
            fmt_png,
            fmt_gif,
        }));

        apply_prefs_and_relayout(false);

        STATE.with(|s| {
            *s.borrow_mut() = Some(AppState {
                store: None,
                pending_captures: Vec::new(),
                rows: Vec::new(),
                expansions: Vec::new(),
                current_is_pinned: false,
                preview_frames: Vec::new(),
                preview_frame_idx: 0,
                preview_seq: 0,
                pending_media: None,
                loaded_mode: None,
                dirty_history: true,
                dirty_pinned: true,
                dirty_expand: true,
                last_restored_hashes: Vec::new(),
                prev_foreground: None,
            });
        });

        spawn_store_init(hwnd, prefs.max_items());

        let start_hidden = std::env::args().any(|a| a == "--background" || a == "--hidden");
        if !start_hidden {
            open_view(ViewMode::History, true);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam as i32 == VK_ESCAPE {
                if !close_open_dropdown() {
                    hide_popup();
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        checkpoint_store();
        RemoveClipboardFormatListener(hwnd);
        UnregisterHotKey(hwnd, HOTKEY_HISTORY);
        UnregisterHotKey(hwnd, HOTKEY_PINNED);
        log_msg("Shutting down cleanly");
    }

    Ok(())
}

unsafe fn spawn_store_init(hwnd: HWND, max_items: usize) {
    let hwnd_addr = hwnd as usize;
    std::thread::spawn(move || {
        let res = (|| -> anyhow::Result<StoreReadyPayload> {
            let config = Config::load()?;
            let store = Store::open(config)?;
            let filter = ListFilter {
                pinned: None,
                kind: None,
                limit: max_items,
                offset: 0,
            };
            let rows = store
                .list(&filter)
                .unwrap_or_default()
                .into_iter()
                .map(ListRow::Entry)
                .collect();
            let expansions = store.list_expansions(false).unwrap_or_default();
            Ok(StoreReadyPayload {
                store,
                rows,
                expansions,
            })
        })()
        .map_err(|e| e.to_string());

        if let Ok(mut slot) = STORE_READY_RESULT.lock() {
            *slot = Some(res);
        }
        PostMessageW(hwnd_addr as HWND, WM_APP_STORE_READY, 0, 0);
    });
}

fn checkpoint_store() {
    let _ = STATE.with(|s| {
        if let Ok(guard) = s.try_borrow() {
            if let Some(ref st) = *guard {
                if let Some(ref store) = st.store {
                    store.checkpoint();
                }
            }
        }
    });
}

unsafe fn subclass_ctrl(
    target: HWND,
    proc_fn: WNDPROC,
    slot: &'static std::thread::LocalKey<Cell<Option<WNDPROC>>>,
) {
    let orig = SetWindowLongPtrW(target, GWLP_WNDPROC, proc_fn as isize);
    if orig != 0 {
        slot.with(|c| c.set(Some(std::mem::transmute::<isize, WNDPROC>(orig))));
    } else {
        log_msg("WARNING: control subclass failed");
    }
}

unsafe fn show_if(hwnd: HWND, cmd: i32) {
    if !hwnd.is_null() {
        ShowWindow(hwnd, cmd);
    }
}

unsafe fn move_if(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    if !hwnd.is_null() {
        MoveWindow(hwnd, x, y, w, h, 1);
    }
}

unsafe fn ensure_expand_controls() {
    let Some(mut ui) = UI.get() else { return };
    if !ui.hwnd_exp_key.is_null() {
        return;
    }
    let hwnd = ui.hwnd_main;
    let instance = ui.instance;

    let hwnd_exp_key = create_window_simple(
        0, "EDIT", "", WS_CHILD | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
        0, 0, 10, 10, hwnd, ID_EXP_KEY, instance,
    );
    SendMessageW(hwnd_exp_key, EM_SETCUEBANNER, 1, to_wide("Key (e.g. ;gmail)").as_ptr() as LPARAM);

    let hwnd_exp_pipe = create_window_simple(
        0, "STATIC", "|", WS_CHILD | SS_CENTER,
        0, 0, 10, 10, hwnd, ID_EXP_PIPE, instance,
    );
    let hwnd_exp_val = create_window_simple(
        0, "EDIT", "", WS_CHILD | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
        0, 0, 10, 10, hwnd, ID_EXP_VAL, instance,
    );
    SendMessageW(hwnd_exp_val, EM_SETCUEBANNER, 1, to_wide("Value (e.g. example@gmail.com)").as_ptr() as LPARAM);

    let hwnd_exp_add = create_window_simple(
        0, "BUTTON", "+ Add", WS_CHILD | BS_OWNERDRAW,
        0, 0, 10, 10, hwnd, ID_EXP_ADD, instance,
    );
    let hwnd_exp_list = create_window_simple(
        0, "LISTBOX", "",
        WS_CHILD | WS_VSCROLL | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
        0, 0, 10, 10, hwnd, ID_EXP_LIST, instance,
    );
    apply_dark_scrollbar(hwnd_exp_list);

    let hwnd_exp_status = create_window_simple(
        0, "STATIC", "Add ;trigger | value (;keys auto-paste on Enter/DblClick)",
        WS_CHILD, 0, 0, 10, 10, hwnd, ID_EXP_STATUS, instance,
    );

    subclass_ctrl(hwnd_exp_list, exp_list_proc, &ORIG_EXP_LIST_PROC);
    subclass_ctrl(hwnd_exp_key, exp_key_proc, &ORIG_EXP_KEY_PROC);
    subclass_ctrl(hwnd_exp_val, exp_val_proc, &ORIG_EXP_VAL_PROC);

    ui.hwnd_exp_key = hwnd_exp_key;
    ui.hwnd_exp_pipe = hwnd_exp_pipe;
    ui.hwnd_exp_val = hwnd_exp_val;
    ui.hwnd_exp_add = hwnd_exp_add;
    ui.hwnd_exp_list = hwnd_exp_list;
    ui.hwnd_exp_status = hwnd_exp_status;
    UI.set(Some(ui));
    apply_prefs_and_relayout(false);
}

unsafe fn create_settings_combo(
    hwnd_parent: HWND,
    id: usize,
    instance: HINSTANCE,
    items: &[&str],
    selected: usize,
    dark_mode: bool,
) -> HWND {
    let cb = create_window_simple(
        0,
        "COMBOBOX",
        "",
        WS_CHILD | WS_VSCROLL | WS_TABSTOP | CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS,
        0,
        0,
        10,
        180,
        hwnd_parent,
        id,
        instance,
    );
    apply_dark_combobox_theme(cb, dark_mode);
    for &item in items {
        SendMessageW(cb, CB_ADDSTRING, 0, to_wide(item).as_ptr() as LPARAM);
    }
    if !items.is_empty() {
        let sel = selected.min(items.len() - 1);
        SendMessageW(cb, CB_SETCURSEL, sel as WPARAM, 0);
    }
    cb
}

unsafe fn sync_settings_dropdowns(ui: &UiHandles, prefs: UiPrefs) {
    let set_sel = |cb: HWND, idx: usize| {
        if !cb.is_null() {
            SendMessageW(cb, CB_SETCURSEL, idx as WPARAM, 0);
        }
    };
    set_sel(ui.hwnd_set_theme, prefs.theme_idx);
    set_sel(ui.hwnd_set_surface, prefs.surface_idx);
    set_sel(ui.hwnd_set_backdrop, prefs.backdrop_idx);
    set_sel(ui.hwnd_set_brand, if prefs.show_brand { 0 } else { 1 });
    set_sel(ui.hwnd_set_corner, prefs.corner_idx);
    set_sel(ui.hwnd_set_border, prefs.border_w_idx);
    set_sel(ui.hwnd_set_font, prefs.font_idx);
    set_sel(ui.hwnd_set_size, prefs.size_idx);
    set_sel(ui.hwnd_set_listw, prefs.list_split_idx);
    set_sel(ui.hwnd_set_maxitems, prefs.max_items_idx);
    set_sel(ui.hwnd_set_capture_img, if prefs.capture_images { 0 } else { 1 });
    set_sel(ui.hwnd_set_autopaste, if prefs.auto_paste_expand { 0 } else { 1 });
    set_sel(ui.hwnd_set_autostart, if is_windows_autostart_enabled() { 1 } else { 0 });
}

unsafe fn all_settings_combos(ui: &UiHandles) -> [HWND; 13] {
    [
        ui.hwnd_set_theme,
        ui.hwnd_set_surface,
        ui.hwnd_set_backdrop,
        ui.hwnd_set_brand,
        ui.hwnd_set_corner,
        ui.hwnd_set_border,
        ui.hwnd_set_font,
        ui.hwnd_set_size,
        ui.hwnd_set_listw,
        ui.hwnd_set_maxitems,
        ui.hwnd_set_capture_img,
        ui.hwnd_set_autopaste,
        ui.hwnd_set_autostart,
    ]
}

unsafe fn any_settings_dropdown_open() -> bool {
    if DROPDOWN_OPEN.get() {
        return true;
    }
    let Some(ui) = UI.get() else { return false };
    for cb in all_settings_combos(&ui) {
        if !cb.is_null() && SendMessageW(cb, CB_GETDROPPEDSTATE, 0, 0) != 0 {
            return true;
        }
    }
    false
}

unsafe fn close_open_dropdown() -> bool {
    let Some(ui) = UI.get() else { return false };
    for cb in all_settings_combos(&ui) {
        if !cb.is_null() && SendMessageW(cb, CB_GETDROPPEDSTATE, 0, 0) != 0 {
            SendMessageW(cb, CB_SHOWDROPDOWN, 0, 0);
            DROPDOWN_OPEN.set(false);
            return true;
        }
    }
    false
}

unsafe fn show_settings_controls_for_tab(ui: &UiHandles, mode: ViewMode) {
    let in_set = mode == ViewMode::Settings;
    let cat = SETTINGS_TAB.get();

    let show_nav = if in_set { SW_SHOW } else { SW_HIDE };
    show_if(ui.hwnd_set_tab_appear, show_nav);
    show_if(ui.hwnd_set_tab_layout, show_nav);
    show_if(ui.hwnd_set_tab_behavior, show_nav);
    show_if(ui.hwnd_set_tab_help, show_nav);
    show_if(ui.hwnd_set_reset, show_nav);
    show_if(
        ui.hwnd_set_status,
        if in_set && cat != SettingsCategory::Help { SW_SHOW } else { SW_HIDE },
    );

    let show_appear = if in_set && cat == SettingsCategory::Appear { SW_SHOW } else { SW_HIDE };
    let show_layout = if in_set && cat == SettingsCategory::Layout { SW_SHOW } else { SW_HIDE };
    let show_behav = if in_set && cat == SettingsCategory::Behavior { SW_SHOW } else { SW_HIDE };
    let show_help = if in_set && cat == SettingsCategory::Help { SW_SHOW } else { SW_HIDE };

    for &h in &[
        ui.hwnd_lbl_theme, ui.hwnd_set_theme,
        ui.hwnd_lbl_surface, ui.hwnd_set_surface,
        ui.hwnd_lbl_backdrop, ui.hwnd_set_backdrop,
        ui.hwnd_lbl_brand, ui.hwnd_set_brand,
    ] {
        show_if(h, show_appear);
    }
    for &h in &[
        ui.hwnd_lbl_corner, ui.hwnd_set_corner,
        ui.hwnd_lbl_border, ui.hwnd_set_border,
        ui.hwnd_lbl_font, ui.hwnd_set_font,
        ui.hwnd_lbl_size, ui.hwnd_set_size,
        ui.hwnd_lbl_listw, ui.hwnd_set_listw,
    ] {
        show_if(h, show_layout);
    }
    for &h in &[
        ui.hwnd_lbl_maxitems, ui.hwnd_set_maxitems,
        ui.hwnd_lbl_capture_img, ui.hwnd_set_capture_img,
        ui.hwnd_lbl_autopaste, ui.hwnd_set_autopaste,
        ui.hwnd_lbl_autostart, ui.hwnd_set_autostart,
    ] {
        show_if(h, show_behav);
    }
    show_if(ui.hwnd_help_title, show_help);
    show_if(ui.hwnd_help_text, show_help);

    if in_set && !ui.hwnd_set_status.is_null() {
        let title = match cat {
            SettingsCategory::Appear => "Appearance & Surface (applies immediately)",
            SettingsCategory::Layout => "Layout, Corners & Typography (applies immediately)",
            SettingsCategory::Behavior => "Clipboard History & Expand Behavior",
            SettingsCategory::Help => "",
        };
        if !title.is_empty() {
            SetWindowTextW(ui.hwnd_set_status, to_wide(title).as_ptr());
        }
    }
}

unsafe fn ensure_settings_controls() {
    let Some(mut ui) = UI.get() else { return };
    if !ui.hwnd_set_status.is_null() {
        return;
    }
    let hwnd = ui.hwnd_main;
    let instance = ui.instance;
    let prefs = PREFS.get();
    let dark = prefs.palette().is_dark;

    let theme_names: Vec<&str> = palettes().iter().map(|p| p.name).collect();
    let backdrop_names: Vec<&str> = BACKDROP_PRESETS.iter().map(|b| b.0).collect();
    let font_names: Vec<&str> = FONT_PRESETS.iter().map(|f| f.0).collect();
    let size_names: Vec<&str> = SIZE_PRESETS.iter().map(|s| s.0).collect();
    let corner_names: Vec<&str> = CORNER_PRESETS.iter().map(|c| c.0).collect();
    let border_names: Vec<&str> = BORDER_PRESETS.iter().map(|b| b.0).collect();
    let brand_names: Vec<&str> = BRAND_PRESETS.iter().map(|b| b.0).collect();
    let listw_names: Vec<&str> = LIST_SPLIT_PRESETS.iter().map(|l| l.0).collect();
    let maxitems_names: Vec<&str> = MAX_ITEMS_PRESETS.iter().map(|m| m.0).collect();
    let capture_names: Vec<&str> = CAPTURE_IMG_PRESETS.iter().map(|c| c.0).collect();
    let autopaste_names: Vec<&str> = AUTOPASTE_PRESETS.iter().map(|a| a.0).collect();
    let autostart_names = ["Manual Launch", "Start Silently (Fast)"];

    let mk_lbl = |text: &str, id: usize| {
        create_window_simple(0, "STATIC", text, WS_CHILD, 0, 0, 10, 10, hwnd, id, instance)
    };
    let mk_nav = |text: &str, id: usize| {
        create_window_simple(0, "BUTTON", text, WS_CHILD | BS_OWNERDRAW, 0, 0, 10, 10, hwnd, id, instance)
    };

    ui.hwnd_set_tab_appear = mk_nav("Appearance", ID_SET_TAB_APPEAR);
    ui.hwnd_set_tab_layout = mk_nav("Layout & Shape", ID_SET_TAB_LAYOUT);
    ui.hwnd_set_tab_behavior = mk_nav("Clipboard & Expand", ID_SET_TAB_BEHAVIOR);
    ui.hwnd_set_tab_help = mk_nav("Shortcuts & Help", ID_SET_TAB_HELP);

    ui.hwnd_lbl_theme = mk_lbl("Theme", ID_SET_LBL_THEME);
    ui.hwnd_lbl_surface = mk_lbl("Surface Look", ID_SET_LBL_SURFACE);
    ui.hwnd_lbl_backdrop = mk_lbl("Glass Opacity", ID_SET_LBL_BACKDROP);
    ui.hwnd_lbl_brand = mk_lbl("Header Title", ID_SET_LBL_BRAND);
    ui.hwnd_lbl_corner = mk_lbl("Corners (px)", ID_SET_LBL_CORNER);
    ui.hwnd_lbl_border = mk_lbl("Border Width", ID_SET_LBL_BORDER);
    ui.hwnd_lbl_font = mk_lbl("Text Size", ID_SET_LBL_FONT);
    ui.hwnd_lbl_size = mk_lbl("Window Size", ID_SET_LBL_SIZE);
    ui.hwnd_lbl_listw = mk_lbl("List Width", ID_SET_LBL_LISTW);
    ui.hwnd_lbl_maxitems = mk_lbl("Max Items", ID_SET_LBL_MAXITEMS);
    ui.hwnd_lbl_capture_img = mk_lbl("Capture Images", ID_SET_LBL_CAPTURE_IMG);
    ui.hwnd_lbl_autopaste = mk_lbl("Expand Action", ID_SET_LBL_AUTOPASTE);
    ui.hwnd_lbl_autostart = mk_lbl("Auto-Start", ID_SET_LBL_AUTOSTART);

    ui.hwnd_set_theme = create_settings_combo(hwnd, ID_SET_THEME_CB, instance, &theme_names, prefs.theme_idx, dark);
    ui.hwnd_set_surface = create_settings_combo(hwnd, ID_SET_SURFACE_CB, instance, &SURFACE_PRESETS, prefs.surface_idx, dark);
    ui.hwnd_set_backdrop = create_settings_combo(hwnd, ID_SET_BACKDROP_CB, instance, &backdrop_names, prefs.backdrop_idx, dark);
    ui.hwnd_set_brand = create_settings_combo(hwnd, ID_SET_BRAND_CB, instance, &brand_names, if prefs.show_brand { 0 } else { 1 }, dark);
    ui.hwnd_set_corner = create_settings_combo(hwnd, ID_SET_CORNER_CB, instance, &corner_names, prefs.corner_idx, dark);
    ui.hwnd_set_border = create_settings_combo(hwnd, ID_SET_BORDER_CB, instance, &border_names, prefs.border_w_idx, dark);
    ui.hwnd_set_font = create_settings_combo(hwnd, ID_SET_FONT_CB, instance, &font_names, prefs.font_idx, dark);
    ui.hwnd_set_size = create_settings_combo(hwnd, ID_SET_SIZE_CB, instance, &size_names, prefs.size_idx, dark);
    ui.hwnd_set_listw = create_settings_combo(hwnd, ID_SET_LISTW_CB, instance, &listw_names, prefs.list_split_idx, dark);
    ui.hwnd_set_maxitems = create_settings_combo(hwnd, ID_SET_MAXITEMS_CB, instance, &maxitems_names, prefs.max_items_idx, dark);
    ui.hwnd_set_capture_img = create_settings_combo(hwnd, ID_SET_CAPTURE_IMG_CB, instance, &capture_names, if prefs.capture_images { 0 } else { 1 }, dark);
    ui.hwnd_set_autopaste = create_settings_combo(hwnd, ID_SET_AUTOPASTE_CB, instance, &autopaste_names, if prefs.auto_paste_expand { 0 } else { 1 }, dark);
    ui.hwnd_set_autostart = create_settings_combo(
        hwnd,
        ID_SET_AUTOSTART_CB,
        instance,
        &autostart_names,
        if is_windows_autostart_enabled() { 1 } else { 0 },
        dark,
    );

    ui.hwnd_set_reset = mk_nav("Reset Defaults", ID_SET_RESET_BTN);
    ui.hwnd_set_status = mk_lbl("Appearance & Surface (applies immediately)", ID_SET_STATUS);
    ui.hwnd_help_title = mk_lbl("Shortcuts, Config & Help", ID_HELP_TITLE);
    let hwnd_help_text = create_window_simple(
        0, "EDIT", "",
        WS_CHILD | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
        0, 0, 10, 10, hwnd, ID_HELP_TEXT, instance,
    );
    SetWindowTextW(hwnd_help_text, to_wide(help_text_body()).as_ptr());
    apply_dark_scrollbar(hwnd_help_text);
    ui.hwnd_help_text = hwnd_help_text;

    UI.set(Some(ui));
    apply_prefs_and_relayout(false);
}

/// Applies current `PREFS` (theme, fonts, window size, corner radius, split) and positions controls.
unsafe fn apply_prefs_and_relayout(resize_window: bool) {
    let Some(mut ui) = UI.get() else { return };
    let prefs = PREFS.get();
    let pal = prefs.palette();
    let (pt_size, base_row_h) = prefs.font_spec();
    let (base_w, base_h) = prefs.size_spec();
    let corner_px = prefs.corner_radius();
    let bw = prefs.border_width();
    let use_glass = prefs.is_glass_enabled();
    let sc = |v: i32| scale_px(v, ui.dpi);

    ui.palette = pal;
    ui.win_w = sc(base_w);
    ui.win_h = sc(base_h);
    ui.row_h = sc(base_row_h);

    if resize_window {
        DeleteObject(ui.brush_bg);
        DeleteObject(ui.brush_panel);
        DeleteObject(ui.brush_input);
        DeleteObject(ui.brush_accent);
        DeleteObject(ui.brush_btn);
        DeleteObject(ui.brush_sheen);
        DeleteObject(ui.brush_dark_fg);
        DeleteObject(ui.brush_text);
        DeleteObject(ui.pen_border);
        DeleteObject(ui.pen_accent);
        DeleteObject(ui.font_ui);
        DeleteObject(ui.font_bold);
        DeleteObject(ui.font_small);

        ui.brush_bg = CreateSolidBrush(pal.bg);
        ui.brush_panel = CreateSolidBrush(pal.panel);
        ui.brush_input = CreateSolidBrush(pal.input);
        ui.brush_accent = CreateSolidBrush(pal.accent);
        ui.brush_btn = CreateSolidBrush(pal.btn);
        ui.brush_sheen = CreateSolidBrush(pal.sheen);
        ui.brush_dark_fg = CreateSolidBrush(pal.dark_fg);
        ui.brush_text = CreateSolidBrush(pal.text);
        ui.pen_border = if bw == 0 {
            CreatePen(5 /* PS_NULL */, 0, 0)
        } else {
            CreatePen(PS_SOLID, sc(bw).max(1), pal.border)
        };
        ui.pen_accent = CreatePen(PS_SOLID, sc(bw.max(1) + 1).max(1), pal.accent);

        ui.font_ui = make_ui_font("Segoe UI", pt_size, ui.dpi, FW_NORMAL);
        ui.font_bold = make_ui_font("Segoe UI", pt_size, ui.dpi, FW_SEMIBOLD);
        ui.font_small = make_ui_font("Segoe UI", (pt_size - 2).max(9), ui.dpi, FW_NORMAL);

        let (cx, cy) = centered_origin(ui.win_w, ui.win_h);
        ui.last_win_x = cx;
        ui.last_win_y = cy;
        MoveWindow(ui.hwnd_main, cx, cy, ui.win_w, ui.win_h, 1);
    }

    let dwm_ok = configure_glass_appearance(
        ui.hwnd_main,
        ui.hwnd_glass,
        ui.win_w,
        ui.win_h,
        ui.dpi,
        pal.bg,
        pal.accent,
        corner_px,
        pal.is_dark,
        prefs.backdrop_idx,
        if !use_glass { Some(100) } else { prefs.opacity_pct },
    );
    ui.dwm_rounded = dwm_ok;
    if IsWindowVisible(ui.hwnd_main) != 0 {
        sync_backdrop_window(
            ui.hwnd_glass,
            ui.hwnd_main,
            ui.last_win_x,
            ui.last_win_y,
            ui.win_w,
            ui.win_h,
            true,
        );
    }

    let win_w = ui.win_w;
    let win_h = ui.win_h;
    let btn_y = sc(16);
    let btn_h = sc(38);
    let gear_w = sc(40);
    let gear_x = win_w - sc(18) - gear_w;

    ShowWindow(ui.hwnd_brand_lbl, if prefs.show_brand { SW_SHOW } else { SW_HIDE });
    let tabs_x0 = if prefs.show_brand { sc(98) } else { sc(18) };
    MoveWindow(ui.hwnd_brand_lbl, sc(20), sc(21), sc(74), sc(28), 1);
    MoveWindow(ui.hwnd_btn_history, tabs_x0, btn_y, sc(80), btn_h, 1);
    MoveWindow(ui.hwnd_btn_pinned, tabs_x0 + sc(86), btn_y, sc(76), btn_h, 1);
    MoveWindow(ui.hwnd_btn_expand, tabs_x0 + sc(168), btn_y, sc(78), btn_h, 1);
    MoveWindow(ui.hwnd_btn_settings, gear_x, btn_y, gear_w, btn_h, 1);

    let search_left = tabs_x0 + sc(256);
    ui.rc_search = RECT {
        left: search_left,
        top: sc(16),
        right: gear_x - sc(10),
        bottom: sc(54),
    };
    MoveWindow(
        ui.hwnd_search,
        ui.rc_search.left + sc(12),
        ui.rc_search.top + sc(7),
        (ui.rc_search.right - ui.rc_search.left) - sc(24),
        sc(25),
        1,
    );

    let body_top = sc(68);
    let body_bottom = win_h - sc(38);
    let left_w = ((win_w - sc(50)) * prefs.list_pct()) / 100;
    ui.rc_left = RECT {
        left: sc(18),
        top: body_top,
        right: sc(18) + left_w,
        bottom: body_bottom,
    };
    ui.rc_right = RECT {
        left: ui.rc_left.right + sc(14),
        top: body_top,
        right: win_w - sc(18),
        bottom: body_bottom,
    };

    MoveWindow(
        ui.hwnd_list,
        ui.rc_left.left + sc(8),
        ui.rc_left.top + sc(8),
        (ui.rc_left.right - ui.rc_left.left) - sc(16),
        (ui.rc_left.bottom - ui.rc_left.top) - sc(16),
        1,
    );

    let del_w = sc(72);
    let pin_w = sc(74);
    let copy_w = sc(64);
    let del_x = ui.rc_right.right - sc(12) - del_w;
    let pin_x = del_x - sc(6) - pin_w;
    let copy_x = pin_x - sc(6) - copy_w;
    MoveWindow(
        ui.hwnd_meta,
        ui.rc_right.left + sc(14),
        ui.rc_right.top + sc(14),
        (copy_x - ui.rc_right.left - sc(20)).max(sc(60)),
        sc(24),
        1,
    );
    MoveWindow(ui.hwnd_copy_btn, copy_x, ui.rc_right.top + sc(10), copy_w, sc(30), 1);
    MoveWindow(ui.hwnd_pin_btn, pin_x, ui.rc_right.top + sc(10), pin_w, sc(30), 1);
    MoveWindow(ui.hwnd_del_btn, del_x, ui.rc_right.top + sc(10), del_w, sc(30), 1);

    ui.rc_preview_box = RECT {
        left: ui.rc_right.left + sc(12),
        top: ui.rc_right.top + sc(48),
        right: ui.rc_right.right - sc(12),
        bottom: ui.rc_right.bottom - sc(12),
    };
    let prev_x = ui.rc_preview_box.left + sc(8);
    let prev_y = ui.rc_preview_box.top + sc(8);
    ui.preview_w = (ui.rc_preview_box.right - ui.rc_preview_box.left) - sc(16);
    ui.preview_h = (ui.rc_preview_box.bottom - ui.rc_preview_box.top) - sc(16);
    MoveWindow(ui.hwnd_preview, prev_x, prev_y, ui.preview_w, ui.preview_h, 1);
    MoveWindow(ui.hwnd_img_preview, prev_x, prev_y, ui.preview_w, ui.preview_h, 1);

    // Expand controls
    ui.rc_exp_top = RECT {
        left: sc(18),
        top: body_top,
        right: win_w - sc(18),
        bottom: body_top + sc(64),
    };
    let key_w = sc(210);
    let add_w = sc(104);
    ui.rc_exp_key = RECT {
        left: ui.rc_exp_top.left + sc(12),
        top: ui.rc_exp_top.top + sc(12),
        right: ui.rc_exp_top.left + sc(12) + key_w,
        bottom: ui.rc_exp_top.top + sc(52),
    };
    let pipe_x = ui.rc_exp_key.right + sc(10);
    ui.rc_exp_val = RECT {
        left: pipe_x + sc(24),
        top: ui.rc_exp_key.top,
        right: ui.rc_exp_top.right - add_w - sc(22),
        bottom: ui.rc_exp_key.bottom,
    };
    move_if(
        ui.hwnd_exp_key,
        ui.rc_exp_key.left + sc(10),
        ui.rc_exp_key.top + sc(7),
        (ui.rc_exp_key.right - ui.rc_exp_key.left) - sc(20),
        sc(26),
    );
    move_if(ui.hwnd_exp_pipe, pipe_x, ui.rc_exp_key.top + sc(6), sc(16), sc(28));
    move_if(
        ui.hwnd_exp_val,
        ui.rc_exp_val.left + sc(10),
        ui.rc_exp_val.top + sc(7),
        (ui.rc_exp_val.right - ui.rc_exp_val.left) - sc(20),
        sc(26),
    );
    move_if(
        ui.hwnd_exp_add,
        ui.rc_exp_top.right - add_w - sc(12),
        ui.rc_exp_top.top + sc(12),
        add_w,
        sc(40),
    );
    ui.rc_exp_list = RECT {
        left: sc(18),
        top: ui.rc_exp_top.bottom + sc(14),
        right: win_w - sc(18),
        bottom: body_bottom,
    };
    move_if(
        ui.hwnd_exp_list,
        ui.rc_exp_list.left + sc(10),
        ui.rc_exp_list.top + sc(10),
        (ui.rc_exp_list.right - ui.rc_exp_list.left) - sc(20),
        (ui.rc_exp_list.bottom - ui.rc_exp_list.top) - sc(20),
    );
    move_if(ui.hwnd_exp_status, search_left, sc(24), (gear_x - search_left - sc(10)).max(sc(80)), sc(24));

    // Settings + Help layout: left = clean category navigation + Reset; right = spaced dropdowns
    ui.rc_set_left = ui.rc_left;
    ui.rc_set_right = ui.rc_right;
    let sx = ui.rc_set_left.left + sc(14);
    let sw = (ui.rc_set_left.right - ui.rc_set_left.left) - sc(28);
    let sy0 = ui.rc_set_left.top + sc(14);
    let nav_h = sc(38);
    let nav_step = sc(46);

    for (idx, nav_btn) in [
        ui.hwnd_set_tab_appear,
        ui.hwnd_set_tab_layout,
        ui.hwnd_set_tab_behavior,
        ui.hwnd_set_tab_help,
    ]
    .iter()
    .enumerate()
    {
        move_if(*nav_btn, sx, sy0 + (idx as i32) * nav_step, sw, nav_h);
    }
    move_if(
        ui.hwnd_set_reset,
        sx,
        ui.rc_set_left.bottom - sc(48),
        sw,
        sc(34),
    );

    let rx = ui.rc_set_right.left + sc(18);
    let rw = (ui.rc_set_right.right - ui.rc_set_right.left) - sc(36);
    let ry0 = ui.rc_set_right.top + sc(14);
    let lbl_w = sc(126);
    let cb_x = rx + lbl_w + sc(10);
    let cb_w = (rw - lbl_w - sc(10)).max(sc(130));
    let row_step = sc(46);
    let cb_box_h = sc(32);
    let cb_drop_h = sc(210);
    let cb_item_h = sc(28);

    move_if(ui.hwnd_set_status, rx, ry0, rw, sc(22));
    let layout_group_rows = |rows: &[(HWND, HWND)]| {
        for (idx, &(lbl, cb)) in rows.iter().enumerate() {
            let ry = ry0 + sc(32) + (idx as i32) * row_step;
            move_if(lbl, rx, ry + sc(6), lbl_w, sc(22));
            if !cb.is_null() {
                apply_dark_combobox_theme(cb, pal.is_dark);
                MoveWindow(cb, cb_x, ry, cb_w, cb_drop_h, 1);
                SendMessageW(cb, CB_SETITEMHEIGHT, (-1isize) as WPARAM, cb_box_h as LPARAM);
                SendMessageW(cb, CB_SETITEMHEIGHT, 0, cb_item_h as LPARAM);
            }
        }
    };
    layout_group_rows(&[
        (ui.hwnd_lbl_theme, ui.hwnd_set_theme),
        (ui.hwnd_lbl_surface, ui.hwnd_set_surface),
        (ui.hwnd_lbl_backdrop, ui.hwnd_set_backdrop),
        (ui.hwnd_lbl_brand, ui.hwnd_set_brand),
    ]);
    layout_group_rows(&[
        (ui.hwnd_lbl_corner, ui.hwnd_set_corner),
        (ui.hwnd_lbl_border, ui.hwnd_set_border),
        (ui.hwnd_lbl_font, ui.hwnd_set_font),
        (ui.hwnd_lbl_size, ui.hwnd_set_size),
        (ui.hwnd_lbl_listw, ui.hwnd_set_listw),
    ]);
    layout_group_rows(&[
        (ui.hwnd_lbl_maxitems, ui.hwnd_set_maxitems),
        (ui.hwnd_lbl_capture_img, ui.hwnd_set_capture_img),
        (ui.hwnd_lbl_autopaste, ui.hwnd_set_autopaste),
        (ui.hwnd_lbl_autostart, ui.hwnd_set_autostart),
    ]);

    move_if(ui.hwnd_help_title, rx, ry0, rw, sc(26));
    move_if(
        ui.hwnd_help_text,
        rx,
        ry0 + sc(32),
        rw,
        (ui.rc_set_right.bottom - (ry0 + sc(44))).max(sc(80)),
    );

    MoveWindow(ui.hwnd_footer, sc(22), win_h - sc(29), win_w - sc(44), sc(22), 1);

    for &ctrl in &[
        ui.hwnd_search,
        ui.hwnd_list,
        ui.hwnd_preview,
        ui.hwnd_exp_key,
        ui.hwnd_exp_val,
        ui.hwnd_exp_list,
        ui.hwnd_help_text,
    ] {
        if !ctrl.is_null() {
            SendMessageW(ctrl, WM_SETFONT, ui.font_ui as WPARAM, 1);
        }
    }
    for cb in all_settings_combos(&ui) {
        if !cb.is_null() {
            SendMessageW(cb, WM_SETFONT, ui.font_ui as WPARAM, 1);
        }
    }
    for &ctrl in &[
        ui.hwnd_brand_lbl,
        ui.hwnd_exp_pipe,
        ui.hwnd_help_title,
        ui.hwnd_lbl_theme,
        ui.hwnd_lbl_surface,
        ui.hwnd_lbl_backdrop,
        ui.hwnd_lbl_brand,
        ui.hwnd_lbl_corner,
        ui.hwnd_lbl_border,
        ui.hwnd_lbl_font,
        ui.hwnd_lbl_size,
        ui.hwnd_lbl_listw,
        ui.hwnd_lbl_maxitems,
        ui.hwnd_lbl_capture_img,
        ui.hwnd_lbl_autopaste,
        ui.hwnd_lbl_autostart,
    ] {
        if !ctrl.is_null() {
            SendMessageW(ctrl, WM_SETFONT, ui.font_bold as WPARAM, 1);
        }
    }
    for &ctrl in &[ui.hwnd_meta, ui.hwnd_exp_status, ui.hwnd_set_status, ui.hwnd_footer] {
        if !ctrl.is_null() {
            SendMessageW(ctrl, WM_SETFONT, ui.font_small as WPARAM, 1);
        }
    }
    SendMessageW(ui.hwnd_list, LB_SETITEMHEIGHT, 0, ui.row_h as LPARAM);
    if !ui.hwnd_exp_list.is_null() {
        SendMessageW(ui.hwnd_exp_list, LB_SETITEMHEIGHT, 0, ui.row_h as LPARAM);
    }

    UI.set(Some(ui));
    InvalidateRect(ui.hwnd_main, null_ptr(), 1);
    for &ctrl in &[
        ui.hwnd_brand_lbl,
        ui.hwnd_btn_history,
        ui.hwnd_btn_pinned,
        ui.hwnd_btn_expand,
        ui.hwnd_btn_settings,
        ui.hwnd_copy_btn,
        ui.hwnd_pin_btn,
        ui.hwnd_del_btn,
        ui.hwnd_exp_add,
        ui.hwnd_set_tab_appear,
        ui.hwnd_set_tab_layout,
        ui.hwnd_set_tab_behavior,
        ui.hwnd_set_tab_help,
        ui.hwnd_set_reset,
    ] {
        if !ctrl.is_null() {
            InvalidateRect(ctrl, null_ptr(), 1);
        }
    }
    for cb in all_settings_combos(&ui) {
        if !cb.is_null() {
            InvalidateRect(cb, null_ptr(), 1);
        }
    }
}

unsafe fn centered_origin(win_w: i32, win_h: i32) -> (i32, i32) {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    if !hmon.is_null() {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as DWORD,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            let work = mi.rcWork;
            let x = work.left + ((work.right - work.left) - win_w) / 2;
            let y = work.top + ((work.bottom - work.top) - win_h) / 2;
            return (x, y);
        }
    }
    let sx = GetSystemMetrics(SM_CXSCREEN);
    let sy = GetSystemMetrics(SM_CYSCREEN);
    ((sx - win_w) / 2, (sy - win_h) / 2)
}

// ═══════════════════════════════════════════════════════════════════════════
// Main Window Procedure
// ═══════════════════════════════════════════════════════════════════════════
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| wnd_proc_inner(hwnd, msg, wparam, lparam)) {
        Ok(r) => r,
        Err(e) => {
            log_panic("wnd_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn wnd_proc_inner(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            on_clipboard_update(hwnd);
            0
        }
        WM_HOTKEY => {
            let want = if wparam as i32 == HOTKEY_PINNED {
                ViewMode::Pinned
            } else {
                ViewMode::History
            };
            toggle_popup_mode(want);
            0
        }
        WM_APP_SHOW => {
            open_view(ViewMode::History, false);
            0
        }
        WM_APP_PREVIEW_READY => {
            on_preview_ready(hwnd, wparam);
            0
        }
        WM_APP_STORE_READY => {
            on_store_ready(hwnd);
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                checkpoint_store();
                RemoveClipboardFormatListener(hwnd);
                UnregisterHotKey(hwnd, HOTKEY_HISTORY);
                UnregisterHotKey(hwnd, HOTKEY_PINNED);
                PostQuitMessage(0);
            }
            0
        }
        WM_ACTIVATE => {
            let act_state = loword(wparam);
            if act_state == WA_INACTIVE {
                if !IN_MODAL.get()
                    && !any_settings_dropdown_open()
                    && IS_ACTIVATED.get()
                    && IsWindowVisible(hwnd) != 0
                {
                    let other = lparam as HWND;
                    let glass_hwnd = UI.get().map(|u| u.hwnd_glass).unwrap_or(null_mut());
                    if other != hwnd && other != glass_hwnd {
                        hide_popup();
                    }
                }
            } else {
                IS_ACTIVATED.set(true);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_GIF_FRAME {
                on_gif_timer(hwnd);
                return 0;
            }
            if wparam == TIMER_SEARCH_DEBOUNCE {
                KillTimer(hwnd, TIMER_SEARCH_DEBOUNCE);
                SEARCH_DEBOUNCE_PENDING.set(false);
                refresh_list(0);
                return 0;
            }
            if wparam == TIMER_PREVIEW_FULL {
                KillTimer(hwnd, TIMER_PREVIEW_FULL);
                on_preview_full_timer(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_main_window(hwnd);
            0
        }
        WM_MEASUREITEM => {
            let Some(ui) = UI.get() else { return 0 };
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlType == ODT_LISTBOX {
                mis.itemHeight = ui.row_h as UINT;
                return 1;
            }
            if mis.CtlType == ODT_COMBOBOX {
                mis.itemHeight = scale_px(30, ui.dpi) as UINT;
                return 1;
            }
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            draw_owner_item(dis);
            1
        }
        WM_COMMAND => {
            let id = loword(wparam) as usize;
            let code = hiword(wparam);
            if code == CBN_DROPDOWN {
                DROPDOWN_OPEN.set(true);
                return 0;
            }
            if code == CBN_CLOSEUP {
                DROPDOWN_OPEN.set(false);
                return 0;
            }
            match (id, code) {
                (ID_BTN_HISTORY, BN_CLICKED) => open_view(ViewMode::History, false),
                (ID_BTN_PINNED, BN_CLICKED) => open_view(ViewMode::Pinned, false),
                (ID_BTN_EXPAND, BN_CLICKED) => open_view(ViewMode::Expand, false),
                (ID_BTN_SETTINGS, BN_CLICKED) => open_view(ViewMode::Settings, false),
                (ID_SEARCH, EN_CHANGE) => {
                    if !IGNORE_SEARCH_CHANGE.get() {
                        SEARCH_DEBOUNCE_PENDING.set(true);
                        SetTimer(hwnd, TIMER_SEARCH_DEBOUNCE, 35, None);
                    }
                }
                (ID_LIST, LBN_SELCHANGE) => update_preview(),
                (ID_LIST, LBN_DBLCLK) => copy_selected_and_hide(),
                (ID_COPY_BTN, BN_CLICKED) => copy_selected_and_hide(),
                (ID_PIN_BTN, BN_CLICKED) => toggle_pin_selected(),
                (ID_DEL_BTN, BN_CLICKED) => {
                    if let Some(ui) = UI.get() {
                        let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
                        if idx >= 0 {
                            delete_at_index(idx);
                        }
                        SetFocus(ui.hwnd_search);
                    }
                }
                (ID_EXP_ADD, BN_CLICKED) => add_expansion_from_inputs(),
                (ID_EXP_LIST, LBN_DBLCLK) => trigger_selected_expansion_and_hide(),
                (ID_SET_TAB_APPEAR, BN_CLICKED) => switch_settings_tab(SettingsCategory::Appear),
                (ID_SET_TAB_LAYOUT, BN_CLICKED) => switch_settings_tab(SettingsCategory::Layout),
                (ID_SET_TAB_BEHAVIOR, BN_CLICKED) => switch_settings_tab(SettingsCategory::Behavior),
                (ID_SET_TAB_HELP, BN_CLICKED) => switch_settings_tab(SettingsCategory::Help),
                (ID_SET_THEME_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_THEME_CB),
                (ID_SET_SURFACE_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_SURFACE_CB),
                (ID_SET_BACKDROP_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_BACKDROP_CB),
                (ID_SET_BRAND_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_BRAND_CB),
                (ID_SET_CORNER_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_CORNER_CB),
                (ID_SET_BORDER_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_BORDER_CB),
                (ID_SET_FONT_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_FONT_CB),
                (ID_SET_SIZE_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_SIZE_CB),
                (ID_SET_LISTW_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_LISTW_CB),
                (ID_SET_MAXITEMS_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_MAXITEMS_CB),
                (ID_SET_CAPTURE_IMG_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_CAPTURE_IMG_CB),
                (ID_SET_AUTOPASTE_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_AUTOPASTE_CB),
                (ID_SET_AUTOSTART_CB, CBN_SELCHANGE) => on_settings_combo_changed(ID_SET_AUTOSTART_CB),
                (ID_SET_RESET_BTN, BN_CLICKED) => reset_settings(),
                _ => {}
            }
            0
        }
        WM_CTLCOLORDLG => UI.get().map(|u| u.brush_bg as LRESULT).unwrap_or(0),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let Some(ui) = UI.get() else { return 0 };
            let pal = ui.palette;
            let is_muted = ctrl == ui.hwnd_footer || ctrl == ui.hwnd_meta || ctrl == ui.hwnd_exp_status;
            SetTextColor(hdc, if is_muted { pal.muted } else { pal.text });
            SetBkMode(hdc, OPAQUE);
            if ctrl == ui.hwnd_meta
                || ctrl == ui.hwnd_exp_pipe
                || ctrl == ui.hwnd_copy_btn
                || ctrl == ui.hwnd_pin_btn
                || ctrl == ui.hwnd_del_btn
                || ctrl == ui.hwnd_exp_add
                || ctrl == ui.hwnd_set_tab_appear
                || ctrl == ui.hwnd_set_tab_layout
                || ctrl == ui.hwnd_set_tab_behavior
                || ctrl == ui.hwnd_set_tab_help
                || ctrl == ui.hwnd_set_status
                || ctrl == ui.hwnd_help_title
                || ctrl == ui.hwnd_lbl_theme
                || ctrl == ui.hwnd_lbl_surface
                || ctrl == ui.hwnd_lbl_backdrop
                || ctrl == ui.hwnd_lbl_brand
                || ctrl == ui.hwnd_lbl_font
                || ctrl == ui.hwnd_lbl_size
                || ctrl == ui.hwnd_lbl_corner
                || ctrl == ui.hwnd_lbl_border
                || ctrl == ui.hwnd_lbl_listw
                || ctrl == ui.hwnd_lbl_maxitems
                || ctrl == ui.hwnd_lbl_capture_img
                || ctrl == ui.hwnd_lbl_autopaste
                || ctrl == ui.hwnd_lbl_autostart
                || ctrl == ui.hwnd_set_reset
            {
                SetBkColor(hdc, pal.panel);
                ui.brush_panel as LRESULT
            } else {
                SetBkColor(hdc, pal.bg);
                ui.brush_bg as LRESULT
            }
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let Some(ui) = UI.get() else { return 0 };
            let pal = ui.palette;
            SetTextColor(hdc, pal.text);
            if ctrl == ui.hwnd_help_text {
                SetBkColor(hdc, pal.panel);
                ui.brush_panel as LRESULT
            } else {
                SetBkColor(hdc, pal.input);
                ui.brush_input as LRESULT
            }
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let Some(ui) = UI.get() else { return 0 };
            let pal = ui.palette;
            SetTextColor(hdc, pal.text);
            SetBkColor(hdc, pal.panel);
            ui.brush_panel as LRESULT
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_GIF_FRAME);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn switch_settings_tab(cat: SettingsCategory) {
    SETTINGS_TAB.set(cat);
    if let Some(ui) = UI.get() {
        show_settings_controls_for_tab(&ui, ViewMode::Settings);
        for &btn in &[
            ui.hwnd_set_tab_appear,
            ui.hwnd_set_tab_layout,
            ui.hwnd_set_tab_behavior,
            ui.hwnd_set_tab_help,
        ] {
            if !btn.is_null() {
                InvalidateRect(btn, null_ptr(), 1);
            }
        }
        InvalidateRect(ui.hwnd_main, null_ptr(), 1);
    }
}

unsafe fn on_settings_combo_changed(ctrl_id: usize) {
    let Some(ui) = UI.get() else { return };
    let cb = match ctrl_id {
        ID_SET_THEME_CB => ui.hwnd_set_theme,
        ID_SET_SURFACE_CB => ui.hwnd_set_surface,
        ID_SET_BACKDROP_CB => ui.hwnd_set_backdrop,
        ID_SET_BRAND_CB => ui.hwnd_set_brand,
        ID_SET_CORNER_CB => ui.hwnd_set_corner,
        ID_SET_BORDER_CB => ui.hwnd_set_border,
        ID_SET_FONT_CB => ui.hwnd_set_font,
        ID_SET_SIZE_CB => ui.hwnd_set_size,
        ID_SET_LISTW_CB => ui.hwnd_set_listw,
        ID_SET_MAXITEMS_CB => ui.hwnd_set_maxitems,
        ID_SET_CAPTURE_IMG_CB => ui.hwnd_set_capture_img,
        ID_SET_AUTOPASTE_CB => ui.hwnd_set_autopaste,
        ID_SET_AUTOSTART_CB => ui.hwnd_set_autostart,
        _ => return,
    };
    if cb.is_null() {
        return;
    }
    let sel = SendMessageW(cb, CB_GETCURSEL, 0, 0) as i32;
    if sel < 0 {
        return;
    }
    let sel = sel as usize;
    if ctrl_id == ID_SET_AUTOSTART_CB {
        let enable = sel == 1;
        let ok = set_windows_autostart(enable);
        if !ui.hwnd_set_status.is_null() {
            let msg = match (ok, enable) {
                (true, true) => "Auto-start enabled (HKCU Run, --background)",
                (true, false) => "Auto-start disabled",
                (false, _) => "Could not update Windows Run registry key",
            };
            SetWindowTextW(ui.hwnd_set_status, to_wide(msg).as_ptr());
        }
        return;
    }
    let mut prefs = PREFS.get();
    match ctrl_id {
        ID_SET_THEME_CB => prefs.theme_idx = sel % palettes().len(),
        ID_SET_SURFACE_CB => prefs.surface_idx = sel % SURFACE_PRESETS.len(),
        ID_SET_BACKDROP_CB => {
            prefs.backdrop_idx = sel % BACKDROP_PRESETS.len();
            prefs.opacity_pct = None;
        }
        ID_SET_BRAND_CB => prefs.show_brand = sel == 0,
        ID_SET_CORNER_CB => {
            prefs.corner_idx = sel % CORNER_PRESETS.len();
            prefs.custom_corner_px = None;
        }
        ID_SET_BORDER_CB => {
            prefs.border_w_idx = sel % BORDER_PRESETS.len();
            prefs.custom_border_px = None;
        }
        ID_SET_FONT_CB => {
            prefs.font_idx = sel % FONT_PRESETS.len();
            prefs.custom_font_pt = None;
        }
        ID_SET_SIZE_CB => {
            prefs.size_idx = sel % SIZE_PRESETS.len();
            prefs.custom_win_w = None;
            prefs.custom_win_h = None;
        }
        ID_SET_LISTW_CB => {
            prefs.list_split_idx = sel % LIST_SPLIT_PRESETS.len();
            prefs.custom_list_pct = None;
        }
        ID_SET_MAXITEMS_CB => {
            prefs.max_items_idx = sel % MAX_ITEMS_PRESETS.len();
            let _ = STATE.with(|s| {
                if let Ok(mut g) = s.try_borrow_mut() {
                    if let Some(ref mut st) = *g {
                        st.dirty_history = true;
                        st.dirty_pinned = true;
                    }
                }
            });
        }
        ID_SET_CAPTURE_IMG_CB => prefs.capture_images = sel == 0,
        ID_SET_AUTOPASTE_CB => prefs.auto_paste_expand = sel == 0,
        _ => {}
    }
    prefs.save();
    PREFS.set(prefs);
    apply_prefs_and_relayout(true);
    if !ui.hwnd_set_status.is_null() {
        SetWindowTextW(ui.hwnd_set_status, to_wide("Saved & applied immediately!").as_ptr());
    }
}

unsafe fn reset_settings() {
    let prefs = UiPrefs::default();
    prefs.save();
    PREFS.set(prefs);
    apply_prefs_and_relayout(true);
    if let Some(ui) = UI.get() {
        sync_settings_dropdowns(&ui, prefs);
        SetWindowTextW(ui.hwnd_set_status, to_wide("Reset UI to defaults").as_ptr());
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Custom Painting (curved cards, rounded border, owner-draw list & buttons)
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn fill_round_rect(
    hdc: HDC,
    rc: &RECT,
    radius: i32,
    brush: HBRUSH,
    pen: HPEN,
) {
    let old_b = SelectObject(hdc, brush);
    let old_p = SelectObject(hdc, pen);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
}

unsafe fn paint_main_window(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let Some(ui) = UI.get() else {
        EndPaint(hwnd, &ps);
        return;
    };

    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client);
    let pal = ui.palette;
    let prefs = PREFS.get();
    let use_glass = prefs.is_glass_enabled();
    if use_glass {
        fill_vertical_gradient(hdc, &client, pal.bg, pal.bg_bot);
    } else {
        FillRect(hdc, &client, ui.brush_bg);
    }

    let corner_px = prefs.corner_radius();
    let r_outer = if corner_px > 0 { scale_px(corner_px * 2, ui.dpi) } else { 0 };
    if !ui.dwm_rounded && corner_px > 0 && prefs.border_width() > 0 {
        let border_rc = RECT {
            left: 1,
            top: 1,
            right: client.right - 1,
            bottom: client.bottom - 1,
        };
        let null_brush = GetStockObject(NULL_BRUSH);
        fill_round_rect(hdc, &border_rc, r_outer, null_brush, ui.pen_border);
    }

    let r_card = if corner_px > 0 {
        scale_px((corner_px * 3 / 2).max(6), ui.dpi)
    } else {
        2
    };
    let r_input = if corner_px > 0 {
        scale_px((corner_px * 5 / 4).max(4), ui.dpi)
    } else {
        2
    };

    let draw_panel_card = |rc: &RECT| {
        draw_surface(
            hdc,
            rc,
            r_card,
            use_glass,
            ui.brush_panel,
            ui.pen_border,
            pal.card_top,
            pal.card_bot,
            ui.brush_sheen,
        );
    };
    let draw_input_pill = |rc: &RECT| {
        draw_surface(
            hdc,
            rc,
            r_input,
            use_glass,
            ui.brush_input,
            ui.pen_border,
            pal.input,
            pal.card_bot,
            ui.brush_sheen,
        );
    };

    match VIEW.get() {
        ViewMode::History | ViewMode::Pinned => {
            draw_input_pill(&ui.rc_search);
            draw_panel_card(&ui.rc_left);
            draw_panel_card(&ui.rc_right);
            draw_input_pill(&ui.rc_preview_box);
        }
        ViewMode::Expand => {
            draw_panel_card(&ui.rc_exp_top);
            draw_input_pill(&ui.rc_exp_key);
            draw_input_pill(&ui.rc_exp_val);
            draw_panel_card(&ui.rc_exp_list);
        }
        ViewMode::Settings => {
            draw_panel_card(&ui.rc_set_left);
            draw_panel_card(&ui.rc_set_right);
        }
    }

    EndPaint(hwnd, &ps);
}

unsafe fn draw_owner_item(dis: &DRAWITEMSTRUCT) {
    let Some(ui) = UI.get() else { return };
    if dis.CtlType == ODT_BUTTON {
        draw_owner_button(dis, &ui);
    } else if dis.CtlType == ODT_LISTBOX {
        draw_owner_list_row(dis, &ui);
    } else if dis.CtlType == ODT_COMBOBOX {
        draw_owner_combo(dis, &ui);
    }
}

unsafe fn draw_owner_combo(dis: &DRAWITEMSTRUCT, ui: &UiHandles) {
    let hdc = dis.hDC;
    let pal = ui.palette;
    let prefs = PREFS.get();
    let is_face = (dis.itemState & ODS_COMBOBOXEDIT) != 0;
    let selected = (dis.itemState & ODS_SELECTED) != 0;

    if is_face {
        FillRect(hdc, &dis.rcItem, ui.brush_panel);
        let corner_px = prefs.corner_radius();
        let r = if corner_px > 0 { scale_px((corner_px / 2).clamp(4, 12), ui.dpi) } else { 2 };
        draw_surface(
            hdc,
            &dis.rcItem,
            r,
            prefs.is_glass_enabled(),
            ui.brush_input,
            ui.pen_border,
            pal.btn_top,
            pal.input,
            ui.brush_sheen,
        );
        crate::glass::draw_dropdown_chevron(hdc, &dis.rcItem, ui.dpi, ui.brush_text);
        if dis.itemID != u32::MAX {
            let text = combo_get_text(dis.hwndItem, dis.itemID as i32);
            let mut rc = RECT {
                left: dis.rcItem.left + scale_px(10, ui.dpi),
                top: dis.rcItem.top,
                right: dis.rcItem.right - scale_px(26, ui.dpi),
                bottom: dis.rcItem.bottom,
            };
            let old_font = SelectObject(hdc, ui.font_ui);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, pal.text);
            let w = to_wide(&text);
            DrawTextW(
                hdc,
                w.as_ptr(),
                -1,
                &mut rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(hdc, old_font);
        }
        return;
    }

    FillRect(hdc, &dis.rcItem, if selected { ui.brush_accent } else { ui.brush_panel });
    if dis.itemID != u32::MAX {
        let text = combo_get_text(dis.hwndItem, dis.itemID as i32);
        let mut rc = RECT {
            left: dis.rcItem.left + scale_px(10, ui.dpi),
            top: dis.rcItem.top,
            right: dis.rcItem.right - scale_px(8, ui.dpi),
            bottom: dis.rcItem.bottom,
        };
        let old_font = SelectObject(hdc, if selected { ui.font_bold } else { ui.font_ui });
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, if selected { pal.dark_fg } else { pal.text });
        let w = to_wide(&text);
        DrawTextW(
            hdc,
            w.as_ptr(),
            -1,
            &mut rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(hdc, old_font);
    }
}

unsafe fn draw_owner_button(dis: &DRAWITEMSTRUCT, ui: &UiHandles) {
    let hdc = dis.hDC;
    let id = dis.CtlID as usize;
    let mode = VIEW.get();
    let prefs = PREFS.get();
    let pal = ui.palette;

    let cat = SETTINGS_TAB.get();
    let (label, is_active, outer_brush): (&str, bool, HBRUSH) = match id {
        ID_BTN_HISTORY => ("History", mode == ViewMode::History, ui.brush_bg),
        ID_BTN_PINNED => ("Pinned", mode == ViewMode::Pinned, ui.brush_bg),
        ID_BTN_EXPAND => ("Expand", mode == ViewMode::Expand, ui.brush_bg),
        ID_BTN_SETTINGS => ("\u{2699}", mode == ViewMode::Settings, ui.brush_bg),
        ID_EXP_ADD => ("+ Add", true, ui.brush_panel),
        ID_COPY_BTN => ("Copy", false, ui.brush_panel),
        ID_PIN_BTN => {
            let pinned = STATE
                .with(|s| s.try_borrow().ok().and_then(|g| g.as_ref().map(|st| st.current_is_pinned)))
                .unwrap_or(false);
            (if pinned { "Pinned" } else { "Pin" }, pinned, ui.brush_panel)
        }
        ID_DEL_BTN => ("Delete", false, ui.brush_panel),
        ID_SET_TAB_APPEAR => ("Appearance", cat == SettingsCategory::Appear, ui.brush_panel),
        ID_SET_TAB_LAYOUT => ("Layout & Shape", cat == SettingsCategory::Layout, ui.brush_panel),
        ID_SET_TAB_BEHAVIOR => ("Clipboard & Expand", cat == SettingsCategory::Behavior, ui.brush_panel),
        ID_SET_TAB_HELP => ("Shortcuts & Help", cat == SettingsCategory::Help, ui.brush_panel),
        ID_SET_RESET_BTN => ("Reset Defaults", false, ui.brush_panel),
        _ => ("", false, ui.brush_bg),
    };

    FillRect(hdc, &dis.rcItem, outer_brush);

    let corner_px = prefs.corner_radius();
    let r = if corner_px > 0 { scale_px((corner_px * 3 / 4).clamp(6, 18), ui.dpi) } else { 2 };
    let (fill, pen, top_c, bot_c) = if is_active {
        (ui.brush_accent, ui.pen_accent, pal.accent, pal.accent_bot)
    } else {
        (ui.brush_btn, ui.pen_border, pal.btn_top, pal.btn_bot)
    };
    draw_surface(
        hdc,
        &dis.rcItem,
        r,
        prefs.is_glass_enabled(),
        fill,
        pen,
        top_c,
        bot_c,
        ui.brush_sheen,
    );

    let old_font = SelectObject(hdc, ui.font_bold);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, if is_active { pal.dark_fg } else { pal.text });

    let mut rc = dis.rcItem;
    let w = to_wide(label);
    DrawTextW(
        hdc,
        w.as_ptr(),
        -1,
        &mut rc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
}

unsafe fn draw_owner_list_row(dis: &DRAWITEMSTRUCT, ui: &UiHandles) {
    let hdc = dis.hDC;
    let pal = ui.palette;
    let prefs = PREFS.get();
    FillRect(hdc, &dis.rcItem, ui.brush_panel);
    if dis.itemID == u32::MAX {
        return;
    }

    let idx = dis.itemID as usize;
    let selected = (dis.itemState & ODS_SELECTED) != 0;

    let (text, is_pinned, is_media) = if dis.CtlID as usize == ID_EXP_LIST {
        let row_str = STATE
            .with(|s| {
                let guard = s.try_borrow().ok()?;
                let st = guard.as_ref()?;
                let exp = st.expansions.get(idx)?;
                let rep = exp.replacement.replace(['\r', '\n'], " ");
                Some(format!("{}   |   {rep}", exp.trigger))
            })
            .unwrap_or_default();
        (row_str, false, false)
    } else {
        STATE
            .with(|s| {
                let guard = s.try_borrow().ok()?;
                let st = guard.as_ref()?;
                let row = st.rows.get(idx)?;
                let (pinned, media) = match row {
                    ListRow::Entry(e) => (e.is_pinned, matches!(e.kind, EntryKind::Image | EntryKind::Gif)),
                    ListRow::Expansion(_) => (true, false),
                };
                Some((row.display_text(), pinned, media))
            })
            .unwrap_or_default()
    };

    let pad_x = scale_px(4, ui.dpi);
    let pad_y = scale_px(2, ui.dpi);
    let pill = RECT {
        left: dis.rcItem.left + pad_x,
        top: dis.rcItem.top + pad_y,
        right: dis.rcItem.right - pad_x,
        bottom: dis.rcItem.bottom - pad_y,
    };

    let corner_px = prefs.corner_radius();
    let use_glass = prefs.is_glass_enabled();
    let r = if corner_px > 0 { scale_px((corner_px * 2 / 3).clamp(4, 16), ui.dpi) } else { 2 };
    if selected {
        draw_surface(
            hdc,
            &pill,
            r,
            use_glass,
            ui.brush_accent,
            ui.pen_accent,
            pal.accent,
            pal.accent_bot,
            ui.brush_sheen,
        );
    } else if use_glass {
        draw_surface(
            hdc,
            &pill,
            r,
            true,
            ui.brush_btn,
            ui.pen_border,
            pal.btn_top,
            pal.btn_bot,
            ui.brush_sheen,
        );
    }

    let mut text_rc = RECT {
        left: pill.left + scale_px(10, ui.dpi),
        top: pill.top,
        right: pill.right - scale_px(10, ui.dpi),
        bottom: pill.bottom,
    };

    let old_font = SelectObject(hdc, if selected { ui.font_bold } else { ui.font_ui });
    SetBkMode(hdc, TRANSPARENT);
    let fg = if selected {
        pal.dark_fg
    } else if is_pinned || is_media {
        pal.gold
    } else {
        pal.text
    };
    SetTextColor(hdc, fg);

    let w = to_wide(&text);
    DrawTextW(
        hdc,
        w.as_ptr(),
        -1,
        &mut text_rc,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
}

// ═══════════════════════════════════════════════════════════════════════════
// Image / Animated GIF Preview Painting & Timer
// ═══════════════════════════════════════════════════════════════════════════
unsafe extern "system" fn img_preview_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| img_preview_proc_inner(hwnd, msg, wparam, lparam)) {
        Ok(r) => r,
        Err(e) => {
            log_panic("img_preview_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn img_preview_proc_inner(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc);
        let mut drew_frame = false;

        let _ = STATE.with(|s| {
            let Ok(guard) = s.try_borrow() else { return };
            let Some(ref st) = *guard else { return };
            if st.preview_frames.is_empty() {
                return;
            }
            let idx = st.preview_frame_idx % st.preview_frames.len();
            let frame = &st.preview_frames[idx];
            if frame.width == 0 || frame.height == 0 || frame.bgra.is_empty() {
                return;
            }

            let pad = UI.get().map(|u| scale_px(6, u.dpi)).unwrap_or(6);
            let box_w = ((rc.right - rc.left) - pad * 2).max(1) as f64;
            let box_h = ((rc.bottom - rc.top) - pad * 2).max(1) as f64;
            let max_scale = if frame.width <= 160 && frame.height <= 160 { 2.5 } else { 1.0 };
            let scale = (box_w / frame.width as f64)
                .min(box_h / frame.height as f64)
                .min(max_scale);
            let dst_w = ((frame.width as f64) * scale).round().max(1.0) as i32;
            let dst_h = ((frame.height as f64) * scale).round().max(1.0) as i32;
            let dst_x = rc.left + ((rc.right - rc.left) - dst_w) / 2;
            let dst_y = rc.top + ((rc.bottom - rc.top) - dst_h) / 2;

            if let Some(ui) = UI.get() {
                if dst_y > rc.top {
                    let top_r = RECT { left: rc.left, top: rc.top, right: rc.right, bottom: dst_y };
                    FillRect(hdc, &top_r, ui.brush_input);
                }
                if dst_y + dst_h < rc.bottom {
                    let bot_r = RECT { left: rc.left, top: dst_y + dst_h, right: rc.right, bottom: rc.bottom };
                    FillRect(hdc, &bot_r, ui.brush_input);
                }
                if dst_x > rc.left {
                    let left_r = RECT { left: rc.left, top: dst_y, right: dst_x, bottom: dst_y + dst_h };
                    FillRect(hdc, &left_r, ui.brush_input);
                }
                if dst_x + dst_w < rc.right {
                    let right_r = RECT { left: dst_x + dst_w, top: dst_y, right: rc.right, bottom: dst_y + dst_h };
                    FillRect(hdc, &right_r, ui.brush_input);
                }
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as DWORD,
                    biWidth: frame.width as LONG,
                    biHeight: -(frame.height as LONG),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [0],
            };
            SetStretchBltMode(hdc, HALFTONE);
            let mut old_pt = POINT::default();
            SetBrushOrgEx(hdc, 0, 0, &mut old_pt);
            StretchDIBits(
                hdc,
                dst_x,
                dst_y,
                dst_w,
                dst_h,
                0,
                0,
                frame.width as i32,
                frame.height as i32,
                frame.bgra.as_ptr() as *const _,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            if let Some(ui) = UI.get() {
                let frame_rc = RECT {
                    left: dst_x - 1,
                    top: dst_y - 1,
                    right: dst_x + dst_w + 1,
                    bottom: dst_y + dst_h + 1,
                };
                let null_b = GetStockObject(NULL_BRUSH);
                fill_round_rect(hdc, &frame_rc, 2, null_b, ui.pen_border);
            }
            drew_frame = true;
        });

        if !drew_frame {
            if let Some(ui) = UI.get() {
                FillRect(hdc, &rc, ui.brush_input);
            }
        }

        EndPaint(hwnd, &ps);
        return 0;
    }

    match ORIG_IMG_PROC.get() {
        Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn on_gif_timer(hwnd_main: HWND) {
    let Some(ui) = UI.get() else { return };
    if IsWindowVisible(hwnd_main) == 0
        || !matches!(VIEW.get(), ViewMode::History | ViewMode::Pinned)
    {
        KillTimer(hwnd_main, TIMER_GIF_FRAME);
        return;
    }

    let next_delay: Option<u32> = STATE.with(|s| {
        let mut guard = s.try_borrow_mut().ok()?;
        let st = guard.as_mut()?;
        if st.preview_frames.len() <= 1 {
            return None;
        }
        st.preview_frame_idx = (st.preview_frame_idx + 1) % st.preview_frames.len();
        Some(st.preview_frames[st.preview_frame_idx].delay_ms.max(20))
    });

    if let Some(delay) = next_delay {
        InvalidateRect(ui.hwnd_img_preview, null_ptr(), 0);
        SetTimer(hwnd_main, TIMER_GIF_FRAME, delay, None);
    } else {
        KillTimer(hwnd_main, TIMER_GIF_FRAME);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Subclassed Input & Listbox Procedures
// ═══════════════════════════════════════════════════════════════════════════
unsafe extern "system" fn search_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| {
        if msg == 0x0102 /* WM_CHAR */ && (wparam == 0x0D || wparam == 0x1B) {
            return 0;
        }
        if msg == WM_KEYDOWN && handle_shared_key(wparam as i32) {
            return 0;
        }
        match ORIG_SEARCH_PROC.get() {
            Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
            None => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }) {
        Ok(r) => r,
        Err(e) => {
            log_panic("search_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe extern "system" fn list_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| {
        if msg == WM_KEYDOWN && handle_shared_key(wparam as i32) {
            return 0;
        }
        if msg == WM_RBUTTONDOWN {
            if let Some(idx) = hit_test_list_row(hwnd) {
                SendMessageW(hwnd, LB_SETCURSEL, idx as WPARAM, 0);
                update_preview();
            }
            return 0;
        }
        if msg == WM_RBUTTONUP {
            if let Some(idx) = hit_test_list_row(hwnd) {
                delete_at_index(idx);
            }
            return 0;
        }
        match ORIG_LIST_PROC.get() {
            Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
            None => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }) {
        Ok(r) => r,
        Err(e) => {
            log_panic("list_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe extern "system" fn exp_list_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| {
        if msg == WM_KEYDOWN {
            let vk = wparam as i32;
            if vk == VK_ESCAPE {
                hide_popup();
                return 0;
            }
            if vk == VK_RETURN {
                trigger_selected_expansion_and_hide();
                return 0;
            }
            if vk == VK_DELETE {
                let idx = SendMessageW(hwnd, LB_GETCURSEL, 0, 0) as i32;
                if idx >= 0 {
                    delete_expansion_at_index(idx);
                }
                return 0;
            }
        } else if msg == WM_RBUTTONDOWN {
            if let Some(idx) = hit_test_list_row(hwnd) {
                SendMessageW(hwnd, LB_SETCURSEL, idx as WPARAM, 0);
            }
            return 0;
        } else if msg == WM_RBUTTONUP {
            if let Some(idx) = hit_test_list_row(hwnd) {
                delete_expansion_at_index(idx);
            }
            return 0;
        }
        match ORIG_EXP_LIST_PROC.get() {
            Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
            None => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }) {
        Ok(r) => r,
        Err(e) => {
            log_panic("exp_list_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn handle_exp_input(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
    orig: Option<WNDPROC>,
) -> LRESULT {
    if msg == 0x0102 /* WM_CHAR */ && (wparam == 0x09 || wparam == 0x0D || wparam == 0x1B) {
        return 0;
    }
    if msg == WM_KEYDOWN {
        let vk = wparam as i32;
        if vk == VK_ESCAPE {
            hide_popup();
            return 0;
        }
        if vk == VK_TAB {
            if let Some(ui) = UI.get() {
                if hwnd == ui.hwnd_exp_key {
                    SetFocus(ui.hwnd_exp_val);
                } else {
                    SetFocus(ui.hwnd_exp_key);
                }
            }
            return 0;
        }
        if vk == VK_RETURN {
            if let Some(ui) = UI.get() {
                if hwnd == ui.hwnd_exp_key && get_window_text_string(ui.hwnd_exp_val).trim().is_empty() {
                    SetFocus(ui.hwnd_exp_val);
                    return 0;
                }
            }
            add_expansion_from_inputs();
            return 0;
        }
    }
    match orig {
        Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn exp_key_proc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match catch_unwind(|| handle_exp_input(hwnd, msg, wparam, lparam, ORIG_EXP_KEY_PROC.get())) {
        Ok(r) => r,
        Err(e) => {
            log_panic("exp_key_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe extern "system" fn exp_val_proc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match catch_unwind(|| handle_exp_input(hwnd, msg, wparam, lparam, ORIG_EXP_VAL_PROC.get())) {
        Ok(r) => r,
        Err(e) => {
            log_panic("exp_val_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn hit_test_list_row(hwnd_list: HWND) -> Option<i32> {
    let ui = UI.get()?;
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    ScreenToClient(hwnd_list, &mut pt);
    let packed = ((pt.y as usize) << 16) | ((pt.x as usize) & 0xffff);
    let res = SendMessageW(hwnd_list, LB_ITEMFROMPOINT, 0, packed as LPARAM) as usize;
    if hiword(res) != 0 {
        return None;
    }
    let idx = loword(res) as i32;
    let count = SendMessageW(hwnd_list, LB_GETCOUNT, 0, 0) as i32;
    if idx < 0 || idx >= count {
        return None;
    }
    let top = SendMessageW(hwnd_list, LB_GETTOPINDEX, 0, 0) as i32;
    let rel_top = (idx - top) * ui.row_h;
    if pt.y >= rel_top && pt.y < rel_top + ui.row_h {
        Some(idx)
    } else {
        None
    }
}

unsafe fn handle_shared_key(vk: i32) -> bool {
    if vk == VK_ESCAPE {
        hide_popup();
        return true;
    }
    if vk == VK_RETURN {
        flush_pending_search();
        copy_selected_and_hide();
        return true;
    }
    if vk == VK_DOWN {
        flush_pending_search();
        move_selection(1);
        return true;
    }
    if vk == VK_UP {
        flush_pending_search();
        move_selection(-1);
        return true;
    }
    if vk == VK_DELETE {
        flush_pending_search();
        if let Some(ui) = UI.get() {
            let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
            if idx >= 0 {
                delete_at_index(idx);
            }
        }
        return true;
    }
    let ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
    if ctrl && vk == VK_P {
        flush_pending_search();
        toggle_pin_selected();
        return true;
    }
    if ctrl && vk == VK_E {
        open_view(ViewMode::Expand, false);
        return true;
    }
    false
}

// ═══════════════════════════════════════════════════════════════════════════
// Clipboard Ingest (Text, PNG, Animated GIF, CF_DIB/CF_DIBV5, Single Image Drop)
// ═══════════════════════════════════════════════════════════════════════════
fn ingest_prepared_into_store(
    store: &Store,
    prepared: PreparedCapture,
    recent_hashes: &[(String, Instant)],
) -> bool {
    match prepared {
        PreparedCapture::Text(text) => {
            let mime = "text/plain;charset=utf-8";
            let hash = compute_hash(mime, text.as_bytes());
            if recent_hashes.iter().any(|(h, _)| h == &hash) {
                return false;
            }
            if store.config().ignore_sensitive && sensitive::looks_sensitive_text(&text) {
                return false;
            }
            !text.trim().is_empty() && store.insert_text(&text, mime, None).is_ok()
        }
        PreparedCapture::Blob { mime, bytes } => {
            let hash = compute_hash(&mime, &bytes);
            if recent_hashes.iter().any(|(h, _)| h == &hash) {
                return false;
            }
            store.insert_blob(&bytes, &mime, None).is_ok()
        }
    }
}

unsafe fn on_store_ready(_hwnd: HWND) {
    let res = STORE_READY_RESULT.lock().ok().and_then(|mut g| g.take());
    let Some(res) = res else { return };
    let payload = match res {
        Ok(p) => p,
        Err(err) => {
            log_msg(&format!("FATAL: background Store open failed: {err}"));
            return;
        }
    };

    let Some(ui) = UI.get() else { return };
    let mut prewarm_lines: Option<Vec<Vec<u16>>> = None;

    let visible = IsWindowVisible(ui.hwnd_main) != 0;
    STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return };
        let Some(ref mut st) = *guard else { return };
        let store = payload.store;
        let pending = std::mem::take(&mut st.pending_captures);
        let mut replayed = false;
        for cap in pending {
            replayed |= ingest_prepared_into_store(&store, cap, &st.last_restored_hashes);
        }

        if replayed {
            st.dirty_history = true;
            st.dirty_pinned = true;
            st.dirty_expand = true;
        } else {
            let lines: Vec<Vec<u16>> = payload.rows.iter().map(|r| to_wide(&r.display_text())).collect();
            st.rows = payload.rows;
            st.expansions = payload.expansions;
            st.loaded_mode = Some(ViewMode::History);
            st.dirty_history = false;
            st.dirty_pinned = true;
            st.dirty_expand = false;
            prewarm_lines = Some(lines);
        }
        st.store = Some(store);
    });

    log_msg("ProClip ready");

    if let Some(lines) = prewarm_lines {
        if !visible || VIEW.get() == ViewMode::History {
            populate_main_listbox(&ui, &lines, 0);
            if visible && VIEW.get() == ViewMode::History {
                update_preview();
            }
            return;
        }
    }

    if visible {
        match VIEW.get() {
            ViewMode::History | ViewMode::Pinned => refresh_list(0),
            ViewMode::Expand => refresh_expand_list(0),
            ViewMode::Settings => {}
        }
    }
}

unsafe fn populate_main_listbox(ui: &UiHandles, lines: &[Vec<u16>], preserve_idx: i32) {
    SendMessageW(ui.hwnd_list, WM_SETREDRAW, 0, 0);
    SendMessageW(ui.hwnd_list, LB_RESETCONTENT, 0, 0);
    for line in lines {
        SendMessageW(ui.hwnd_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
    }
    if !lines.is_empty() {
        let target = preserve_idx.clamp(0, (lines.len() as i32) - 1);
        SendMessageW(ui.hwnd_list, LB_SETCURSEL, target as WPARAM, 0);
    }
    SendMessageW(ui.hwnd_list, WM_SETREDRAW, 1, 0);
    InvalidateRect(ui.hwnd_list, null_ptr(), 1);
}

unsafe fn on_clipboard_update(hwnd: HWND) {
    let Some(ui) = UI.get() else { return };
    let Some(captured) = read_clipboard_content(hwnd, ui.fmt_png, ui.fmt_gif) else {
        return;
    };

    let allow_img = PREFS.get().capture_images;
    let prepared = match captured {
        ClipboardContent::Text(t) => PreparedCapture::Text(t),
        ClipboardContent::Blob { mime, bytes } => {
            if !allow_img {
                return;
            }
            PreparedCapture::Blob { mime, bytes }
        }
        ClipboardContent::Dib(dib) => {
            if !allow_img {
                return;
            }
            match dib_to_png(&dib) {
                Some(png) => PreparedCapture::Blob {
                    mime: "image/png".to_string(),
                    bytes: png,
                },
                None => return,
            }
        }
    };

    let mut refresh_needed = false;

    STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            log_msg("WARNING: STATE already borrowed in on_clipboard_update");
            return;
        };
        let Some(ref mut st) = *guard else { return };

        let now = Instant::now();
        st.last_restored_hashes
            .retain(|(_, ts)| now.duration_since(*ts) < Duration::from_secs(3));

        let Some(ref store) = st.store else {
            st.pending_captures.push(prepared);
            return;
        };

        if ingest_prepared_into_store(store, prepared, &st.last_restored_hashes) {
            st.dirty_history = true;
            st.dirty_pinned = true;
            refresh_needed = true;
        }
    });

    if refresh_needed
        && IsWindowVisible(ui.hwnd_main) != 0
        && matches!(VIEW.get(), ViewMode::History | ViewMode::Pinned)
    {
        refresh_list(0);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Window Show / Hide / Mode Switching
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn toggle_popup_mode(target: ViewMode) {
    let Some(ui) = UI.get() else { return };
    let visible = IsWindowVisible(ui.hwnd_main) != 0;
    let same = VIEW.get() == target;
    if visible && same {
        hide_popup();
        return;
    }
    open_view(target, false);
}

unsafe fn open_view(mode: ViewMode, is_startup: bool) {
    if mode == ViewMode::Expand {
        ensure_expand_controls();
    } else if mode == ViewMode::Settings {
        ensure_settings_controls();
    }
    let Some(mut ui) = UI.get() else { return };

    let already_visible = IsWindowVisible(ui.hwnd_main) != 0;
    if !already_visible {
        let fg = GetForegroundWindow();
        let prev = if !fg.is_null() && fg != ui.hwnd_main {
            Some(fg)
        } else {
            None
        };
        let _ = STATE.with(|s| {
            if let Ok(mut guard) = s.try_borrow_mut() {
                if let Some(ref mut st) = *guard {
                    st.prev_foreground = prev;
                }
            }
        });

        if !is_startup {
            let (cx, cy) = centered_origin(ui.win_w, ui.win_h);
            ui.last_win_x = cx;
            ui.last_win_y = cy;
            UI.set(Some(ui));
            SetWindowPos(
                ui.hwnd_main,
                null_mut(),
                cx,
                cy,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    VIEW.set(mode);
    KillTimer(ui.hwnd_main, TIMER_GIF_FRAME);
    KillTimer(ui.hwnd_main, TIMER_SEARCH_DEBOUNCE);
    KillTimer(ui.hwnd_main, TIMER_PREVIEW_FULL);
    SEARCH_DEBOUNCE_PENDING.set(false);

    let show_hist = if matches!(mode, ViewMode::History | ViewMode::Pinned) { SW_SHOW } else { SW_HIDE };
    let show_exp = if mode == ViewMode::Expand { SW_SHOW } else { SW_HIDE };

    ShowWindow(ui.hwnd_search, show_hist);
    ShowWindow(ui.hwnd_list, show_hist);
    ShowWindow(ui.hwnd_meta, show_hist);
    ShowWindow(ui.hwnd_copy_btn, show_hist);
    ShowWindow(ui.hwnd_pin_btn, show_hist);
    ShowWindow(ui.hwnd_del_btn, show_hist);
    if !matches!(mode, ViewMode::History | ViewMode::Pinned) {
        ShowWindow(ui.hwnd_preview, SW_HIDE);
        ShowWindow(ui.hwnd_img_preview, SW_HIDE);
    }

    show_if(ui.hwnd_exp_key, show_exp);
    show_if(ui.hwnd_exp_pipe, show_exp);
    show_if(ui.hwnd_exp_val, show_exp);
    show_if(ui.hwnd_exp_add, show_exp);
    show_if(ui.hwnd_exp_list, show_exp);
    show_if(ui.hwnd_exp_status, show_exp);

    show_settings_controls_for_tab(&ui, mode);

    match mode {
        ViewMode::History | ViewMode::Pinned => {
            let cue = if mode == ViewMode::Pinned {
                "Search pinned snippets... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)"
            } else {
                "Search Clipboard... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)"
            };
            SendMessageW(ui.hwnd_search, EM_SETCUEBANNER, 1, to_wide(cue).as_ptr() as LPARAM);
            SetWindowTextW(
                ui.hwnd_footer,
                to_wide("Enter / DblClick: Copy (;expand auto-pastes)  •  Ctrl+P: Pin  •  Right-click / Del: Delete  •  Esc: Close").as_ptr(),
            );
            let had_search = GetWindowTextLengthW(ui.hwnd_search) > 0;
            if had_search {
                IGNORE_SEARCH_CHANGE.set(true);
                SetWindowTextW(ui.hwnd_search, to_wide("").as_ptr());
                IGNORE_SEARCH_CHANGE.set(false);
            }
            let need_reload = had_search
                || STATE
                    .with(|s| {
                        let Ok(g) = s.try_borrow() else { return true };
                        let Some(ref st) = *g else { return true };
                        if st.loaded_mode != Some(mode) {
                            return true;
                        }
                        match mode {
                            ViewMode::History => st.dirty_history,
                            ViewMode::Pinned => st.dirty_pinned,
                            _ => true,
                        }
                    });
            if need_reload {
                refresh_list(0);
            } else {
                // Re-arm preview in case GIF timer was killed on hide.
                update_preview();
            }
        }
        ViewMode::Expand => {
            SetWindowTextW(
                ui.hwnd_footer,
                to_wide("Enter / DblClick: Copy & Auto-Paste  •  Right-click / Del: Remove  •  Esc / Click outside: Close").as_ptr(),
            );
            if GetWindowTextLengthW(ui.hwnd_exp_key) > 0 {
                SetWindowTextW(ui.hwnd_exp_key, to_wide("").as_ptr());
            }
            if GetWindowTextLengthW(ui.hwnd_exp_val) > 0 {
                SetWindowTextW(ui.hwnd_exp_val, to_wide("").as_ptr());
            }
            let need_reload = STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|st| st.dirty_expand))
                    .unwrap_or(true)
            });
            if need_reload {
                refresh_expand_list(0);
            }
        }
        ViewMode::Settings => {
            SetWindowTextW(
                ui.hwnd_footer,
                to_wide("Pick a category on the left  •  Changes apply & save immediately  •  Esc: Close").as_ptr(),
            );
        }
    }

    InvalidateRect(ui.hwnd_main, null_ptr(), 1);
    for &btn in &[
        ui.hwnd_btn_history,
        ui.hwnd_btn_pinned,
        ui.hwnd_btn_expand,
        ui.hwnd_btn_settings,
    ] {
        InvalidateRect(btn, null_ptr(), 1);
    }

    sync_backdrop_window(
        ui.hwnd_glass,
        ui.hwnd_main,
        ui.last_win_x,
        ui.last_win_y,
        ui.win_w,
        ui.win_h,
        true,
    );
    ShowWindow(ui.hwnd_main, SW_SHOW);
    SetForegroundWindow(ui.hwnd_main);
    match mode {
        ViewMode::History | ViewMode::Pinned => {
            SetFocus(ui.hwnd_search);
        }
        ViewMode::Expand => {
            SetFocus(ui.hwnd_exp_key);
        }
        ViewMode::Settings => {
            SetFocus(ui.hwnd_set_theme);
        }
    }
}

unsafe fn hide_popup() {
    IS_ACTIVATED.set(false);
    SEARCH_DEBOUNCE_PENDING.set(false);
    if let Some(ui) = UI.get() {
        KillTimer(ui.hwnd_main, TIMER_GIF_FRAME);
        KillTimer(ui.hwnd_main, TIMER_SEARCH_DEBOUNCE);
        KillTimer(ui.hwnd_main, TIMER_PREVIEW_FULL);
        sync_backdrop_window(ui.hwnd_glass, ui.hwnd_main, 0, 0, 0, 0, false);
        ShowWindow(ui.hwnd_main, SW_HIDE);
    }
}

unsafe fn flush_pending_search() {
    if !SEARCH_DEBOUNCE_PENDING.get() {
        return;
    }
    SEARCH_DEBOUNCE_PENDING.set(false);
    if let Some(ui) = UI.get() {
        KillTimer(ui.hwnd_main, TIMER_SEARCH_DEBOUNCE);
    }
    refresh_list(0);
}

unsafe fn get_window_text_string(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
    String::from_utf16_lossy(&buf[..len as usize])
}

// ═══════════════════════════════════════════════════════════════════════════
// History / Pinned List + Preview (Text, Image, Animated GIF)
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn refresh_list(preserve_idx: i32) {
    let Some(ui) = UI.get() else { return };
    if !matches!(VIEW.get(), ViewMode::History | ViewMode::Pinned) {
        return;
    }
    let query = get_window_text_string(ui.hwnd_search);
    let permanent_only = VIEW.get() == ViewMode::Pinned;

    let display: Option<Vec<Vec<u16>>> = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in refresh_list");
                return None;
            }
        };
        let st = guard.as_mut()?;
        let store = st.store.as_ref()?;
        let mut rows: Vec<ListRow> = Vec::new();

        let q_trim = query.trim();
        if q_trim.starts_with(';') {
            let q_lower = q_trim.to_ascii_lowercase();
            if let Ok(exps) = store.list_expansions(true) {
                for exp in exps {
                    if exp.trigger.to_ascii_lowercase().starts_with(&q_lower) {
                        rows.push(ListRow::Expansion(exp));
                    }
                }
            }
        }

        let max_items = PREFS.get().max_items();
        let filter = ListFilter {
            pinned: if permanent_only { Some(true) } else { None },
            kind: None,
            limit: if q_trim.is_empty() { max_items } else { max_items.max(100) },
            offset: 0,
        };
        let entries = if q_trim.is_empty() {
            store.list(&filter).unwrap_or_default()
        } else {
            store.search(q_trim, &filter).unwrap_or_default()
        };
        for e in entries {
            rows.push(ListRow::Entry(e));
        }

        let lines: Vec<Vec<u16>> = rows.iter().map(|r| to_wide(&r.display_text())).collect();
        st.rows = rows;
        if q_trim.is_empty() {
            let mode = VIEW.get();
            st.loaded_mode = Some(mode);
            if mode == ViewMode::History {
                st.dirty_history = false;
            } else if mode == ViewMode::Pinned {
                st.dirty_pinned = false;
            }
        } else {
            st.loaded_mode = None;
        }
        Some(lines)
    });

    let Some(lines) = display else { return };
    populate_main_listbox(&ui, &lines, preserve_idx);

    update_preview();
}

unsafe fn move_selection(delta: i32) {
    let Some(ui) = UI.get() else { return };
    let count = SendMessageW(ui.hwnd_list, LB_GETCOUNT, 0, 0) as i32;
    if count <= 0 {
        return;
    }
    let cur = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    let nxt = (cur + delta).clamp(0, count - 1);
    SendMessageW(ui.hwnd_list, LB_SETCURSEL, nxt as WPARAM, 0);
    update_preview();
}

unsafe fn update_preview() {
    let Some(ui) = UI.get() else { return };
    KillTimer(ui.hwnd_main, TIMER_GIF_FRAME);
    KillTimer(ui.hwnd_main, TIMER_PREVIEW_FULL);
    let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;

    enum PreviewInfo {
        Empty,
        Text { meta: String, text: String },
        Media { meta: String, mime: String, blob_path: String, thumb_path: Option<String> },
    }

    let info = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => return None,
        };
        let st = guard.as_mut()?;
        st.preview_frames.clear();
        st.preview_frame_idx = 0;
        st.preview_seq = st.preview_seq.wrapping_add(1);
        st.pending_media = None;

        if idx < 0 || (idx as usize) >= st.rows.len() {
            st.current_is_pinned = false;
            return Some(PreviewInfo::Empty);
        }

        match st.rows[idx as usize].clone() {
            ListRow::Expansion(exp) => {
                st.current_is_pinned = true;
                Some(PreviewInfo::Text {
                    meta: format!("Expansion {}  •  Auto-Paste", exp.trigger),
                    text: exp.replacement.replace("\r\n", "\n").replace('\n', "\r\n"),
                })
            }
            ListRow::Entry(summary) => {
                st.current_is_pinned = summary.is_pinned;
                let meta = format!("{}  •  {}  •  Copy only", summary.mime_type, format_bytes(summary.byte_size));
                let full_opt = st.store.as_ref().and_then(|store| store.get_entry(summary.id).ok());
                if matches!(summary.kind, EntryKind::Image | EntryKind::Gif) {
                    if let Some(ref full) = full_opt {
                        if let Some(ref blob_path) = full.blob_path {
                            return Some(PreviewInfo::Media {
                                meta,
                                mime: full.mime_type.clone(),
                                blob_path: blob_path.clone(),
                                thumb_path: summary.thumb_path,
                            });
                        }
                    }
                }
                let text = full_opt
                    .and_then(|e| e.text_content)
                    .unwrap_or_else(|| summary.preview.clone());
                Some(PreviewInfo::Text {
                    meta,
                    text: text.replace("\r\n", "\n").replace('\n', "\r\n"),
                })
            }
        }
    });

    let Some(info) = info else { return };

    match info {
        PreviewInfo::Empty => {
            SetWindowTextW(ui.hwnd_meta, to_wide("No entries").as_ptr());
            SetWindowTextW(ui.hwnd_preview, to_wide("").as_ptr());
            ShowWindow(ui.hwnd_img_preview, SW_HIDE);
            ShowWindow(ui.hwnd_preview, SW_SHOW);
        }
        PreviewInfo::Text { meta, text } => {
            SetWindowTextW(ui.hwnd_meta, to_wide(&meta).as_ptr());
            SetWindowTextW(ui.hwnd_preview, to_wide(&text).as_ptr());
            ShowWindow(ui.hwnd_img_preview, SW_HIDE);
            ShowWindow(ui.hwnd_preview, SW_SHOW);
        }
        PreviewInfo::Media { meta, mime, blob_path, thumb_path } => {
            SetWindowTextW(ui.hwnd_meta, to_wide(&meta).as_ptr());
            // Show fast 128x128 thumbnail first if available; delay full/GIF decode by 80ms so scrolling never stalls.
            let fast_frames = thumb_path
                .as_deref()
                .and_then(|tp| std::fs::read(tp).ok())
                .and_then(|bytes| {
                    decode_preview_frames(
                        &bytes,
                        "image/png",
                        ui.preview_w.max(64) as u32,
                        ui.preview_h.max(64) as u32,
                    )
                });

            if let Some(frames) = fast_frames {
                let _ = STATE.with(|s| {
                    if let Ok(mut guard) = s.try_borrow_mut() {
                        if let Some(ref mut st) = *guard {
                            st.preview_frames = frames;
                            st.preview_frame_idx = 0;
                            st.pending_media = Some((mime, blob_path));
                        }
                    }
                });
                ShowWindow(ui.hwnd_preview, SW_HIDE);
                ShowWindow(ui.hwnd_img_preview, SW_SHOW);
                InvalidateRect(ui.hwnd_img_preview, null_ptr(), 1);
                SetTimer(ui.hwnd_main, TIMER_PREVIEW_FULL, 80, None);
            } else {
                let seq = STATE
                    .with(|s| s.try_borrow().ok().and_then(|g| g.as_ref().map(|st| st.preview_seq)))
                    .unwrap_or(0);
                spawn_media_decode(&ui, seq, mime, blob_path);
            }
        }
    }

    InvalidateRect(ui.hwnd_pin_btn, null_ptr(), 1);
}

unsafe fn on_preview_full_timer(hwnd_main: HWND) {
    let Some(ui) = UI.get() else { return };
    if IsWindowVisible(hwnd_main) == 0
        || !matches!(VIEW.get(), ViewMode::History | ViewMode::Pinned)
    {
        return;
    }
    let pending = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return None };
        let st = guard.as_mut()?;
        st.pending_media.take().map(|(m, p)| (st.preview_seq, m, p))
    });
    if let Some((seq, mime, blob_path)) = pending {
        spawn_media_decode(&ui, seq, mime, blob_path);
    }
}

unsafe fn spawn_media_decode(ui: &UiHandles, seq: usize, mime: String, blob_path: String) {
    let max_w = ui.preview_w.max(64) as u32;
    let max_h = ui.preview_h.max(64) as u32;
    let hwnd_addr = ui.hwnd_main as usize;

    std::thread::spawn(move || {
        let decoded = std::fs::read(&blob_path).ok().and_then(|bytes| {
            decode_preview_frames(&bytes, &mime, max_w, max_h)
        });
        if let Some(frames) = decoded {
            if let Ok(mut slot) = PREVIEW_RESULT.lock() {
                *slot = Some((seq, frames));
            }
            PostMessageW(hwnd_addr as HWND, WM_APP_PREVIEW_READY, seq as WPARAM, 0);
        }
    });
}

unsafe fn on_preview_ready(hwnd_main: HWND, seq: usize) {
    let Some(ui) = UI.get() else { return };
    if IsWindowVisible(hwnd_main) == 0
        || !matches!(VIEW.get(), ViewMode::History | ViewMode::Pinned)
    {
        return;
    }
    let result = PREVIEW_RESULT.lock().ok().and_then(|mut s| {
        if s.as_ref().map(|(id, _)| *id) == Some(seq) {
            s.take().map(|(_, frames)| frames)
        } else {
            None
        }
    });
    let Some(frames) = result else { return };

    let first_delay = if frames.len() > 1 {
        Some(frames[0].delay_ms.max(20))
    } else {
        None
    };
    let applied = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return false };
        let Some(ref mut st) = *guard else { return false };
        if st.preview_seq != seq {
            return false;
        }
        st.preview_frames = frames;
        st.preview_frame_idx = 0;
        true
    });
    if applied {
        ShowWindow(ui.hwnd_preview, SW_HIDE);
        ShowWindow(ui.hwnd_img_preview, SW_SHOW);
        InvalidateRect(ui.hwnd_img_preview, null_ptr(), 1);
        if let Some(delay) = first_delay {
            SetTimer(ui.hwnd_main, TIMER_GIF_FRAME, delay, None);
        }
    }
}

unsafe fn toggle_pin_selected() {
    let Some(ui) = UI.get() else { return };
    let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    if idx < 0 {
        return;
    }

    let ok = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return false };
        let Some(ref mut st) = *guard else { return false };
        let Some(ref store) = st.store else { return false };
        if let Some(ListRow::Entry(entry)) = st.rows.get(idx as usize) {
            if entry.is_pinned {
                let _ = store.unpin(entry.id);
            } else {
                let _ = store.pin(entry.id);
            }
            st.dirty_history = true;
            st.dirty_pinned = true;
            return true;
        }
        false
    });
    if ok {
        refresh_list(idx);
    }
    SetFocus(ui.hwnd_search);
}

unsafe fn delete_at_index(idx: i32) {
    let deleted = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return false };
        let Some(ref mut st) = *guard else { return false };
        let Some(ref store) = st.store else { return false };
        match st.rows.get(idx as usize) {
            Some(ListRow::Entry(entry)) => {
                let _ = store.delete(entry.id);
                st.dirty_history = true;
                st.dirty_pinned = true;
                true
            }
            Some(ListRow::Expansion(exp)) => {
                let _ = store.remove_expansion(&exp.trigger);
                st.dirty_expand = true;
                true
            }
            None => false,
        }
    });
    if deleted {
        refresh_list(idx);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Expand Mode Functions
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn refresh_expand_list(preserve_idx: i32) {
    let Some(ui) = UI.get() else { return };

    let lines: Option<Vec<Vec<u16>>> = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return None };
        let st = guard.as_mut()?;
        let store = st.store.as_ref()?;
        st.expansions = store.list_expansions(false).unwrap_or_default();
        st.dirty_expand = false;
        let out = st
            .expansions
            .iter()
            .map(|e| {
                let rep = e.replacement.replace(['\r', '\n'], " ");
                to_wide(&format!("{}   |   {rep}", e.trigger))
            })
            .collect();
        Some(out)
    });

    let Some(lines) = lines else { return };
    SendMessageW(ui.hwnd_exp_list, WM_SETREDRAW, 0, 0);
    SendMessageW(ui.hwnd_exp_list, LB_RESETCONTENT, 0, 0);
    for line in &lines {
        SendMessageW(ui.hwnd_exp_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
    }
    if !lines.is_empty() {
        let target = preserve_idx.clamp(0, (lines.len() as i32) - 1);
        SendMessageW(ui.hwnd_exp_list, LB_SETCURSEL, target as WPARAM, 0);
    }
    SendMessageW(ui.hwnd_exp_list, WM_SETREDRAW, 1, 0);
    InvalidateRect(ui.hwnd_exp_list, null_ptr(), 1);
}

unsafe fn add_expansion_from_inputs() {
    let Some(ui) = UI.get() else { return };
    let key = get_window_text_string(ui.hwnd_exp_key);
    let val = get_window_text_string(ui.hwnd_exp_val);
    let key_t = key.trim();
    if key_t.is_empty() {
        SetWindowTextW(ui.hwnd_exp_status, to_wide("Please enter a Key (e.g. ;gmail)").as_ptr());
        SetFocus(ui.hwnd_exp_key);
        return;
    }
    if val.trim().is_empty() {
        SetWindowTextW(ui.hwnd_exp_status, to_wide("Please enter a Value").as_ptr());
        SetFocus(ui.hwnd_exp_val);
        return;
    }

    let ok = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return false };
        let Some(ref mut st) = *guard else { return false };
        st.store
            .as_ref()
            .is_some_and(|store| store.add_expansion(key_t, &val).is_ok())
    });

    if ok {
        SetWindowTextW(ui.hwnd_exp_key, to_wide("").as_ptr());
        SetWindowTextW(ui.hwnd_exp_val, to_wide("").as_ptr());
        SetWindowTextW(
            ui.hwnd_exp_status,
            to_wide(&format!("Saved '{key_t}' — Enter/DblClick to auto-paste")).as_ptr(),
        );
        refresh_expand_list(0);
        SetFocus(ui.hwnd_exp_key);
    } else {
        SetWindowTextW(ui.hwnd_exp_status, to_wide("Failed to save expansion").as_ptr());
    }
}

unsafe fn delete_expansion_at_index(idx: i32) {
    let Some(ui) = UI.get() else { return };
    let removed_trig = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return None };
        let st = guard.as_mut()?;
        let store = st.store.as_ref()?;
        let trig = st.expansions.get(idx as usize)?.trigger.clone();
        if store.remove_expansion(&trig).is_ok() {
            Some(trig)
        } else {
            None
        }
    });
    if let Some(trig) = removed_trig {
        SetWindowTextW(ui.hwnd_exp_status, to_wide(&format!("Removed '{trig}'")).as_ptr());
        refresh_expand_list(idx);
    }
}

unsafe fn trigger_selected_expansion_and_hide() {
    let Some(ui) = UI.get() else { return };
    let idx = SendMessageW(ui.hwnd_exp_list, LB_GETCURSEL, 0, 0) as i32;
    if idx < 0 {
        return;
    }

    let payload = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else { return None };
        let st = guard.as_mut()?;
        let delay = st.store.as_ref()?.config().paste_delay_ms;
        let exp = st.expansions.get(idx as usize)?.clone();
        let text = exp.replacement;
        let prev = st.prev_foreground;
        let hash = compute_hash("text/plain;charset=utf-8", text.as_bytes());
        st.last_restored_hashes.push((hash, Instant::now()));
        Some((text, delay, prev))
    });

    let allow_paste = PREFS.get().auto_paste_expand;
    if let Some((text, delay, prev)) = payload {
        hide_popup();
        write_clipboard_text(ui.hwnd_main, &text);
        if allow_paste {
            restore_foreground(prev);
            std::thread::sleep(Duration::from_millis(delay.max(90)));
            send_ctrl_v();
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Copy (History/Pinned = Copy Only, Expand = Auto-Paste)
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn restore_foreground(prev: Option<HWND>) {
    if let Some(fg) = prev {
        if !fg.is_null() && IsWindow(fg) != 0 {
            SetForegroundWindow(fg);
        }
    }
}

unsafe fn copy_selected_and_hide() {
    let Some(ui) = UI.get() else { return };
    let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    if idx < 0 {
        return;
    }

    enum CopyPayload {
        Text {
            text: String,
            auto_paste: bool,
            delay_ms: u64,
            prev: Option<HWND>,
        },
        Media {
            mime: String,
            blob_path: String,
            bytes: Vec<u8>,
        },
    }

    let payload: Option<CopyPayload> = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            log_msg("WARNING: STATE already borrowed in copy_selected_and_hide");
            return None;
        };
        let st = guard.as_mut()?;
        let delay_ms = st.store.as_ref()?.config().paste_delay_ms;
        let row = st.rows.get(idx as usize)?.clone();
        let prev = st.prev_foreground;
        let now = Instant::now();

        match row {
            ListRow::Expansion(exp) => {
                let h = compute_hash("text/plain;charset=utf-8", exp.replacement.as_bytes());
                st.last_restored_hashes.push((h, now));
                // Auto-paste only for Expand entries (when enabled in Settings).
                Some(CopyPayload::Text {
                    text: exp.replacement,
                    auto_paste: PREFS.get().auto_paste_expand,
                    delay_ms,
                    prev,
                })
            }
            ListRow::Entry(summary) => {
                let store = st.store.as_ref()?;
                let entry = store.get_entry(summary.id).ok()?;
                let _ = store.touch_entry(summary.id);
                st.dirty_history = true;
                st.dirty_pinned = true;
                st.last_restored_hashes.push((entry.content_hash.clone(), now));
                if matches!(entry.kind, EntryKind::Image | EntryKind::Gif) {
                    if let Some(ref bp) = entry.blob_path {
                        if let Ok(bytes) = std::fs::read(bp) {
                            return Some(CopyPayload::Media {
                                mime: entry.mime_type,
                                blob_path: bp.clone(),
                                bytes,
                            });
                        }
                    }
                }
                let text = entry.text_content.unwrap_or(entry.preview);
                let h_txt = compute_hash("text/plain;charset=utf-8", text.as_bytes());
                st.last_restored_hashes.push((h_txt, now));
                // Normal history and pinned entries never auto-paste; copy only.
                Some(CopyPayload::Text {
                    text,
                    auto_paste: false,
                    delay_ms,
                    prev,
                })
            }
        }
    });

    let Some(payload) = payload else { return };

    match payload {
        CopyPayload::Text { text, auto_paste, delay_ms, prev } => {
            hide_popup();
            write_clipboard_text(ui.hwnd_main, &text);
            restore_foreground(prev);
            if auto_paste {
                std::thread::sleep(Duration::from_millis(delay_ms.max(90)));
                send_ctrl_v();
            }
        }
        CopyPayload::Media { mime, blob_path, bytes } => {
            let dib = image_to_dib(&bytes);
            if let Some(ref d) = dib {
                if !mime.starts_with("image/png") && !mime.starts_with("image/gif") {
                    if let Some(png) = dib_to_png(d) {
                        let h_png = compute_hash("image/png", &png);
                        let _ = STATE.with(|s| {
                            if let Ok(mut g) = s.try_borrow_mut() {
                                if let Some(ref mut st) = *g {
                                    st.last_restored_hashes.push((h_png, Instant::now()));
                                }
                            }
                        });
                    }
                }
            }
            hide_popup();
            write_clipboard_image(
                ui.hwnd_main,
                &mime,
                &bytes,
                Some(&blob_path),
                dib.as_deref(),
                ui.fmt_png,
                ui.fmt_gif,
            );
        }
    }
}
