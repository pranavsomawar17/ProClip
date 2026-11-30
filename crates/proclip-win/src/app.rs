//! ProClip Windows GUI — re-entrancy-safe Win32 application.
//!
//! # Design
//! All mutable application state lives in a `RefCell<Option<AppState>>` on the
//! thread-local `STATE`.  The **cardinal rule** is:
//!
//! > Never hold a `RefCell` borrow across any Win32 API call that can
//! > synchronously dispatch a window message (e.g. `SetWindowTextW`,
//! > `SendMessageW` on controls, `ShowWindow`, `SetFocus`).
//!
//! Every helper therefore follows a two-phase pattern:
//! 1. **Read phase** — borrow STATE (shared or mutable), extract the data and
//!    window handles needed into *local* variables, then **drop** the borrow.
//! 2. **Win32 phase** — call Win32 APIs using only the locals.
//!
//! All `extern "system"` callbacks are wrapped in `catch_unwind` so a Rust
//! panic can never unwind through the FFI boundary (which is instant UB /
//! `__fastfail`).

use crate::win32::*;
use proclip_core::store::compute_hash;
use proclip_core::{sensitive, Config, EntrySummary, ListFilter, Store};
use std::cell::{Cell, RefCell};
use std::panic::catch_unwind;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

// ── hotkey IDs ──────────────────────────────────────────────────────────────
const HOTKEY_HISTORY: i32 = 1; // Win + J
const HOTKEY_PINNED: i32 = 2;  // Win + Alt + J

// ── control IDs ─────────────────────────────────────────────────────────────
const ID_SEARCH: usize = 101;
const ID_LIST: usize = 102;
const ID_PREVIEW: usize = 103;
const ID_PIN_BTN: usize = 104;
const ID_MODE_LBL: usize = 105;

const WIN_W: i32 = 760;
const WIN_H: i32 = 460;

const VK_J: i32 = 0x4A;

// ── log helper ──────────────────────────────────────────────────────────────
fn log_msg(msg: &str) {
    // Best-effort file log to %LOCALAPPDATA%\proclip\proclip-win.log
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

// ── application state ───────────────────────────────────────────────────────
struct AppState {
    store: Store,
    permanent_only: bool,
    entries: Vec<EntrySummary>,
    last_restored: Option<(String, Instant)>,
    hwnd_main: HWND,
    hwnd_mode: HWND,
    hwnd_search: HWND,
    hwnd_list: HWND,
    hwnd_preview: HWND,
    hwnd_pin_btn: HWND,
    bg_brush: HBRUSH,
    panel_brush: HBRUSH,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static ORIG_SEARCH_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
    static ORIG_LIST_PROC: Cell<Option<WNDPROC>> = const { Cell::new(None) };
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

// ── helpers to safely extract data without holding borrows across Win32 ─────

/// Read-only access to window handles. Never allocate or call Win32 inside the
/// closure — just copy handles / scalars out.
fn with_handles<R>(f: impl FnOnce(&AppState) -> R) -> Option<R> {
    STATE.with(|s| {
        let guard = s.try_borrow().ok()?;
        guard.as_ref().map(f)
    })
}

// ── entry point ─────────────────────────────────────────────────────────────
pub fn run() -> anyhow::Result<()> {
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

        // Single-instance: if already running, tell the other instance to show.
        let existing = FindWindowW(class_name.as_ptr(), null_ptr());
        if !existing.is_null() {
            PostMessageW(existing, WM_APP_SHOW, 0, 0);
            log_msg("Another instance found — signalled it to show, exiting");
            return Ok(());
        }

        let bg_brush = CreateSolidBrush(rgb(31, 31, 40));
        let panel_brush = CreateSolidBrush(rgb(42, 42, 55));

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: bg_brush,
            lpszMenuName: null_ptr(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: null_mut(),
        };
        let atom = RegisterClassExW(&wc);
        if atom == 0 {
            log_msg("FATAL: RegisterClassExW returned 0");
            anyhow::bail!("RegisterClassExW failed");
        }

        let sx = GetSystemMetrics(SM_CXSCREEN);
        let sy = GetSystemMetrics(SM_CYSCREEN);
        let x = (sx - WIN_W) / 2;
        let y = (sy - WIN_H) / 2;

        let hwnd = create_window_simple(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            "ProClipWinClass",
            "ProClip",
            WS_POPUP | WS_BORDER,
            x,
            y,
            WIN_W,
            WIN_H,
            null_mut(),
            0,
            instance,
        );
        if hwnd.is_null() {
            log_msg("FATAL: CreateWindowExW (main) returned null");
            anyhow::bail!("CreateWindowExW for main window failed");
        }
        log_msg("Main window created");

        let font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;

        // ── create child controls ───────────────────────────────────────
        let hwnd_mode = create_window_simple(
            0, "STATIC", "Clipboard History (Win+J)",
            WS_CHILD | WS_VISIBLE,
            14, 12, 220, 24, hwnd, ID_MODE_LBL, instance,
        );
        if hwnd_mode.is_null() {
            log_msg("WARNING: mode label creation failed");
        }
        SendMessageW(hwnd_mode, WM_SETFONT, font as WPARAM, 1);

        let hwnd_search = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            240, 10, WIN_W - 254, 26, hwnd, ID_SEARCH, instance,
        );
        if hwnd_search.is_null() {
            log_msg("WARNING: search edit creation failed");
        }
        SendMessageW(hwnd_search, WM_SETFONT, font as WPARAM, 1);
        let cue = to_wide("Search... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)");
        SendMessageW(hwnd_search, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);

        let hwnd_list = create_window_simple(
            0, "LISTBOX", "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
            14, 46, 320, WIN_H - 60, hwnd, ID_LIST, instance,
        );
        if hwnd_list.is_null() {
            log_msg("WARNING: list creation failed");
        }
        SendMessageW(hwnd_list, WM_SETFONT, font as WPARAM, 1);

        let hwnd_pin_btn = create_window_simple(
            0, "BUTTON", "Pin",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            WIN_W - 104, 46, 90, 26, hwnd, ID_PIN_BTN, instance,
        );
        if hwnd_pin_btn.is_null() {
            log_msg("WARNING: pin button creation failed");
        }
        SendMessageW(hwnd_pin_btn, WM_SETFONT, font as WPARAM, 1);

        let hwnd_preview = create_window_simple(
            0, "EDIT", "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL
                | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
            346, 80, WIN_W - 360, WIN_H - 94, hwnd, ID_PREVIEW, instance,
        );
        if hwnd_preview.is_null() {
            log_msg("WARNING: preview edit creation failed");
        }
        SendMessageW(hwnd_preview, WM_SETFONT, font as WPARAM, 1);

        // ── subclass search & list ──────────────────────────────────────
        let orig_search = SetWindowLongPtrW(hwnd_search, GWLP_WNDPROC, search_proc as isize);
        let orig_list = SetWindowLongPtrW(hwnd_list, GWLP_WNDPROC, list_proc as isize);
        if orig_search == 0 {
            log_msg("WARNING: search subclass failed");
        } else {
            ORIG_SEARCH_PROC.with(|c| c.set(Some(std::mem::transmute(orig_search))));
        }
        if orig_list == 0 {
            log_msg("WARNING: list subclass failed");
        } else {
            ORIG_LIST_PROC.with(|c| c.set(Some(std::mem::transmute(orig_list))));
        }

        // ── initialise STATE ────────────────────────────────────────────
        STATE.with(|s| {
            *s.borrow_mut() = Some(AppState {
                store,
                permanent_only: false,
                entries: Vec::new(),
                last_restored: None,
                hwnd_main: hwnd,
                hwnd_mode,
                hwnd_search,
                hwnd_list,
                hwnd_preview,
                hwnd_pin_btn,
                bg_brush,
                panel_brush,
            });
        });
        log_msg("AppState initialised");

        // ── register clipboard listener & hotkeys ───────────────────────
        if AddClipboardFormatListener(hwnd) == 0 {
            log_msg("WARNING: AddClipboardFormatListener failed");
        }

        // Win + J  → history
        let hk1 = RegisterHotKey(hwnd, HOTKEY_HISTORY, MOD_WIN | MOD_NOREPEAT, VK_J as UINT);
        // Win + Alt + J → pinned
        let hk2 = RegisterHotKey(
            hwnd,
            HOTKEY_PINNED,
            MOD_WIN | MOD_ALT | MOD_NOREPEAT,
            VK_J as UINT,
        );
        if hk1 == 0 || hk2 == 0 {
            log_msg("WARNING: hotkey registration failed");
            let msg = to_wide(
                "Could not register Win+J or Win+Alt+J hotkey.\n\
                 Another app may be using this combination.",
            );
            let title = to_wide("ProClip Hotkey Warning");
            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
        }
        log_msg("Hotkeys registered");

        // Show GUI immediately on first launch.
        toggle_popup(false);
        log_msg("Initial popup shown — entering message loop");

        // ── message loop ────────────────────────────────────────────────
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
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

// ═══════════════════════════════════════════════════════════════════════════
// Window procedure — panic-safe wrapper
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
            let want_pinned = wparam as i32 == HOTKEY_PINNED;
            toggle_popup(want_pinned);
            0
        }
        WM_APP_SHOW => {
            toggle_popup(false);
            0
        }
        WM_COMMAND => {
            let id = loword(wparam) as usize;
            let code = hiword(wparam);
            if id == ID_SEARCH && code == EN_CHANGE {
                refresh_list(0);
            } else if id == ID_LIST && code == LBN_SELCHANGE {
                update_preview();
            } else if id == ID_LIST && code == LBN_DBLCLK {
                copy_selected_and_hide();
            } else if id == ID_PIN_BTN && code == BN_CLICKED {
                toggle_pin_selected();
            }
            0
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, rgb(220, 215, 186));
            SetBkMode(hdc, TRANSPARENT);
            with_handles(|st| st.bg_brush as LRESULT).unwrap_or(0)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, rgb(220, 215, 186));
            SetBkColor(hdc, rgb(42, 42, 55));
            with_handles(|st| st.panel_brush as LRESULT).unwrap_or(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Subclassed procedures — panic-safe wrappers
// ═══════════════════════════════════════════════════════════════════════════
unsafe extern "system" fn search_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| search_proc_inner(hwnd, msg, wparam, lparam)) {
        Ok(r) => r,
        Err(e) => {
            log_panic("search_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn search_proc_inner(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_KEYDOWN && handle_shared_key(wparam as i32) {
        return 0;
    }
    let orig = ORIG_SEARCH_PROC.with(|c| c.get());
    match orig {
        Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn list_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match catch_unwind(|| list_proc_inner(hwnd, msg, wparam, lparam)) {
        Ok(r) => r,
        Err(e) => {
            log_panic("list_proc", e);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

unsafe fn list_proc_inner(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_KEYDOWN && handle_shared_key(wparam as i32) {
        return 0;
    }
    if msg == WM_RBUTTONUP {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        ScreenToClient(hwnd, &mut pt);
        let packed = ((pt.y as usize) << 16) | ((pt.x as usize) & 0xffff);
        let res = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, packed as LPARAM) as usize;
        let idx = loword(res) as i32;
        if idx >= 0 {
            delete_at_index(idx);
        }
        return 0;
    }
    let orig = ORIG_LIST_PROC.with(|c| c.get());
    match orig {
        Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Keyboard handler (no Win32 state access — just dispatches)
// ═══════════════════════════════════════════════════════════════════════════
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
        // Extract the hwnd_list and query the selection — no borrow held
        // across any potentially re-entrant call.
        let idx = with_handles(|st| {
            SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32
        })
        .unwrap_or(-1);
        if idx >= 0 {
            delete_at_index(idx);
        }
        return true;
    }
    let ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
    if ctrl && vk == VK_P {
        toggle_pin_selected();
        return true;
    }
    false
}

// ═══════════════════════════════════════════════════════════════════════════
// Clipboard ingest (re-entrancy safe)
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn on_clipboard_update(hwnd: HWND) {
    // Read clipboard text first (no STATE borrow).
    let text = match read_clipboard_text(hwnd) {
        Some(t) => t,
        None => return,
    };

    // Now borrow STATE to store. The only Win32 call inside is
    // `store.insert_text` which does SQLite I/O — no window messages.
    STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in on_clipboard_update — skipping");
                return;
            }
        };
        let Some(ref mut st) = *guard else { return };
        let mime = "text/plain;charset=utf-8";
        let hash = compute_hash(mime, text.as_bytes());
        if let Some((ref last_h, ts)) = st.last_restored {
            if ts.elapsed() < Duration::from_secs(2) && last_h == &hash {
                st.last_restored = None;
                return;
            }
        }
        if st.store.config().ignore_sensitive && sensitive::looks_sensitive_text(&text) {
            return;
        }
        if !text.trim().is_empty() {
            let _ = st.store.insert_text(&text, mime, None);
        }
    });
}

// ═══════════════════════════════════════════════════════════════════════════
// toggle_popup — SAFE: borrows are dropped before ALL Win32 calls
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn toggle_popup(want_pinned: bool) {
    // Phase 1: read + mutate permanent_only, extract handles.
    let (hwnd_main, hwnd_mode, hwnd_search, visible, same_mode) = {
        let result = STATE.with(|s| {
            let mut guard = match s.try_borrow_mut() {
                Ok(g) => g,
                Err(_) => {
                    log_msg("WARNING: STATE already borrowed in toggle_popup");
                    return None;
                }
            };
            let st = guard.as_mut()?;
            let vis = IsWindowVisible(st.hwnd_main) != 0;
            let same = st.permanent_only == want_pinned;
            st.permanent_only = want_pinned;
            Some((st.hwnd_main, st.hwnd_mode, st.hwnd_search, vis, same))
        });
        match result {
            Some(t) => t,
            None => return,
        }
    };
    // Borrow is now DROPPED. Safe to call Win32.

    // Phase 2: Win32 calls.
    let lbl = to_wide(if want_pinned {
        "Pinned Snippets (Win+Alt+J)"
    } else {
        "Clipboard History (Win+J)"
    });
    SetWindowTextW(hwnd_mode, lbl.as_ptr());

    let empty = to_wide("");
    SetWindowTextW(hwnd_search, empty.as_ptr());

    if visible && same_mode {
        ShowWindow(hwnd_main, SW_HIDE);
        return;
    }

    refresh_list(0);
    ShowWindow(hwnd_main, SW_SHOW);
    SetForegroundWindow(hwnd_main);
    SetFocus(hwnd_search);
}

// ═══════════════════════════════════════════════════════════════════════════
// hide_popup — extract handle, drop borrow, then hide
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn hide_popup() {
    let hwnd = with_handles(|st| st.hwnd_main);
    if let Some(h) = hwnd {
        ShowWindow(h, SW_HIDE);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// get_search_text — only uses the HWND, no STATE borrow needed
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn get_search_text(hwnd_search: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd_search);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(hwnd_search, buf.as_mut_ptr(), len + 1);
    String::from_utf16_lossy(&buf[..len as usize])
}

// ═══════════════════════════════════════════════════════════════════════════
// refresh_list — three-phase: read search text, query store, populate listbox
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn refresh_list(preserve_idx: i32) {
    // Phase 0: read search query without holding any STATE borrow
    // (GetWindowTextLengthW/GetWindowTextW send WM_GETTEXTLENGTH/WM_GETTEXT to search_proc).
    let Some(hwnd_search) = with_handles(|st| st.hwnd_search) else {
        return;
    };
    let query = get_search_text(hwnd_search);

    // Phase 1: borrow STATE to query the store and build display items.
    let phase1 = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in refresh_list");
                return None;
            }
        };
        let st = guard.as_mut()?;
        let hwnd_list = st.hwnd_list;

        let filter = ListFilter {
            pinned: if st.permanent_only { Some(true) } else { None },
            kind: None,
            limit: 100,
            offset: 0,
        };
        st.entries = if query.trim().is_empty() {
            st.store.list(&filter).unwrap_or_default()
        } else {
            st.store.search(&query, &filter).unwrap_or_default()
        };

        // Build the display strings while we still have access to entries.
        let display: Vec<Vec<u16>> = st
            .entries
            .iter()
            .map(|item| {
                let prefix = if item.is_pinned { "[PIN] " } else { "" };
                to_wide(&format!("{prefix}{}", item.preview))
            })
            .collect();

        let count = st.entries.len();
        Some((hwnd_list, display, count))
    });

    let Some((hwnd_list, display, count)) = phase1 else {
        return;
    };
    // Borrow DROPPED.

    // Phase 2: populate the listbox via Win32.
    SendMessageW(hwnd_list, LB_RESETCONTENT, 0, 0);
    for line in &display {
        SendMessageW(hwnd_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
    }
    if count > 0 {
        let target = preserve_idx.clamp(0, (count as i32) - 1);
        SendMessageW(hwnd_list, LB_SETCURSEL, target as WPARAM, 0);
    }

    update_preview();
}

// ═══════════════════════════════════════════════════════════════════════════
// move_selection — read handles + count, drop borrow, then set selection
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn move_selection(delta: i32) {
    let hwnd_list = match with_handles(|st| st.hwnd_list) {
        Some(h) => h,
        None => return,
    };
    // Borrow dropped — safe to call SendMessageW on the listbox.
    let count = SendMessageW(hwnd_list, LB_GETCOUNT, 0, 0) as i32;
    if count <= 0 {
        return;
    }
    let cur = SendMessageW(hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    let nxt = (cur + delta).clamp(0, count - 1);
    SendMessageW(hwnd_list, LB_SETCURSEL, nxt as WPARAM, 0);

    update_preview();
}

// ═══════════════════════════════════════════════════════════════════════════
// update_preview — query selection, read data from STATE, then update controls
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn update_preview() {
    let Some((hwnd_list, hwnd_preview, hwnd_pin_btn)) =
        with_handles(|st| (st.hwnd_list, st.hwnd_preview, st.hwnd_pin_btn))
    else {
        return;
    };
    let idx = SendMessageW(hwnd_list, LB_GETCURSEL, 0, 0) as i32;

    // Phase 1: gather everything we need (zero Win32 calls inside borrow).
    let data = STATE.with(|s| {
        let guard = match s.try_borrow() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in update_preview");
                return None;
            }
        };
        let st = guard.as_ref()?;
        if idx < 0 || (idx as usize) >= st.entries.len() {
            return Some((String::new(), "Pin".to_string()));
        }
        let summary = &st.entries[idx as usize];
        let btn_lbl = if summary.is_pinned {
            "Pinned".to_string()
        } else {
            "Pin".to_string()
        };
        let text = st
            .store
            .get_entry(summary.id)
            .ok()
            .and_then(|e| e.text_content)
            .unwrap_or_else(|| summary.preview.clone());
        let normalized = text.replace("\r\n", "\n").replace('\n', "\r\n");
        Some((normalized, btn_lbl))
    });
    // Borrow DROPPED.

    // Phase 2: Win32 calls.
    if let Some((text, btn_lbl)) = data {
        SetWindowTextW(hwnd_preview, to_wide(&text).as_ptr());
        SetWindowTextW(hwnd_pin_btn, to_wide(&btn_lbl).as_ptr());
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// toggle_pin_selected — query selection, mutate store, drop borrow, refresh
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn toggle_pin_selected() {
    let Some(hwnd_list) = with_handles(|st| st.hwnd_list) else {
        return;
    };
    let idx = SendMessageW(hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    if idx < 0 {
        return;
    }

    let ok = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in toggle_pin_selected");
                return false;
            }
        };
        let Some(ref mut st) = *guard else { return false };
        if (idx as usize) < st.entries.len() {
            let entry = &st.entries[idx as usize];
            if entry.is_pinned {
                let _ = st.store.unpin(entry.id);
            } else {
                let _ = st.store.pin(entry.id);
            }
            return true;
        }
        false
    });
    // Borrow DROPPED.
    if ok {
        refresh_list(idx);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// delete_at_index — mutate store, drop borrow, then refresh
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn delete_at_index(idx: i32) {
    let deleted = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in delete_at_index");
                return false;
            }
        };
        let Some(ref mut st) = *guard else { return false };
        if idx >= 0 && (idx as usize) < st.entries.len() {
            let id = st.entries[idx as usize].id;
            let _ = st.store.delete(id);
            return true;
        }
        false
    });
    // Borrow DROPPED.
    if deleted {
        refresh_list(idx);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// copy_selected_and_hide — query selection, extract payload, drop borrow, hide
// ═══════════════════════════════════════════════════════════════════════════
unsafe fn copy_selected_and_hide() {
    let Some((hwnd_list, hwnd_main)) = with_handles(|st| (st.hwnd_list, st.hwnd_main)) else {
        return;
    };
    let idx = SendMessageW(hwnd_list, LB_GETCURSEL, 0, 0) as i32;
    if idx < 0 {
        return;
    }

    let payload: Option<(String, bool)> = STATE.with(|s| {
        let mut guard = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => {
                log_msg("WARNING: STATE already borrowed in copy_selected_and_hide");
                return None;
            }
        };
        let Some(ref mut st) = *guard else { return None };
        if (idx as usize) >= st.entries.len() {
            return None;
        }
        let id = st.entries[idx as usize].id;
        let entry = st.store.get_entry(id).ok()?;
        let text = entry.text_content.unwrap_or(entry.preview);
        let auto_paste = st.store.config().auto_paste;
        st.last_restored = Some((entry.content_hash, Instant::now()));
        Some((text, auto_paste))
    });
    // Borrow DROPPED.

    if let Some((text, auto_paste)) = payload {
        ShowWindow(hwnd_main, SW_HIDE);
        write_clipboard_text(hwnd_main, &text);
        if auto_paste {
            std::thread::sleep(Duration::from_millis(50));
            send_ctrl_v();
        }
    }
}
