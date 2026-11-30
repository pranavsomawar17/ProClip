use crate::win32::*;
use proclip_core::store::compute_hash;
use proclip_core::{sensitive, Config, EntrySummary, ListFilter, Store};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

const HOTKEY_HISTORY: i32 = 1; // Win + V
const HOTKEY_PINNED: i32 = 2;  // Win + Shift + V

const ID_SEARCH: usize = 101;
const ID_LIST: usize = 102;
const ID_PREVIEW: usize = 103;
const ID_PIN_BTN: usize = 104;
const ID_MODE_LBL: usize = 105;

const WIN_W: i32 = 760;
const WIN_H: i32 = 460;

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
    orig_search_proc: Option<WNDPROC>,
    orig_list_proc: Option<WNDPROC>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn run() -> anyhow::Result<()> {
    let config = Config::load()?;
    let store = Store::open(config)?;

    unsafe {
        let instance = GetModuleHandleW(null_ptr());
        let class_name = to_wide("ProClipWinClass");

        // Single-instance check: if already running, tell it to show the GUI and exit.
        let existing = FindWindowW(class_name.as_ptr(), null_ptr());
        if !existing.is_null() {
            PostMessageW(existing, WM_APP_SHOW, 0, 0);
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
        RegisterClassExW(&wc);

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

        let font = GetStockObject(DEFAULT_GUI_FONT) as HFONT;

        let hwnd_mode = create_window_simple(
            0,
            "STATIC",
            "Clipboard History (Win+V)",
            WS_CHILD | WS_VISIBLE,
            14,
            12,
            220,
            24,
            hwnd,
            ID_MODE_LBL,
            instance,
        );
        SendMessageW(hwnd_mode, WM_SETFONT, font as WPARAM, 1);

        let hwnd_search = create_window_simple(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_LEFT | ES_AUTOHSCROLL | WS_TABSTOP,
            240,
            10,
            WIN_W - 254,
            26,
            hwnd,
            ID_SEARCH,
            instance,
        );
        SendMessageW(hwnd_search, WM_SETFONT, font as WPARAM, 1);
        let cue = to_wide("Search... (Enter = Copy, Right-click = Delete, Ctrl+P = Pin)");
        SendMessageW(hwnd_search, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);

        let hwnd_list = create_window_simple(
            0,
            "LISTBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
            14,
            46,
            320,
            WIN_H - 60,
            hwnd,
            ID_LIST,
            instance,
        );
        SendMessageW(hwnd_list, WM_SETFONT, font as WPARAM, 1);

        let hwnd_pin_btn = create_window_simple(
            0,
            "BUTTON",
            "Pin",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            WIN_W - 104,
            46,
            90,
            26,
            hwnd,
            ID_PIN_BTN,
            instance,
        );
        SendMessageW(hwnd_pin_btn, WM_SETFONT, font as WPARAM, 1);

        let hwnd_preview = create_window_simple(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY,
            346,
            80,
            WIN_W - 360,
            WIN_H - 94,
            hwnd,
            ID_PREVIEW,
            instance,
        );
        SendMessageW(hwnd_preview, WM_SETFONT, font as WPARAM, 1);

        // Subclass search edit and listbox so Enter/Up/Down/Esc/Right-click work smoothly
        let orig_search = SetWindowLongPtrW(hwnd_search, GWLP_WNDPROC, search_proc as isize);
        let orig_list = SetWindowLongPtrW(hwnd_list, GWLP_WNDPROC, list_proc as isize);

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
                orig_search_proc: Some(std::mem::transmute(orig_search)),
                orig_list_proc: Some(std::mem::transmute(orig_list)),
            });
        });

        AddClipboardFormatListener(hwnd);
        let hk1 = RegisterHotKey(hwnd, HOTKEY_HISTORY, MOD_WIN | MOD_NOREPEAT, VK_OEM_3 as UINT);
        let hk2 = RegisterHotKey(
            hwnd,
            HOTKEY_PINNED,
            MOD_WIN | MOD_SHIFT | MOD_NOREPEAT,
            VK_OEM_3 as UINT,
        );
        if hk1 == 0 || hk2 == 0 {
            let msg = to_wide("Could not register Win + ` or Win + Shift + ` hotkey (another app may be using it).");
            let title = to_wide("ProClip Hotkey Warning");
            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
        }

        // Show the GUI immediately on startup so the user sees it is active.
        toggle_popup(false);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        RemoveClipboardFormatListener(hwnd);
        UnregisterHotKey(hwnd, HOTKEY_HISTORY);
        UnregisterHotKey(hwnd, HOTKEY_PINNED);
    }

    Ok(())
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            if let Some(text) = read_clipboard_text(hwnd) {
                STATE.with(|s| {
                    if let Some(ref mut st) = *s.borrow_mut() {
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
                    }
                });
            }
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
            STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|st| st.bg_brush as LRESULT)
                    .unwrap_or(0)
            })
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, rgb(220, 215, 186));
            SetBkColor(hdc, rgb(42, 42, 55));
            STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|st| st.panel_brush as LRESULT)
                    .unwrap_or(0)
            })
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn search_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        if handle_shared_key(wparam as i32) {
            return 0;
        }
    }
    let orig = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.orig_search_proc));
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
    if msg == WM_KEYDOWN {
        if handle_shared_key(wparam as i32) {
            return 0;
        }
    } else if msg == WM_RBUTTONUP {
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
    let orig = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.orig_list_proc));
    match orig {
        Some(f) => CallWindowProcW(f, hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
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
        let idx = STATE.with(|s| {
            s.borrow()
                .as_ref()
                .map(|st| SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32)
                .unwrap_or(-1)
        });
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

unsafe fn toggle_popup(want_pinned: bool) {
    let (hwnd, visible, same_mode) = STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let st = guard.as_mut().unwrap();
        let vis = IsWindowVisible(st.hwnd_main) != 0;
        let same = st.permanent_only == want_pinned;
        st.permanent_only = want_pinned;
        let lbl = to_wide(if want_pinned {
            "Pinned Snippets (Win+Shift+`)"
        } else {
            "Clipboard History (Win+`)"
        });
        SetWindowTextW(st.hwnd_mode, lbl.as_ptr());
        let empty = to_wide("");
        SetWindowTextW(st.hwnd_search, empty.as_ptr());
        (st.hwnd_main, vis, same)
    });

    if visible && same_mode {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }

    refresh_list(0);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    STATE.with(|s| {
        if let Some(ref st) = *s.borrow() {
            SetFocus(st.hwnd_search);
        }
    });
}

unsafe fn hide_popup() {
    STATE.with(|s| {
        if let Some(ref st) = *s.borrow() {
            ShowWindow(st.hwnd_main, SW_HIDE);
        }
    });
}

unsafe fn get_search_text(hwnd_search: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd_search);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(hwnd_search, buf.as_mut_ptr(), len + 1);
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn refresh_list(preserve_idx: i32) {
    STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(ref mut st) = *guard else { return };
        let query = get_search_text(st.hwnd_search);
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

        SendMessageW(st.hwnd_list, LB_RESETCONTENT, 0, 0);
        for item in &st.entries {
            let prefix = if item.is_pinned { "[PIN] " } else { "" };
            let line = to_wide(&format!("{prefix}{}", item.preview));
            SendMessageW(st.hwnd_list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
        }
        if !st.entries.is_empty() {
            let target = preserve_idx.clamp(0, (st.entries.len() as i32) - 1);
            SendMessageW(st.hwnd_list, LB_SETCURSEL, target as WPARAM, 0);
        }
    });
    update_preview();
}

unsafe fn move_selection(delta: i32) {
    STATE.with(|s| {
        let Some(ref st) = *s.borrow() else { return };
        let count = SendMessageW(st.hwnd_list, LB_GETCOUNT, 0, 0) as i32;
        if count <= 0 {
            return;
        }
        let cur = SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
        let nxt = (cur + delta).clamp(0, count - 1);
        SendMessageW(st.hwnd_list, LB_SETCURSEL, nxt as WPARAM, 0);
    });
    update_preview();
}

unsafe fn update_preview() {
    STATE.with(|s| {
        let Some(ref st) = *s.borrow() else { return };
        let idx = SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
        if idx < 0 || (idx as usize) >= st.entries.len() {
            let empty = to_wide("");
            SetWindowTextW(st.hwnd_preview, empty.as_ptr());
            SetWindowTextW(st.hwnd_pin_btn, to_wide("Pin").as_ptr());
            return;
        }
        let summary = &st.entries[idx as usize];
        let btn_lbl = if summary.is_pinned { "Pinned" } else { "Pin" };
        SetWindowTextW(st.hwnd_pin_btn, to_wide(btn_lbl).as_ptr());

        let text = st
            .store
            .get_entry(summary.id)
            .ok()
            .and_then(|e| e.text_content)
            .unwrap_or_else(|| summary.preview.clone());
        let normalized = text.replace("\r\n", "\n").replace('\n', "\r\n");
        SetWindowTextW(st.hwnd_preview, to_wide(&normalized).as_ptr());
    });
}

unsafe fn toggle_pin_selected() {
    let idx = STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(ref mut st) = *guard else { return -1 };
        let idx = SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
        if idx >= 0 && (idx as usize) < st.entries.len() {
            let entry = &st.entries[idx as usize];
            if entry.is_pinned {
                let _ = st.store.unpin(entry.id);
            } else {
                let _ = st.store.pin(entry.id);
            }
        }
        idx
    });
    if idx >= 0 {
        refresh_list(idx);
    }
}

unsafe fn delete_at_index(idx: i32) {
    let deleted = STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(ref mut st) = *guard else { return false };
        if idx >= 0 && (idx as usize) < st.entries.len() {
            let id = st.entries[idx as usize].id;
            let _ = st.store.delete(id);
            return true;
        }
        false
    });
    if deleted {
        refresh_list(idx);
    }
}

unsafe fn copy_selected_and_hide() {
    let payload: Option<(HWND, String, String, bool)> = STATE.with(|s| {
        let mut guard = s.borrow_mut();
        let Some(ref mut st) = *guard else { return None };
        let idx = SendMessageW(st.hwnd_list, LB_GETCURSEL, 0, 0) as i32;
        if idx < 0 || (idx as usize) >= st.entries.len() {
            return None;
        }
        let id = st.entries[idx as usize].id;
        let entry = st.store.get_entry(id).ok()?;
        let text = entry.text_content.unwrap_or(entry.preview);
        let auto_paste = st.store.config().auto_paste;
        st.last_restored = Some((entry.content_hash, Instant::now()));
        Some((st.hwnd_main, text, st.store.config().paste_backend.clone(), auto_paste))
    });

    if let Some((hwnd, text, _backend, auto_paste)) = payload {
        ShowWindow(hwnd, SW_HIDE);
        write_clipboard_text(hwnd, &text);
        if auto_paste {
            std::thread::sleep(Duration::from_millis(50));
            send_ctrl_v();
        }
    }
}
