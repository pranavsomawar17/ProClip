//! ProClip Windows GUI — curved dark Win32 UI with large readable fonts,
//! image + animated GIF capture/preview/restore, auto-paste, click-outside
//! dismissal, and dedicated Expand key-value GUI.
//!
//! # Re-entrancy Safety
//! Every access to `STATE` (`RefCell<Option<AppState>>`) follows a strict
//! two-phase rule:
//! 1. Acquire `try_borrow()` / `try_borrow_mut()`, read/mutate pure Rust/SQLite
//!    state, copy small scalars/strings out, and **drop** the guard.
//! 2. Perform all Win32 message-sending calls (`SetWindowTextW`, `SendMessageW`,
//!    `ShowWindow`, `SetFocus`, `InvalidateRect`) outside the borrow.
//!
//! Copyable Win32 handles, GDI objects, and layout rectangles live in separate
//! `thread_local! Cell`s so `WM_PAINT`, `WM_DRAWITEM`, `WM_CTLCOLOR*`, and
//! subclassed `WNDPROC`s rarely or never touch `STATE`.

use crate::win32::*;
use proclip_core::imgutil::{decode_preview_frames, dib_to_png, image_to_dib, DecodedFrame};
use proclip_core::store::compute_hash;
use proclip_core::{sensitive, Config, EntryKind, EntrySummary, Expansion, ListFilter, Store};
use std::cell::{Cell, RefCell};
use std::panic::catch_unwind;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

// ── hotkey & timer IDs ──────────────────────────────────────────────────────
const HOTKEY_HISTORY: i32 = 1; // Win + J
const HOTKEY_PINNED: i32 = 2;  // Win + Alt + J
const TIMER_GIF_FRAME: usize = 1;

// ── control IDs ─────────────────────────────────────────────────────────────
const ID_BTN_HISTORY: usize = 101;
const ID_BTN_PINNED: usize = 102;
const ID_BTN_EXPAND: usize = 103;
const ID_SEARCH: usize = 104;
const ID_LIST: usize = 105;
const ID_META: usize = 106;
const ID_PIN_BTN: usize = 107;
const ID_PREVIEW: usize = 108;
const ID_IMG_PREVIEW: usize = 109;
const ID_FOOTER: usize = 110;

const ID_EXP_KEY: usize = 201;
const ID_EXP_PIPE: usize = 202;
const ID_EXP_VAL: usize = 203;
const ID_EXP_ADD: usize = 204;
const ID_EXP_LIST: usize = 205;
const ID_EXP_STATUS: usize = 206;

const BASE_WIN_W: i32 = 900;
const BASE_WIN_H: i32 = 560;
const BASE_ROW_H: i32 = 42;

const VK_J: i32 = 0x4A;
const VK_E: i32 = 0x45;
const LB_GETTOPINDEX: UINT = 0x018E;

// ── Kanagawa-inspired palette ───────────────────────────────────────────────
fn col_bg() -> DWORD { rgb(31, 31, 40) }        // #1F1F28
fn col_panel() -> DWORD { rgb(42, 42, 55) }     // #2A2A37
fn col_input() -> DWORD { rgb(36, 36, 48) }     // #242430
fn col_btn() -> DWORD { rgb(52, 54, 72) }       // #343648
fn col_border() -> DWORD { rgb(66, 70, 92) }    // #42465C
fn col_accent() -> DWORD { rgb(126, 156, 216) } // #7E9CD8
fn col_text() -> DWORD { rgb(220, 215, 186) }   // #DCD7BA
fn col_muted() -> DWORD { rgb(147, 153, 178) }  // #9399B2
fn col_dark_fg() -> DWORD { rgb(24, 24, 34) }   // #181822
fn col_gold() -> DWORD { rgb(230, 195, 132) }   // #E6C384

#[derive(Copy, Clone, PartialEq, Eq)]
enum ViewMode {
    History,
    Pinned,
    Expand,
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
    hwnd_main: HWND,
    hwnd_btn_history: HWND,
    hwnd_btn_pinned: HWND,
    hwnd_btn_expand: HWND,
    hwnd_search: HWND,
    hwnd_list: HWND,
    hwnd_meta: HWND,
    hwnd_pin_btn: HWND,
    hwnd_preview: HWND,
    hwnd_img_preview: HWND,
    hwnd_footer: HWND,
    hwnd_exp_key: HWND,
    hwnd_exp_pipe: HWND,
    hwnd_exp_val: HWND,
    hwnd_exp_add: HWND,
    hwnd_exp_list: HWND,
    hwnd_exp_status: HWND,
    font_ui: HFONT,
    font_bold: HFONT,
    brush_bg: HBRUSH,
    brush_panel: HBRUSH,
    brush_input: HBRUSH,
    brush_accent: HBRUSH,
    brush_btn: HBRUSH,
    pen_border: HPEN,
    pen_accent: HPEN,
    rc_search: RECT,
    rc_left: RECT,
    rc_right: RECT,
    rc_exp_top: RECT,
    rc_exp_key: RECT,
    rc_exp_val: RECT,
    rc_exp_list: RECT,
    fmt_png: UINT,
    fmt_gif: UINT,
}

struct AppState {
    store: Store,
    rows: Vec<ListRow>,
    expansions: Vec<Expansion>,
    current_is_pinned: bool,
    preview_frames: Vec<DecodedFrame>,
    preview_frame_idx: usize,
    last_restored_hashes: Vec<(String, Instant)>,
    prev_foreground: Option<HWND>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static UI: Cell<Option<UiHandles>> = const { Cell::new(None) };
    static VIEW: Cell<ViewMode> = const { Cell::new(ViewMode::History) };
    static IS_ACTIVATED: Cell<bool> = const { Cell::new(false) };
    static IN_MODAL: Cell<bool> = const { Cell::new(false) };

    static ORIG_SEARCH_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_LIST_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_LIST_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_KEY_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_EXP_VAL_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_IMG_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
}

// ── diagnostics & panic helpers ─────────────────────────────────────────────
fn log_msg(msg: &str) {
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(&base).join("proclip");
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

// ── entry point ─────────────────────────────────────────────────────────────
pub fn run() -> anyhow::Result<()> {
    enable_dpi_awareness();
    log_msg("ProClip starting up");

    let config = Config::load()?;
    log_msg("Config loaded");
    let store = Store::open(config)?;
    log_msg("Store opened");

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
            log_msg("Another instance found — signalled it to show, exiting");
            return Ok(());
        }

        let dpi = get_system_dpi();
        let sc = |v: i32| scale_px(v, dpi);
        let win_w = sc(BASE_WIN_W);
        let win_h = sc(BASE_WIN_H);
        let row_h = sc(BASE_ROW_H);

        let brush_bg = CreateSolidBrush(col_bg());
        let brush_panel = CreateSolidBrush(col_panel());
        let brush_input = CreateSolidBrush(col_input());
        let brush_accent = CreateSolidBrush(col_accent());
        let brush_btn = CreateSolidBrush(col_btn());
        let pen_border = CreatePen(PS_SOLID, sc(1).max(1), col_border());
        let pen_accent = CreatePen(PS_SOLID, sc(2).max(1), col_accent());

        let font_ui = make_ui_font("Segoe UI", 12, dpi, FW_NORMAL);
        let font_bold = make_ui_font("Segoe UI", 12, dpi, FW_SEMIBOLD);
        let font_small = make_ui_font("Segoe UI", 10, dpi, FW_NORMAL);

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
        let hwnd = create_window_simple(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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
        log_msg("Main window created");

        // Curved edges: prefer Windows 11 DWM rounded corners; fall back to SetWindowRgn on Win 10.
        let dwm_rounded = apply_dwm_rounded_dark(hwnd, col_accent());
        if !dwm_rounded {
            let radius = sc(20);
            let rgn = CreateRoundRectRgn(0, 0, win_w + 1, win_h + 1, radius, radius);
            if !rgn.is_null() {
                SetWindowRgn(hwnd, rgn, 1);
            }
        }

        // ── Top bar geometry ────────────────────────────────────────────
        let btn_y = sc(16);
        let btn_h = sc(40);
        let hwnd_btn_history = create_window_simple(
            0, "BUTTON", "History",
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            sc(18), btn_y, sc(96), btn_h, hwnd, ID_BTN_HISTORY, instance,
        );
        let hwnd_btn_pinned = create_window_simple(
            0, "BUTTON", "Pinned",
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            sc(122), btn_y, sc(92), btn_h, hwnd, ID_BTN_PINNED, instance,
        );
        let hwnd_btn_expand = create_window_simple(
            0, "BUTTON", "Expand",
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            sc(222), btn_y, sc(96), btn_h, hwnd, ID_BTN_EXPAND, instance,
        );

        let rc_search = RECT {
            left: sc(332),
            top: sc(16),
            right: win_w - sc(18),
            bottom: sc(56),
        };
        let hwnd_search = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | WS_VISIBLE | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            rc_search.left + sc(12),
            rc_search.top + sc(7),
            (rc_search.right - rc_search.left) - sc(24),
            sc(26),
            hwnd,
            ID_SEARCH,
            instance,
        );
        SendMessageW(hwnd_search, WM_SETFONT, font_ui as WPARAM, 1);
        let cue = to_wide("Search history or type ;trigger...");
        SendMessageW(hwnd_search, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);

        // ── History / Pinned cards ──────────────────────────────────────
        let body_top = sc(70);
        let body_bottom = win_h - sc(40);
        let rc_left = RECT {
            left: sc(18),
            top: body_top,
            right: sc(404),
            bottom: body_bottom,
        };
        let rc_right = RECT {
            left: sc(418),
            top: body_top,
            right: win_w - sc(18),
            bottom: body_bottom,
        };

        let hwnd_list = create_window_simple(
            0,
            "LISTBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
            rc_left.left + sc(8),
            rc_left.top + sc(8),
            (rc_left.right - rc_left.left) - sc(16),
            (rc_left.bottom - rc_left.top) - sc(16),
            hwnd,
            ID_LIST,
            instance,
        );
        SendMessageW(hwnd_list, WM_SETFONT, font_ui as WPARAM, 1);
        SendMessageW(hwnd_list, LB_SETITEMHEIGHT, 0, row_h as LPARAM);
        apply_dark_scrollbar(hwnd_list);

        let hwnd_meta = create_window_simple(
            0, "STATIC", "",
            WS_CHILD | WS_VISIBLE,
            rc_right.left + sc(14),
            rc_right.top + sc(14),
            (rc_right.right - rc_right.left) - sc(126),
            sc(24),
            hwnd,
            ID_META,
            instance,
        );
        SendMessageW(hwnd_meta, WM_SETFONT, font_small as WPARAM, 1);

        let hwnd_pin_btn = create_window_simple(
            0, "BUTTON", "Pin",
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW,
            rc_right.right - sc(104),
            rc_right.top + sc(9),
            sc(90),
            sc(32),
            hwnd,
            ID_PIN_BTN,
            instance,
        );

        let prev_x = rc_right.left + sc(12);
        let prev_y = rc_right.top + sc(48);
        let preview_w = (rc_right.right - rc_right.left) - sc(24);
        let preview_h = (rc_right.bottom - prev_y) - sc(12);

        let hwnd_preview = create_window_simple(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
            prev_x,
            prev_y,
            preview_w,
            preview_h,
            hwnd,
            ID_PREVIEW,
            instance,
        );
        SendMessageW(hwnd_preview, WM_SETFONT, font_ui as WPARAM, 1);
        apply_dark_scrollbar(hwnd_preview);

        let hwnd_img_preview = create_window_simple(
            0, "STATIC", "",
            WS_CHILD | SS_NOTIFY,
            prev_x,
            prev_y,
            preview_w,
            preview_h,
            hwnd,
            ID_IMG_PREVIEW,
            instance,
        );

        // ── Expand view controls (initially hidden) ─────────────────────
        let rc_exp_top = RECT {
            left: sc(18),
            top: body_top,
            right: win_w - sc(18),
            bottom: body_top + sc(64),
        };
        let key_w = sc(210);
        let add_w = sc(104);
        let rc_exp_key = RECT {
            left: rc_exp_top.left + sc(12),
            top: rc_exp_top.top + sc(12),
            right: rc_exp_top.left + sc(12) + key_w,
            bottom: rc_exp_top.top + sc(52),
        };
        let pipe_x = rc_exp_key.right + sc(10);
        let val_left = pipe_x + sc(24);
        let val_right = rc_exp_top.right - add_w - sc(22);
        let rc_exp_val = RECT {
            left: val_left,
            top: rc_exp_key.top,
            right: val_right,
            bottom: rc_exp_key.bottom,
        };

        let hwnd_exp_key = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            rc_exp_key.left + sc(10),
            rc_exp_key.top + sc(7),
            (rc_exp_key.right - rc_exp_key.left) - sc(20),
            sc(26),
            hwnd,
            ID_EXP_KEY,
            instance,
        );
        SendMessageW(hwnd_exp_key, WM_SETFONT, font_ui as WPARAM, 1);
        SendMessageW(hwnd_exp_key, EM_SETCUEBANNER, 1, to_wide("Key (e.g. ;gmail)").as_ptr() as LPARAM);

        let hwnd_exp_pipe = create_window_simple(
            0, "STATIC", "|",
            WS_CHILD | SS_CENTER,
            pipe_x,
            rc_exp_key.top + sc(6),
            sc(16),
            sc(28),
            hwnd,
            ID_EXP_PIPE,
            instance,
        );
        SendMessageW(hwnd_exp_pipe, WM_SETFONT, font_bold as WPARAM, 1);

        let hwnd_exp_val = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            rc_exp_val.left + sc(10),
            rc_exp_val.top + sc(7),
            (rc_exp_val.right - rc_exp_val.left) - sc(20),
            sc(26),
            hwnd,
            ID_EXP_VAL,
            instance,
        );
        SendMessageW(hwnd_exp_val, WM_SETFONT, font_ui as WPARAM, 1);
        SendMessageW(hwnd_exp_val, EM_SETCUEBANNER, 1, to_wide("Value (e.g. example@gmail.com)").as_ptr() as LPARAM);

        let hwnd_exp_add = create_window_simple(
            0, "BUTTON", "+ Add",
            WS_CHILD | BS_OWNERDRAW,
            rc_exp_top.right - add_w - sc(12),
            rc_exp_top.top + sc(12),
            add_w,
            sc(40),
            hwnd,
            ID_EXP_ADD,
            instance,
        );

        let rc_exp_list = RECT {
            left: sc(18),
            top: rc_exp_top.bottom + sc(14),
            right: win_w - sc(18),
            bottom: body_bottom,
        };
        let hwnd_exp_list = create_window_simple(
            0,
            "LISTBOX",
            "",
            WS_CHILD | WS_VSCROLL | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
            rc_exp_list.left + sc(10),
            rc_exp_list.top + sc(10),
            (rc_exp_list.right - rc_exp_list.left) - sc(20),
            (rc_exp_list.bottom - rc_exp_list.top) - sc(20),
            hwnd,
            ID_EXP_LIST,
            instance,
        );
        SendMessageW(hwnd_exp_list, WM_SETFONT, font_ui as WPARAM, 1);
        SendMessageW(hwnd_exp_list, LB_SETITEMHEIGHT, 0, row_h as LPARAM);
        apply_dark_scrollbar(hwnd_exp_list);

        let hwnd_exp_status = create_window_simple(
            0, "STATIC", "Add ;trigger | value (;keys auto-paste, others just copy)",
            WS_CHILD,
            sc(334),
            sc(24),
            win_w - sc(354),
            sc(24),
            hwnd,
            ID_EXP_STATUS,
            instance,
        );
        SendMessageW(hwnd_exp_status, WM_SETFONT, font_small as WPARAM, 1);

        // ── Footer hint ─────────────────────────────────────────────────
        let hwnd_footer = create_window_simple(
            0,
            "STATIC",
            "Enter / DblClick: Copy (;key auto-pastes)  •  Ctrl+P: Pin  •  Right-click / Del: Delete  •  Esc: Close",
            WS_CHILD | WS_VISIBLE,
            sc(22),
            win_h - sc(30),
            win_w - sc(44),
            sc(22),
            hwnd,
            ID_FOOTER,
            instance,
        );
        SendMessageW(hwnd_footer, WM_SETFONT, font_small as WPARAM, 1);

        // ── Subclasses ──────────────────────────────────────────────────
        unsafe fn set_sub(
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
        set_sub(hwnd_search, search_proc, &ORIG_SEARCH_PROC);
        set_sub(hwnd_list, list_proc, &ORIG_LIST_PROC);
        set_sub(hwnd_exp_list, exp_list_proc, &ORIG_EXP_LIST_PROC);
        set_sub(hwnd_exp_key, exp_key_proc, &ORIG_EXP_KEY_PROC);
        set_sub(hwnd_exp_val, exp_val_proc, &ORIG_EXP_VAL_PROC);
        set_sub(hwnd_img_preview, img_preview_proc, &ORIG_IMG_PROC);

        let fmt_png = RegisterClipboardFormatW(to_wide("PNG").as_ptr());
        let fmt_gif = RegisterClipboardFormatW(to_wide("GIF").as_ptr());

        UI.with(|u| {
            u.set(Some(UiHandles {
                dpi,
                dwm_rounded,
                win_w,
                win_h,
                row_h,
                preview_w,
                preview_h,
                hwnd_main: hwnd,
                hwnd_btn_history,
                hwnd_btn_pinned,
                hwnd_btn_expand,
                hwnd_search,
                hwnd_list,
                hwnd_meta,
                hwnd_pin_btn,
                hwnd_preview,
                hwnd_img_preview,
                hwnd_footer,
                hwnd_exp_key,
                hwnd_exp_pipe,
                hwnd_exp_val,
                hwnd_exp_add,
                hwnd_exp_list,
                hwnd_exp_status,
                font_ui,
                font_bold,
                brush_bg,
                brush_panel,
                brush_input,
                brush_accent,
                brush_btn,
                pen_border,
                pen_accent,
                rc_search,
                rc_left,
                rc_right,
                rc_exp_top,
                rc_exp_key,
                rc_exp_val,
                rc_exp_list,
                fmt_png,
                fmt_gif,
            }));
        });

        STATE.with(|s| {
            *s.borrow_mut() = Some(AppState {
                store,
                rows: Vec::new(),
                expansions: Vec::new(),
                current_is_pinned: false,
                preview_frames: Vec::new(),
                preview_frame_idx: 0,
                last_restored_hashes: Vec::new(),
                prev_foreground: None,
            });
        });
        log_msg("AppState initialised");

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
        log_msg("Hotkeys registered");

        open_view(ViewMode::History, true);
        log_msg("Initial popup shown — entering message loop");

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam as i32 == VK_ESCAPE {
                hide_popup();
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        RemoveClipboardFormatListener(hwnd);
        UnregisterHotKey(hwnd, HOTKEY_HISTORY);
        UnregisterHotKey(hwnd, HOTKEY_PINNED);
        log_msg("Shutting down cleanly");
    }

    Ok(())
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
        WM_ACTIVATE => {
            let act_state = loword(wparam);
            if act_state == WA_INACTIVE {
                if !IN_MODAL.get() && IS_ACTIVATED.get() && IsWindowVisible(hwnd) != 0 {
                    let other = lparam as HWND;
                    if other != hwnd {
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
            match (id, code) {
                (ID_BTN_HISTORY, BN_CLICKED) => open_view(ViewMode::History, false),
                (ID_BTN_PINNED, BN_CLICKED) => open_view(ViewMode::Pinned, false),
                (ID_BTN_EXPAND, BN_CLICKED) => open_view(ViewMode::Expand, false),
                (ID_SEARCH, EN_CHANGE) => refresh_list(0),
                (ID_LIST, LBN_SELCHANGE) => update_preview(),
                (ID_LIST, LBN_DBLCLK) => copy_selected_and_hide(),
                (ID_PIN_BTN, BN_CLICKED) => toggle_pin_selected(),
                (ID_EXP_ADD, BN_CLICKED) => add_expansion_from_inputs(),
                (ID_EXP_LIST, LBN_DBLCLK) => trigger_selected_expansion_and_hide(),
                _ => {}
            }
            0
        }
        WM_CTLCOLORDLG => UI.get().map(|u| u.brush_bg as LRESULT).unwrap_or(0),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let Some(ui) = UI.get() else { return 0 };
            let is_muted = ctrl == ui.hwnd_footer || ctrl == ui.hwnd_meta || ctrl == ui.hwnd_exp_status;
            SetTextColor(hdc, if is_muted { col_muted() } else { col_text() });
            SetBkMode(hdc, OPAQUE);
            if ctrl == ui.hwnd_meta
                || ctrl == ui.hwnd_exp_pipe
                || ctrl == ui.hwnd_pin_btn
                || ctrl == ui.hwnd_exp_add
            {
                SetBkColor(hdc, col_panel());
                ui.brush_panel as LRESULT
            } else {
                SetBkColor(hdc, col_bg());
                ui.brush_bg as LRESULT
            }
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            let Some(ui) = UI.get() else { return 0 };
            SetTextColor(hdc, col_text());
            if ctrl == ui.hwnd_preview {
                SetBkColor(hdc, col_panel());
                ui.brush_panel as LRESULT
            } else {
                SetBkColor(hdc, col_input());
                ui.brush_input as LRESULT
            }
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let Some(ui) = UI.get() else { return 0 };
            SetTextColor(hdc, col_text());
            SetBkColor(hdc, col_panel());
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
    FillRect(hdc, &client, ui.brush_bg);

    // Subtle rounded outer accent outline when DWM isn't already drawing one
    if !ui.dwm_rounded {
        let border_rc = RECT {
            left: 1,
            top: 1,
            right: client.right - 1,
            bottom: client.bottom - 1,
        };
        let null_brush = GetStockObject(NULL_BRUSH);
        fill_round_rect(hdc, &border_rc, scale_px(20, ui.dpi), null_brush, ui.pen_accent);
    }

    let r_card = scale_px(14, ui.dpi);
    let r_input = scale_px(12, ui.dpi);

    match VIEW.get() {
        ViewMode::History | ViewMode::Pinned => {
            fill_round_rect(hdc, &ui.rc_search, r_input, ui.brush_input, ui.pen_border);
            fill_round_rect(hdc, &ui.rc_left, r_card, ui.brush_panel, ui.pen_border);
            fill_round_rect(hdc, &ui.rc_right, r_card, ui.brush_panel, ui.pen_border);
        }
        ViewMode::Expand => {
            fill_round_rect(hdc, &ui.rc_exp_top, r_card, ui.brush_panel, ui.pen_border);
            fill_round_rect(hdc, &ui.rc_exp_key, r_input, ui.brush_input, ui.pen_border);
            fill_round_rect(hdc, &ui.rc_exp_val, r_input, ui.brush_input, ui.pen_border);
            fill_round_rect(hdc, &ui.rc_exp_list, r_card, ui.brush_panel, ui.pen_border);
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
    }
}

unsafe fn draw_owner_button(dis: &DRAWITEMSTRUCT, ui: &UiHandles) {
    let hdc = dis.hDC;
    let id = dis.CtlID as usize;
    let mode = VIEW.get();

    let (label, is_active, outer_brush) = match id {
        ID_BTN_HISTORY => ("History", mode == ViewMode::History, ui.brush_bg),
        ID_BTN_PINNED => ("Pinned", mode == ViewMode::Pinned, ui.brush_bg),
        ID_BTN_EXPAND => ("Expand", mode == ViewMode::Expand, ui.brush_bg),
        ID_EXP_ADD => ("+ Add", true, ui.brush_panel),
        ID_PIN_BTN => {
            let pinned = STATE
                .with(|s| s.try_borrow().ok().and_then(|g| g.as_ref().map(|st| st.current_is_pinned)))
                .unwrap_or(false);
            (if pinned { "Pinned" } else { "Pin" }, pinned, ui.brush_panel)
        }
        _ => ("", false, ui.brush_bg),
    };

    FillRect(hdc, &dis.rcItem, outer_brush);

    let r = scale_px(12, ui.dpi);
    let fill = if is_active { ui.brush_accent } else { ui.brush_btn };
    let pen = if is_active { ui.pen_accent } else { ui.pen_border };
    fill_round_rect(hdc, &dis.rcItem, r, fill, pen);

    let old_font = SelectObject(hdc, ui.font_bold);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, if is_active { col_dark_fg() } else { col_text() });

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

    if selected {
        fill_round_rect(hdc, &pill, scale_px(10, ui.dpi), ui.brush_accent, ui.pen_accent);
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
        col_dark_fg()
    } else if is_pinned || is_media {
        col_gold()
    } else {
        col_text()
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

            let box_w = (rc.right - rc.left).max(1) as f64;
            let box_h = (rc.bottom - rc.top).max(1) as f64;
            let scale = (box_w / frame.width as f64)
                .min(box_h / frame.height as f64)
                .min(1.0);
            let dst_w = ((frame.width as f64) * scale).round().max(1.0) as i32;
            let dst_h = ((frame.height as f64) * scale).round().max(1.0) as i32;
            let dst_x = rc.left + ((rc.right - rc.left) - dst_w) / 2;
            let dst_y = rc.top + ((rc.bottom - rc.top) - dst_h) / 2;

            // Fill only outer margins around the image so animated GIF frames don't flicker.
            if let Some(ui) = UI.get() {
                if dst_y > rc.top {
                    let top_r = RECT { left: rc.left, top: rc.top, right: rc.right, bottom: dst_y };
                    FillRect(hdc, &top_r, ui.brush_panel);
                }
                if dst_y + dst_h < rc.bottom {
                    let bot_r = RECT { left: rc.left, top: dst_y + dst_h, right: rc.right, bottom: rc.bottom };
                    FillRect(hdc, &bot_r, ui.brush_panel);
                }
                if dst_x > rc.left {
                    let left_r = RECT { left: rc.left, top: dst_y, right: dst_x, bottom: dst_y + dst_h };
                    FillRect(hdc, &left_r, ui.brush_panel);
                }
                if dst_x + dst_w < rc.right {
                    let right_r = RECT { left: dst_x + dst_w, top: dst_y, right: rc.right, bottom: dst_y + dst_h };
                    FillRect(hdc, &right_r, ui.brush_panel);
                }
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as DWORD,
                    biWidth: frame.width as LONG,
                    biHeight: -(frame.height as LONG), // top-down BGRA
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: 0, // BI_RGB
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
            drew_frame = true;
        });

        if !drew_frame {
            if let Some(ui) = UI.get() {
                FillRect(hdc, &rc, ui.brush_panel);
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
    if IsWindowVisible(hwnd_main) == 0 || VIEW.get() == ViewMode::Expand {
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

unsafe fn handle_exp_input(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM, orig: Option<WNDPROC>) -> LRESULT {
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
        copy_selected_and_hide();
        return true;
    }
    if vk == VK_DOWN {
        move_selection(1);
        return true;
    }
    if vk == VK_UP {
        move_selection(-1);
        return true;
    }
    if vk == VK_DELETE {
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
unsafe fn on_clipboard_update(hwnd: HWND) {
    let Some(ui) = UI.get() else { return };
    let Some(captured) = read_clipboard_content(hwnd, ui.fmt_png, ui.fmt_gif) else {
        return;
    };

    enum Prepared {
        Text(String),
        Blob { mime: String, bytes: Vec<u8> },
    }

    let prepared = match captured {
        ClipboardContent::Text(t) => Prepared::Text(t),
        ClipboardContent::Blob { mime, bytes } => Prepared::Blob { mime, bytes },
        ClipboardContent::Dib(dib) => match dib_to_png(&dib) {
            Some(png) => Prepared::Blob {
                mime: "image/png".to_string(),
                bytes: png,
            },
            None => return,
        },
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

        match prepared {
            Prepared::Text(text) => {
                let mime = "text/plain;charset=utf-8";
                let hash = compute_hash(mime, text.as_bytes());
                if st.last_restored_hashes.iter().any(|(h, _)| h == &hash) {
                    return;
                }
                if st.store.config().ignore_sensitive && sensitive::looks_sensitive_text(&text) {
                    return;
                }
                if !text.trim().is_empty() {
                    if st.store.insert_text(&text, mime, None).is_ok() {
                        refresh_needed = true;
                    }
                }
            }
            Prepared::Blob { mime, bytes } => {
                let hash = compute_hash(&mime, &bytes);
                if st.last_restored_hashes.iter().any(|(h, _)| h == &hash) {
                    return;
                }
                if st.store.insert_blob(&bytes, &mime, None).is_ok() {
                    refresh_needed = true;
                }
            }
        }
    });

    if refresh_needed && IsWindowVisible(ui.hwnd_main) != 0 && VIEW.get() != ViewMode::Expand {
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
    let Some(ui) = UI.get() else { return };

    // Capture foreground window before stealing focus so auto-paste restores it.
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

        // Re-center on active cursor monitor before showing
        if !is_startup {
            let (cx, cy) = centered_origin(ui.win_w, ui.win_h);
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

    let show_hist = if mode == ViewMode::Expand { SW_HIDE } else { SW_SHOW };
    let show_exp = if mode == ViewMode::Expand { SW_SHOW } else { SW_HIDE };

    ShowWindow(ui.hwnd_search, show_hist);
    ShowWindow(ui.hwnd_list, show_hist);
    ShowWindow(ui.hwnd_meta, show_hist);
    ShowWindow(ui.hwnd_pin_btn, show_hist);
    if mode == ViewMode::Expand {
        ShowWindow(ui.hwnd_preview, SW_HIDE);
        ShowWindow(ui.hwnd_img_preview, SW_HIDE);
    }

    ShowWindow(ui.hwnd_exp_key, show_exp);
    ShowWindow(ui.hwnd_exp_pipe, show_exp);
    ShowWindow(ui.hwnd_exp_val, show_exp);
    ShowWindow(ui.hwnd_exp_add, show_exp);
    ShowWindow(ui.hwnd_exp_list, show_exp);
    ShowWindow(ui.hwnd_exp_status, show_exp);

    if mode == ViewMode::Expand {
        SetWindowTextW(
            ui.hwnd_footer,
            to_wide("Enter / DblClick: Copy (;key auto-pastes)  •  Right-click / Del: Remove  •  Esc / Click outside: Close").as_ptr(),
        );
        SetWindowTextW(ui.hwnd_exp_key, to_wide("").as_ptr());
        SetWindowTextW(ui.hwnd_exp_val, to_wide("").as_ptr());
        refresh_expand_list(0);
    } else {
        SetWindowTextW(
            ui.hwnd_footer,
            to_wide("Enter / DblClick: Copy (;key auto-pastes)  •  Ctrl+P: Pin  •  Right-click / Del: Delete  •  Esc: Close").as_ptr(),
        );
        SetWindowTextW(ui.hwnd_search, to_wide("").as_ptr());
        refresh_list(0);
    }

    InvalidateRect(ui.hwnd_main, null_ptr(), 1);
    InvalidateRect(ui.hwnd_btn_history, null_ptr(), 1);
    InvalidateRect(ui.hwnd_btn_pinned, null_ptr(), 1);
    InvalidateRect(ui.hwnd_btn_expand, null_ptr(), 1);

    ShowWindow(ui.hwnd_main, SW_SHOW);
    SetForegroundWindow(ui.hwnd_main);
    if mode == ViewMode::Expand {
        SetFocus(ui.hwnd_exp_key);
    } else {
        SetFocus(ui.hwnd_search);
    }
}

unsafe fn hide_popup() {
    IS_ACTIVATED.set(false);
    if let Some(ui) = UI.get() {
        KillTimer(ui.hwnd_main, TIMER_GIF_FRAME);
        ShowWindow(ui.hwnd_main, SW_HIDE);
    }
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
    if VIEW.get() == ViewMode::Expand {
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
        let mut rows: Vec<ListRow> = Vec::new();

        // Inline `;trigger` lookup just like Linux proclip-ui
        let q_trim = query.trim();
        if q_trim.starts_with(';') {
            let q_lower = q_trim.to_ascii_lowercase();
            if let Ok(exps) = st.store.list_expansions(true) {
                for exp in exps {
                    if exp.trigger.to_ascii_lowercase().starts_with(&q_lower) {
                        rows.push(ListRow::Expansion(exp));
                    }
                }
            }
        }

        let filter = ListFilter {
            pinned: if permanent_only { Some(true) } else { None },
            kind: None,
            limit: 100,
            offset: 0,
        };
        let entries = if q_trim.is_empty() {
            st.store.list(&filter).unwrap_or_default()
        } else {
            st.store.search(q_trim, &filter).unwrap_or_default()
        };
        for e in entries {
            rows.push(ListRow::Entry(e));
        }

        let lines: Vec<Vec<u16>> = rows.iter().map(|r| to_wide(&r.display_text())).collect();
        st.rows = rows;
        Some(lines)
    });

    let Some(lines) = display else { return };

    SendMessageW(ui.hwnd_list, LB_RESETCONTENT, 0, 0);
    for line in &lines {
        SendMessageW(ui.hwnd_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
    }
    if !lines.is_empty() {
        let target = preserve_idx.clamp(0, (lines.len() as i32) - 1);
        SendMessageW(ui.hwnd_list, LB_SETCURSEL, target as WPARAM, 0);
    }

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
    let idx = SendMessageW(ui.hwnd_list, LB_GETCURSEL, 0, 0) as i32;

    enum PreviewInfo {
        Empty,
        Text { meta: String, text: String },
        Media { meta: String, mime: String, blob_path: String },
    }

    let info = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => return None,
        };
        let st = guard.as_mut()?;
        st.preview_frames.clear();
        st.preview_frame_idx = 0;

        if idx < 0 || (idx as usize) >= st.rows.len() {
            st.current_is_pinned = false;
            return Some(PreviewInfo::Empty);
        }

        match st.rows[idx as usize].clone() {
            ListRow::Expansion(exp) => {
                st.current_is_pinned = true;
                let auto = if exp.trigger.trim_start().starts_with(';') || st.store.config().auto_paste {
                    "Auto-Paste"
                } else {
                    "Copy"
                };
                Some(PreviewInfo::Text {
                    meta: format!("Expansion {}  •  {auto}", exp.trigger),
                    text: exp.replacement.replace("\r\n", "\n").replace('\n', "\r\n"),
                })
            }
            ListRow::Entry(summary) => {
                st.current_is_pinned = summary.is_pinned;
                let auto = if st.store.config().auto_paste { "Auto-Paste: On" } else { "Copy" };
                let meta = format!("{}  •  {} B  •  {auto}", summary.mime_type, summary.byte_size);
                if matches!(summary.kind, EntryKind::Image | EntryKind::Gif) {
                    if let Ok(full) = st.store.get_entry(summary.id) {
                        if let Some(blob_path) = full.blob_path {
                            return Some(PreviewInfo::Media {
                                meta,
                                mime: full.mime_type,
                                blob_path,
                            });
                        }
                    }
                }
                let text = st
                    .store
                    .get_entry(summary.id)
                    .ok()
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
        PreviewInfo::Media { meta, mime, blob_path } => {
            SetWindowTextW(ui.hwnd_meta, to_wide(&meta).as_ptr());
            let decoded = std::fs::read(&blob_path)
                .ok()
                .and_then(|bytes| {
                    decode_preview_frames(
                        &bytes,
                        &mime,
                        ui.preview_w.max(64) as u32,
                        ui.preview_h.max(64) as u32,
                    )
                });
            if let Some(frames) = decoded {
                let first_delay = if frames.len() > 1 {
                    Some(frames[0].delay_ms.max(20))
                } else {
                    None
                };
                let _ = STATE.with(|s| {
                    if let Ok(mut guard) = s.try_borrow_mut() {
                        if let Some(ref mut st) = *guard {
                            st.preview_frames = frames;
                            st.preview_frame_idx = 0;
                        }
                    }
                });
                ShowWindow(ui.hwnd_preview, SW_HIDE);
                ShowWindow(ui.hwnd_img_preview, SW_SHOW);
                InvalidateRect(ui.hwnd_img_preview, null_ptr(), 1);
                if let Some(delay) = first_delay {
                    SetTimer(ui.hwnd_main, TIMER_GIF_FRAME, delay, None);
                }
            } else {
                ShowWindow(ui.hwnd_img_preview, SW_HIDE);
                ShowWindow(ui.hwnd_preview, SW_SHOW);
                SetWindowTextW(ui.hwnd_preview, to_wide("[Image preview unavailable]").as_ptr());
            }
        }
    }

    InvalidateRect(ui.hwnd_pin_btn, null_ptr(), 1);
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
        if let Some(ListRow::Entry(entry)) = st.rows.get(idx as usize) {
            if entry.is_pinned {
                let _ = st.store.unpin(entry.id);
            } else {
                let _ = st.store.pin(entry.id);
            }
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
        match st.rows.get(idx as usize) {
            Some(ListRow::Entry(entry)) => {
                let _ = st.store.delete(entry.id);
                true
            }
            Some(ListRow::Expansion(exp)) => {
                let _ = st.store.remove_expansion(&exp.trigger);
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
        st.expansions = st.store.list_expansions(false).unwrap_or_default();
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
    SendMessageW(ui.hwnd_exp_list, LB_RESETCONTENT, 0, 0);
    for line in &lines {
        SendMessageW(ui.hwnd_exp_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
    }
    if !lines.is_empty() {
        let target = preserve_idx.clamp(0, (lines.len() as i32) - 1);
        SendMessageW(ui.hwnd_exp_list, LB_SETCURSEL, target as WPARAM, 0);
    }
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
        st.store.add_expansion(key_t, &val).is_ok()
    });

    if ok {
        SetWindowTextW(ui.hwnd_exp_key, to_wide("").as_ptr());
        SetWindowTextW(ui.hwnd_exp_val, to_wide("").as_ptr());
        SetWindowTextW(
            ui.hwnd_exp_status,
            to_wide(&format!("Saved '{key_t}' — select & Enter/DblClick to use")).as_ptr(),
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
        let trig = st.expansions.get(idx as usize)?.trigger.clone();
        if st.store.remove_expansion(&trig).is_ok() {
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
        let exp = st.expansions.get(idx as usize)?.clone();
        let text = exp.replacement;
        // Auto-paste only when trigger starts with ';' (or auto_paste is globally enabled).
        let auto_paste = exp.trigger.trim_start().starts_with(';') || st.store.config().auto_paste;
        let delay = st.store.config().paste_delay_ms;
        let prev = st.prev_foreground;
        let hash = compute_hash("text/plain;charset=utf-8", text.as_bytes());
        st.last_restored_hashes.push((hash, Instant::now()));
        Some((text, auto_paste, delay, prev))
    });

    if let Some((text, auto_paste, delay, prev)) = payload {
        hide_popup();
        restore_foreground(prev);
        write_clipboard_text(ui.hwnd_main, &text);
        if auto_paste {
            std::thread::sleep(Duration::from_millis(delay.max(60)));
            send_ctrl_v();
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Copy + Auto-Paste (Text, Expansions, PNG, Animated GIF)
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
            auto_paste: bool,
            delay_ms: u64,
            prev: Option<HWND>,
        },
    }

    let payload: Option<CopyPayload> = STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            log_msg("WARNING: STATE already borrowed in copy_selected_and_hide");
            return None;
        };
        let st = guard.as_mut()?;
        let row = st.rows.get(idx as usize)?.clone();
        let auto_paste = st.store.config().auto_paste;
        let delay_ms = st.store.config().paste_delay_ms;
        let prev = st.prev_foreground;
        let now = Instant::now();

        match row {
            ListRow::Expansion(exp) => {
                let h = compute_hash("text/plain;charset=utf-8", exp.replacement.as_bytes());
                st.last_restored_hashes.push((h, now));
                // Auto-paste only when trigger starts with ';' (or global auto_paste is enabled).
                let exp_paste = exp.trigger.trim_start().starts_with(';') || auto_paste;
                Some(CopyPayload::Text {
                    text: exp.replacement,
                    auto_paste: exp_paste,
                    delay_ms,
                    prev,
                })
            }
            ListRow::Entry(summary) => {
                let entry = st.store.get_entry(summary.id).ok()?;
                st.last_restored_hashes.push((entry.content_hash.clone(), now));
                if matches!(entry.kind, EntryKind::Image | EntryKind::Gif) {
                    if let Some(ref bp) = entry.blob_path {
                        if let Ok(bytes) = std::fs::read(bp) {
                            return Some(CopyPayload::Media {
                                mime: entry.mime_type,
                                blob_path: bp.clone(),
                                bytes,
                                auto_paste,
                                delay_ms,
                                prev,
                            });
                        }
                    }
                }
                let text = entry.text_content.unwrap_or(entry.preview);
                let h_txt = compute_hash("text/plain;charset=utf-8", text.as_bytes());
                st.last_restored_hashes.push((h_txt, now));
                Some(CopyPayload::Text {
                    text,
                    auto_paste,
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
            restore_foreground(prev);
            write_clipboard_text(ui.hwnd_main, &text);
            if auto_paste {
                std::thread::sleep(Duration::from_millis(delay_ms.max(60)));
                send_ctrl_v();
            }
        }
        CopyPayload::Media { mime, blob_path, bytes, auto_paste, delay_ms, prev } => {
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
            restore_foreground(prev);
            write_clipboard_image(
                ui.hwnd_main,
                &mime,
                &bytes,
                Some(&blob_path),
                dib.as_deref(),
                ui.fmt_png,
                ui.fmt_gif,
            );
            if auto_paste {
                std::thread::sleep(Duration::from_millis(delay_ms.max(80)));
                send_ctrl_v();
            }
        }
    }
}
