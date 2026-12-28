#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMENU = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HPEN = *mut c_void;
pub type HFONT = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HRGN = *mut c_void;
pub type HANDLE = *mut c_void;
pub type HGLOBAL = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HMONITOR = *mut c_void;
pub type HDC = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type ATOM = u16;
pub type BOOL = i32;
pub type DWORD = u32;
pub type UINT = u32;
pub type WORD = u16;
pub type LONG = i32;
pub type HRESULT = i32;

pub type WNDPROC = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT;

pub const WS_POPUP: DWORD = 0x8000_0000;
pub const WS_BORDER: DWORD = 0x0080_0000;
pub const WS_VISIBLE: DWORD = 0x1000_0000;
pub const WS_CHILD: DWORD = 0x4000_0000;
pub const WS_VSCROLL: DWORD = 0x0020_0000;
pub const WS_TABSTOP: DWORD = 0x0001_0000;
pub const WS_CLIPCHILDREN: DWORD = 0x0200_0000;

pub const WS_EX_TOPMOST: DWORD = 0x0000_0008;
pub const WS_EX_TRANSPARENT: DWORD = 0x0000_0020;
pub const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
pub const WS_EX_LAYERED: DWORD = 0x0008_0000;
pub const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;

pub const LWA_ALPHA: DWORD = 0x0000_0002;
pub const GRADIENT_FILL_RECT_V: DWORD = 0x0000_0001;
pub const AC_SRC_OVER: u8 = 0x00;
pub const AC_SRC_ALPHA: u8 = 0x01;

pub const ES_LEFT: DWORD = 0x0000;
pub const ES_MULTILINE: DWORD = 0x0004;
pub const ES_AUTOVSCROLL: DWORD = 0x0040;
pub const ES_AUTOHSCROLL: DWORD = 0x0080;
pub const ES_READONLY: DWORD = 0x0800;

pub const LBS_NOTIFY: DWORD = 0x0001;
pub const LBS_OWNERDRAWFIXED: DWORD = 0x0010;
pub const LBS_HASSTRINGS: DWORD = 0x0040;
pub const LBS_NOINTEGRALHEIGHT: DWORD = 0x0100;

pub type HKEY = *mut c_void;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
pub const KEY_READ: DWORD = 0x0002_0019;
pub const KEY_WRITE: DWORD = 0x0002_0006;
pub const REG_SZ: DWORD = 1;

pub const CBS_DROPDOWNLIST: DWORD = 0x0003;
pub const CBS_OWNERDRAWFIXED: DWORD = 0x0010;
pub const CBS_HASSTRINGS: DWORD = 0x0200;

pub const BS_PUSHBUTTON: DWORD = 0x0000;
pub const BS_OWNERDRAW: DWORD = 0x000B;

pub const SS_NOTIFY: DWORD = 0x0100;
pub const SS_CENTER: DWORD = 0x0001;

pub const WM_CREATE: UINT = 0x0001;
pub const WM_DESTROY: UINT = 0x0002;
pub const WM_SIZE: UINT = 0x0005;
pub const WM_ACTIVATE: UINT = 0x0006;
pub const WM_SETFOCUS: UINT = 0x0007;
pub const WM_PAINT: UINT = 0x000F;
pub const WM_QUERYENDSESSION: UINT = 0x0011;
pub const WM_SETREDRAW: UINT = 0x000B;
pub const WM_ERASEBKGND: UINT = 0x0014;
pub const WM_ENDSESSION: UINT = 0x0016;
pub const WM_SETFONT: UINT = 0x0030;
pub const WM_MEASUREITEM: UINT = 0x002C;
pub const WM_DRAWITEM: UINT = 0x002B;
pub const WM_KEYDOWN: UINT = 0x0100;
pub const WM_COMMAND: UINT = 0x0111;
pub const WM_TIMER: UINT = 0x0113;
pub const WM_CTLCOLOREDIT: UINT = 0x0133;
pub const WM_CTLCOLORLISTBOX: UINT = 0x0134;
pub const WM_CTLCOLORBTN: UINT = 0x0135;
pub const WM_CTLCOLORDLG: UINT = 0x0136;
pub const WM_CTLCOLORSTATIC: UINT = 0x0138;
pub const WM_RBUTTONDOWN: UINT = 0x0204;
pub const WM_RBUTTONUP: UINT = 0x0205;
pub const WM_HOTKEY: UINT = 0x0312;
pub const WM_CLIPBOARDUPDATE: UINT = 0x031D;
pub const WM_USER: UINT = 0x0400;
pub const WM_APP_SHOW: UINT = WM_USER + 1;
pub const WM_APP_PREVIEW_READY: UINT = WM_USER + 2;
pub const WM_APP_STORE_READY: UINT = WM_USER + 3;

pub const WA_INACTIVE: WORD = 0;

pub const EN_CHANGE: WORD = 0x0300;
pub const LBN_SELCHANGE: WORD = 1;
pub const LBN_DBLCLK: WORD = 2;
pub const CBN_SELCHANGE: WORD = 1;
pub const CBN_DROPDOWN: WORD = 7;
pub const CBN_CLOSEUP: WORD = 8;
pub const BN_CLICKED: WORD = 0;

pub const ODT_BUTTON: UINT = 4;
pub const ODT_COMBOBOX: UINT = 3;
pub const ODT_LISTBOX: UINT = 2;
pub const ODS_SELECTED: UINT = 0x0001;
pub const ODS_COMBOBOXEDIT: UINT = 0x1000;

pub const CB_ADDSTRING: UINT = 0x0143;
pub const CB_GETCURSEL: UINT = 0x0147;
pub const CB_GETLBTEXT: UINT = 0x0148;
pub const CB_GETLBTEXTLEN: UINT = 0x0149;
pub const CB_RESETCONTENT: UINT = 0x014B;
pub const CB_SETCURSEL: UINT = 0x014E;
pub const CB_SHOWDROPDOWN: UINT = 0x014F;
pub const CB_SETITEMHEIGHT: UINT = 0x0153;
pub const CB_GETDROPPEDSTATE: UINT = 0x0157;

pub const LB_ADDSTRING: UINT = 0x0180;
pub const LB_RESETCONTENT: UINT = 0x0184;
pub const LB_SETCURSEL: UINT = 0x0186;
pub const LB_GETCURSEL: UINT = 0x0188;
pub const LB_GETCOUNT: UINT = 0x018B;
pub const LB_SETITEMHEIGHT: UINT = 0x01A0;
pub const LB_ITEMFROMPOINT: UINT = 0x01A9;

pub const EM_SETCUEBANNER: UINT = 0x1501;

pub const MOD_ALT: UINT = 0x0001;
pub const MOD_CONTROL: UINT = 0x0002;
pub const MOD_SHIFT: UINT = 0x0004;
pub const MOD_WIN: UINT = 0x0008;
pub const MOD_NOREPEAT: UINT = 0x4000;

pub const VK_TAB: i32 = 0x09;
pub const VK_RETURN: i32 = 0x0D;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_MENU: i32 = 0x12;
pub const VK_ESCAPE: i32 = 0x1B;
pub const VK_UP: i32 = 0x26;
pub const VK_DOWN: i32 = 0x28;
pub const VK_DELETE: i32 = 0x2E;
pub const VK_P: i32 = 0x50;
pub const VK_V: i32 = 0x56;
pub const VK_LWIN: i32 = 0x5B;
pub const VK_RWIN: i32 = 0x5C;

pub const MB_OK: UINT = 0x0000_0000;
pub const MB_ICONERROR: UINT = 0x0000_0010;
pub const MB_ICONWARNING: UINT = 0x0000_0030;

pub const CF_UNICODETEXT: UINT = 13;
pub const CF_DIB: UINT = 8;
pub const CF_HDROP: UINT = 15;
pub const CF_DIBV5: UINT = 17;
pub const GMEM_MOVEABLE: UINT = 0x0002;
pub const GMEM_ZEROINIT: UINT = 0x0040;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;

pub const SWP_NOSIZE: UINT = 0x0001;
pub const SWP_NOZORDER: UINT = 0x0004;
pub const SWP_NOACTIVATE: UINT = 0x0010;

pub const TRANSPARENT: i32 = 1;
pub const OPAQUE: i32 = 2;
pub const DEFAULT_GUI_FONT: i32 = 17;
pub const NULL_BRUSH: i32 = 5;
pub const PS_SOLID: i32 = 0;

pub const FW_NORMAL: i32 = 400;
pub const FW_SEMIBOLD: i32 = 600;
pub const FW_BOLD: i32 = 700;
pub const DEFAULT_CHARSET: DWORD = 1;
pub const OUT_DEFAULT_PRECIS: DWORD = 0;
pub const CLIP_DEFAULT_PRECIS: DWORD = 0;
pub const CLEARTYPE_QUALITY: DWORD = 5;
pub const DEFAULT_PITCH_FF_DONTCARE: DWORD = 0;

pub const DT_LEFT: UINT = 0x0000;
pub const DT_CENTER: UINT = 0x0001;
pub const DT_VCENTER: UINT = 0x0004;
pub const DT_SINGLELINE: UINT = 0x0020;
pub const DT_NOPREFIX: UINT = 0x0800;
pub const DT_END_ELLIPSIS: UINT = 0x8000;

pub const HALFTONE: i32 = 4;
pub const DIB_RGB_COLORS: UINT = 0;
pub const SRCCOPY: DWORD = 0x00CC_0020;
pub const LOGPIXELSY: i32 = 90;

pub const MONITOR_DEFAULTTONEAREST: DWORD = 0x0000_0002;

pub const IDC_ARROW: *const u16 = 32512 as *const u16;

pub const KEYEVENTF_KEYUP: DWORD = 0x0002;
pub const INPUT_KEYBOARD: DWORD = 1;
pub const MAPVK_VK_TO_VSC: UINT = 0;

pub const GWLP_WNDPROC: i32 = -4;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: DWORD,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: DWORD,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
pub struct MEASUREITEMSTRUCT {
    pub CtlType: UINT,
    pub CtlID: UINT,
    pub itemID: UINT,
    pub itemWidth: UINT,
    pub itemHeight: UINT,
    pub itemData: usize,
}

#[repr(C)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: UINT,
    pub CtlID: UINT,
    pub itemID: UINT,
    pub itemAction: UINT,
    pub itemState: UINT,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: UINT,
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct KEYBDINPUT {
    pub wVk: WORD,
    pub wScan: WORD,
    pub dwFlags: DWORD,
    pub time: DWORD,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub union INPUT_UNION {
    pub ki: KEYBDINPUT,
    pub _pad: [usize; 4],
}

#[repr(C)]
pub struct INPUT {
    pub r#type: DWORD,
    pub u: INPUT_UNION,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: DWORD,
    pub biWidth: LONG,
    pub biHeight: LONG,
    pub biPlanes: WORD,
    pub biBitCount: WORD,
    pub biCompression: DWORD,
    pub biSizeImage: DWORD,
    pub biXPelsPerMeter: LONG,
    pub biYPelsPerMeter: LONG,
    pub biClrUsed: DWORD,
    pub biClrImportant: DWORD,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [DWORD; 1],
}

#[repr(C)]
pub struct MARGINS {
    pub cxLeftWidth: i32,
    pub cxRightWidth: i32,
    pub cyTopHeight: i32,
    pub cyBottomHeight: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct TRIVERTEX {
    pub x: LONG,
    pub y: LONG,
    pub Red: u16,
    pub Green: u16,
    pub Blue: u16,
    pub Alpha: u16,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct GRADIENT_RECT {
    pub UpperLeft: DWORD,
    pub LowerRight: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct BLENDFUNCTION {
    pub BlendOp: u8,
    pub BlendFlags: u8,
    pub SourceConstantAlpha: u8,
    pub AlphaFormat: u8,
}

#[repr(C)]
struct ACCENT_POLICY {
    AccentState: i32,
    AccentFlags: DWORD,
    GradientColor: DWORD,
    AnimationId: DWORD,
}

#[repr(C)]
struct WINDOWCOMPOSITIONATTRIBDATA {
    Attrib: DWORD,
    pvData: *mut c_void,
    cbData: usize,
}

#[repr(C)]
struct DROPFILES {
    pFiles: DWORD,
    pt: POINT,
    fNC: BOOL,
    fWide: BOOL,
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> ATOM;
    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn MoveWindow(
        hWnd: HWND,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        bRepaint: BOOL,
    ) -> BOOL;
    pub fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        X: i32,
        Y: i32,
        cx: i32,
        cy: i32,
        uFlags: UINT,
    ) -> BOOL;
    pub fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    pub fn GetForegroundWindow() -> HWND;
    pub fn IsWindow(hWnd: HWND) -> BOOL;
    pub fn SetFocus(hWnd: HWND) -> HWND;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn IsWindowVisible(hWnd: HWND) -> BOOL;
    pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> BOOL;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    pub fn RegisterHotKey(hWnd: HWND, id: i32, fsModifiers: UINT, vk: UINT) -> BOOL;
    pub fn UnregisterHotKey(hWnd: HWND, id: i32) -> BOOL;
    pub fn AddClipboardFormatListener(hwnd: HWND) -> BOOL;
    pub fn RemoveClipboardFormatListener(hwnd: HWND) -> BOOL;
    pub fn RegisterClipboardFormatW(lpszFormat: *const u16) -> UINT;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> BOOL;
    pub fn CloseClipboard() -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn GetClipboardData(uFormat: UINT) -> HANDLE;
    pub fn SetClipboardData(uFormat: UINT, hMem: HANDLE) -> HANDLE;
    pub fn IsClipboardFormatAvailable(format: UINT) -> BOOL;
    pub fn GetKeyState(nVirtKey: i32) -> i16;
    pub fn GetAsyncKeyState(vKey: i32) -> i16;
    pub fn MapVirtualKeyW(uCode: UINT, uMapType: UINT) -> UINT;
    pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn CallWindowProcW(
        lpPrevWndFunc: WNDPROC,
        hWnd: HWND,
        Msg: UINT,
        wParam: WPARAM,
        lParam: LPARAM,
    ) -> LRESULT;
    pub fn SendInput(cInputs: UINT, pInputs: *const INPUT, cbSize: i32) -> UINT;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    pub fn ScreenToClient(hWnd: HWND, lpPoint: *mut POINT) -> BOOL;
    pub fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> HWND;
    pub fn PostMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> i32;
    pub fn SetProcessDPIAware() -> BOOL;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    pub fn DrawTextW(
        hdc: HDC,
        lpchText: *const u16,
        cchText: i32,
        lprc: *mut RECT,
        format: UINT,
    ) -> i32;
    pub fn SetWindowRgn(hWnd: HWND, hRgn: HRGN, bRedraw: BOOL) -> i32;
    pub fn SetTimer(
        hWnd: HWND,
        nIDEvent: usize,
        uElapse: UINT,
        lpTimerFunc: Option<unsafe extern "system" fn(HWND, UINT, usize, DWORD)>,
    ) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
    pub fn MonitorFromPoint(pt: POINT, dwFlags: DWORD) -> HMONITOR;
    pub fn GetMonitorInfoW(hMonitor: HMONITOR, lpmi: *mut MONITORINFO) -> BOOL;
    pub fn SetLayeredWindowAttributes(
        hwnd: HWND,
        crKey: DWORD,
        bAlpha: u8,
        dwFlags: DWORD,
    ) -> BOOL;
}

#[link(name = "msimg32")]
extern "system" {
    pub fn GradientFill(
        hdc: HDC,
        pVertex: *const TRIVERTEX,
        nVertex: DWORD,
        pMesh: *const c_void,
        nMesh: DWORD,
        ulMode: DWORD,
    ) -> BOOL;
    pub fn AlphaBlend(
        hdcDest: HDC,
        xoriginDest: i32,
        yoriginDest: i32,
        wDest: i32,
        hDest: i32,
        hdcSrc: HDC,
        xoriginSrc: i32,
        yoriginSrc: i32,
        wSrc: i32,
        hSrc: i32,
        ftn: BLENDFUNCTION,
    ) -> BOOL;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegOpenKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        ulOptions: DWORD,
        samDesired: DWORD,
        phkResult: *mut HKEY,
    ) -> LONG;
    pub fn RegSetValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        Reserved: DWORD,
        dwType: DWORD,
        lpData: *const u8,
        cbData: DWORD,
    ) -> LONG;
    pub fn RegDeleteValueW(hKey: HKEY, lpValueName: *const u16) -> LONG;
    pub fn RegQueryValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        lpReserved: *mut DWORD,
        lpType: *mut DWORD,
        lpData: *mut u8,
        lpcbData: *mut DWORD,
    ) -> LONG;
    pub fn RegCloseKey(hKey: HKEY) -> LONG;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
    pub fn GetProcAddress(hModule: HMODULE, lpProcName: *const i8) -> *mut c_void;
    pub fn GlobalAlloc(uFlags: UINT, dwBytes: usize) -> HGLOBAL;
    pub fn GlobalLock(hMem: HGLOBAL) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HGLOBAL) -> BOOL;
    pub fn GlobalSize(hMem: HGLOBAL) -> usize;
    pub fn GlobalFree(hMem: HGLOBAL) -> HGLOBAL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateSolidBrush(color: DWORD) -> HBRUSH;
    pub fn CreatePen(iStyle: i32, cWidth: i32, color: DWORD) -> HPEN;
    pub fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> HRGN;
    pub fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: DWORD,
        bUnderline: DWORD,
        bStrikeOut: DWORD,
        iCharSet: DWORD,
        iOutPrecision: DWORD,
        iClipPrecision: DWORD,
        iQuality: DWORD,
        iPitchAndFamily: DWORD,
        pszFaceName: *const u16,
    ) -> HFONT;
    pub fn SelectObject(hdc: HDC, h: HANDLE) -> HANDLE;
    pub fn DeleteObject(ho: HANDLE) -> BOOL;
    pub fn RoundRect(
        hdc: HDC,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> BOOL;
    pub fn SetTextColor(hdc: HDC, color: DWORD) -> DWORD;
    pub fn SetBkColor(hdc: HDC, color: DWORD) -> DWORD;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn GetStockObject(i: i32) -> HANDLE;
    pub fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
    pub fn SetStretchBltMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBrushOrgEx(hdc: HDC, x: i32, y: i32, lppt: *mut POINT) -> BOOL;
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: UINT,
        ppvBits: *mut *mut c_void,
        hSection: HANDLE,
        offset: DWORD,
    ) -> HANDLE;
    pub fn StretchDIBits(
        hdc: HDC,
        xDest: i32,
        yDest: i32,
        DestWidth: i32,
        DestHeight: i32,
        xSrc: i32,
        ySrc: i32,
        SrcWidth: i32,
        SrcHeight: i32,
        lpBits: *const c_void,
        lpbmi: *const BITMAPINFO,
        iUsage: UINT,
        rop: DWORD,
    ) -> i32;
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

pub fn enable_dpi_awareness() {
    unsafe {
        let mod_name = to_wide("user32.dll");
        let h_user32 = GetModuleHandleW(mod_name.as_ptr());
        if !h_user32.is_null() {
            let proc = GetProcAddress(
                h_user32,
                b"SetProcessDpiAwarenessContext\0".as_ptr() as *const i8,
            );
            if !proc.is_null() {
                type FnSetDpiCtx = unsafe extern "system" fn(isize) -> BOOL;
                let func: FnSetDpiCtx = std::mem::transmute(proc);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
                if func(-4) != 0 {
                    return;
                }
            }
        }
        SetProcessDPIAware();
    }
}

pub fn get_system_dpi() -> i32 {
    unsafe {
        let hdc = GetDC(null_mut());
        if hdc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(hdc, LOGPIXELSY);
        ReleaseDC(null_mut(), hdc);
        if dpi > 0 { dpi } else { 96 }
    }
}

pub fn scale_px(base: i32, dpi: i32) -> i32 {
    ((base * dpi) + 48) / 96
}

type FnDwmSetAttr = unsafe extern "system" fn(HWND, DWORD, *const c_void, DWORD) -> HRESULT;
type FnSetTheme = unsafe extern "system" fn(HWND, *const u16, *const u16) -> HRESULT;
type FnSetWinCompAttr = unsafe extern "system" fn(HWND, *mut WINDOWCOMPOSITIONATTRIBDATA) -> BOOL;

static DWM_SET_ATTR: OnceLock<Option<FnDwmSetAttr>> = OnceLock::new();
static UX_SET_THEME: OnceLock<Option<FnSetTheme>> = OnceLock::new();
static SET_WIN_COMP_ATTR: OnceLock<Option<FnSetWinCompAttr>> = OnceLock::new();

unsafe fn dwm_set_attr_fn() -> Option<FnDwmSetAttr> {
    *DWM_SET_ATTR.get_or_init(|| {
        let dwm_name = to_wide("dwmapi.dll");
        let h_dwm = LoadLibraryW(dwm_name.as_ptr());
        if h_dwm.is_null() {
            return None;
        }
        let proc = GetProcAddress(h_dwm, b"DwmSetWindowAttribute\0".as_ptr() as *const i8);
        if proc.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut c_void, FnDwmSetAttr>(proc))
    })
}

unsafe fn ux_set_theme_fn() -> Option<FnSetTheme> {
    *UX_SET_THEME.get_or_init(|| {
        let ux_name = to_wide("uxtheme.dll");
        let h_ux = LoadLibraryW(ux_name.as_ptr());
        if h_ux.is_null() {
            return None;
        }
        let proc = GetProcAddress(h_ux, b"SetWindowTheme\0".as_ptr() as *const i8);
        if proc.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut c_void, FnSetTheme>(proc))
    })
}

unsafe fn set_win_comp_attr_fn() -> Option<FnSetWinCompAttr> {
    *SET_WIN_COMP_ATTR.get_or_init(|| {
        let u32_name = to_wide("user32.dll");
        let h_u32 = GetModuleHandleW(u32_name.as_ptr());
        if h_u32.is_null() {
            return None;
        }
        let proc = GetProcAddress(h_u32, b"SetWindowCompositionAttribute\0".as_ptr() as *const i8);
        if proc.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut c_void, FnSetWinCompAttr>(proc))
    })
}

/// Applies Windows 11 rounded/square corners, dark mode, and accent border via cached DWM calls.
#[allow(dead_code)]
pub fn apply_dwm_rounded_dark(hwnd: HWND, border_color: DWORD) -> bool {
    apply_dwm_window_style(hwnd, border_color, 8, true)
}

/// Configures cached DWM attributes (`DWMWCP_ROUND` / `DWMWCP_DONOTROUND`, dark mode, border color).
///
/// Returns `true` when DWM itself handles the outer frame shape & border (square `0px` or native
/// `1..=10px` curves). For larger custom Liquid Glass radii (`> 10px`), returns `false` so
/// `SetWindowRgn` + custom painted borders render exact pixel curves.
pub fn apply_dwm_window_style(
    hwnd: HWND,
    border_color: DWORD,
    corner_radius: i32,
    dark_mode: bool,
) -> bool {
    unsafe {
        let Some(dwm_set) = dwm_set_attr_fn() else {
            return false;
        };

        // DWMWA_TRANSITIONS_FORCEDISABLED = 3 (snappy 0ms show/hide)
        let disable_anim: BOOL = 1;
        let _ = dwm_set(hwnd, 3, &disable_anim as *const BOOL as *const c_void, 4);

        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
        let dark: BOOL = if dark_mode { 1 } else { 0 };
        let _ = dwm_set(hwnd, 20, &dark as *const BOOL as *const c_void, 4);

        // DWMWA_WINDOW_CORNER_PREFERENCE = 33 (1 = DONOTROUND, 2 = ROUND, 3 = ROUNDSMALL)
        let corner: DWORD = if corner_radius <= 0 || corner_radius > 10 {
            1
        } else if corner_radius <= 6 {
            3
        } else {
            2
        };
        let hr = dwm_set(hwnd, 33, &corner as *const DWORD as *const c_void, 4);
        if hr == 0 && corner_radius <= 10 {
            // DWMWA_BORDER_COLOR = 34
            let _ = dwm_set(hwnd, 34, &border_color as *const DWORD as *const c_void, 4);
            return true;
        }
        false
    }
}

/// Enables/disables OS Acrylic blur-behind via `SetWindowCompositionAttribute` on Windows 10/11.
pub fn apply_acrylic_composition(hwnd: HWND, enable: bool, abgr_tint: DWORD) -> bool {
    unsafe {
        let Some(set_attr) = set_win_comp_attr_fn() else {
            return false;
        };
        let mut policy = ACCENT_POLICY {
            // 4 = ACCENT_ENABLE_ACRYLICBLURBEHIND, 0 = ACCENT_DISABLED
            AccentState: if enable { 4 } else { 0 },
            AccentFlags: if enable { 2 } else { 0 },
            GradientColor: abgr_tint,
            AnimationId: 0,
        };
        let mut data = WINDOWCOMPOSITIONATTRIBDATA {
            // WCA_ACCENT_POLICY = 19
            Attrib: 19,
            pvData: &mut policy as *mut ACCENT_POLICY as *mut c_void,
            cbData: std::mem::size_of::<ACCENT_POLICY>(),
        };
        set_attr(hwnd, &mut data) != 0
    }
}

/// Sets layered window opacity (`255` = opaque, lower values = translucent glass blend).
pub fn apply_window_opacity(hwnd: HWND, alpha: u8) {
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    }
}

/// Applies Windows 10/11 dark scrollbar theme (`DarkMode_Explorer`) to child controls.
pub fn apply_dark_scrollbar(hwnd: HWND) {
    unsafe {
        if let Some(set_theme) = ux_set_theme_fn() {
            let subapp = to_wide("DarkMode_Explorer");
            let _ = set_theme(hwnd, subapp.as_ptr(), null_ptr());
        }
    }
}

/// Applies Windows 10/11 dark ComboBox chrome (`DarkMode_CFD`) when dark mode is active.
pub fn apply_dark_combobox_theme(hwnd: HWND, dark_mode: bool) {
    unsafe {
        if let Some(set_theme) = ux_set_theme_fn() {
            let subapp = to_wide(if dark_mode { "DarkMode_CFD" } else { "Explorer" });
            let _ = set_theme(hwnd, subapp.as_ptr(), null_ptr());
        }
    }
}

pub unsafe fn make_ui_font(face: &str, pt_size: i32, dpi: i32, weight: i32) -> HFONT {
    let height = -((pt_size * dpi + 36) / 72);
    let wface = to_wide(face);
    CreateFontW(
        height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH_FF_DONTCARE,
        wface.as_ptr(),
    )
}

pub enum ClipboardContent {
    Text(String),
    Blob { mime: String, bytes: Vec<u8> },
    Dib(Vec<u8>),
}

unsafe fn open_clipboard_with_retry(owner: HWND) -> bool {
    for i in 0..10 {
        if OpenClipboard(owner) != 0 {
            return true;
        }
        if i < 9 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    false
}

unsafe fn read_format_bytes(fmt: UINT) -> Option<Vec<u8>> {
    if IsClipboardFormatAvailable(fmt) == 0 {
        return None;
    }
    let handle = GetClipboardData(fmt);
    if handle.is_null() {
        return None;
    }
    let sz = GlobalSize(handle);
    if sz == 0 {
        return None;
    }
    let ptr = GlobalLock(handle) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let slice = std::slice::from_raw_parts(ptr, sz);
    let out = slice.to_vec();
    GlobalUnlock(handle);
    Some(out)
}

unsafe fn read_single_dropped_image() -> Option<(String, Vec<u8>)> {
    let raw = read_format_bytes(CF_HDROP)?;
    if raw.len() < std::mem::size_of::<DROPFILES>() {
        return None;
    }
    let p_files = u32::from_le_bytes(raw[0..4].try_into().ok()?) as usize;
    let f_wide = i32::from_le_bytes(raw[16..20].try_into().ok()?);
    if p_files >= raw.len() {
        return None;
    }

    let paths: Vec<String> = if f_wide != 0 {
        let mut out = Vec::new();
        let mut pos = p_files;
        while pos + 2 <= raw.len() {
            let mut units = Vec::new();
            while pos + 2 <= raw.len() {
                let u = u16::from_le_bytes([raw[pos], raw[pos + 1]]);
                pos += 2;
                if u == 0 {
                    break;
                }
                units.push(u);
            }
            if units.is_empty() {
                break;
            }
            out.push(String::from_utf16_lossy(&units));
            if out.len() > 1 {
                return None;
            }
        }
        out
    } else {
        return None;
    };

    if paths.len() != 1 {
        return None;
    }
    let path = Path::new(&paths[0]);
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "gif" => "image/gif",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() == 0 || meta.len() > 25 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some((mime.to_string(), bytes))
}

pub fn read_clipboard_content(owner: HWND, fmt_png: UINT, fmt_gif: UINT) -> Option<ClipboardContent> {
    unsafe {
        if !open_clipboard_with_retry(owner) {
            return None;
        }

        let res = (|| -> Option<ClipboardContent> {
            // 1. Registered GIF format (animated GIFs from web/apps)
            if fmt_gif != 0 {
                if let Some(bytes) = read_format_bytes(fmt_gif) {
                    if bytes.starts_with(b"GIF8") {
                        return Some(ClipboardContent::Blob {
                            mime: "image/gif".to_string(),
                            bytes,
                        });
                    }
                }
            }

            let has_text = IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;

            // 2. Single dropped image/GIF file in Explorer (when no text is present)
            if !has_text && IsClipboardFormatAvailable(CF_HDROP) != 0 {
                if let Some((mime, bytes)) = read_single_dropped_image() {
                    return Some(ClipboardContent::Blob { mime, bytes });
                }
            }

            // 3. Registered PNG format (if no text — browsers/SnippingTool copy image)
            if !has_text && fmt_png != 0 {
                if let Some(bytes) = read_format_bytes(fmt_png) {
                    if bytes.starts_with(b"\x89PNG") {
                        return Some(ClipboardContent::Blob {
                            mime: "image/png".to_string(),
                            bytes,
                        });
                    }
                }
            }

            // 4. Unicode text (checked before DIB so Excel/Word text+bitmap copies stay text)
            if has_text {
                let handle = GetClipboardData(CF_UNICODETEXT);
                if !handle.is_null() {
                    let ptr = GlobalLock(handle) as *const u16;
                    let s = from_wide_ptr(ptr);
                    GlobalUnlock(handle);
                    if !s.is_empty() {
                        return Some(ClipboardContent::Text(s));
                    }
                }
            }

            // 5. Fallback to CF_DIBV5 / CF_DIB
            if let Some(dib) = read_format_bytes(CF_DIBV5).or_else(|| read_format_bytes(CF_DIB)) {
                return Some(ClipboardContent::Dib(dib));
            }

            None
        })();

        CloseClipboard();
        res
    }
}

unsafe fn set_clipboard_bytes(fmt: UINT, data: &[u8]) -> bool {
    if data.is_empty() {
        return false;
    }
    let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if hmem.is_null() {
        return false;
    }
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        GlobalFree(hmem);
        return false;
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
    GlobalUnlock(hmem);
    if SetClipboardData(fmt, hmem).is_null() {
        GlobalFree(hmem);
        return false;
    }
    true
}

unsafe fn build_hdrop_bytes(path: &str) -> Vec<u8> {
    let header_sz = std::mem::size_of::<DROPFILES>();
    let wide_path: Vec<u16> = path.encode_utf16().chain([0u16, 0u16]).collect();
    let mut buf = vec![0u8; header_sz + wide_path.len() * 2];
    let df = DROPFILES {
        pFiles: header_sz as DWORD,
        pt: POINT { x: 0, y: 0 },
        fNC: 0,
        fWide: 1,
    };
    std::ptr::copy_nonoverlapping(
        &df as *const DROPFILES as *const u8,
        buf.as_mut_ptr(),
        header_sz,
    );
    std::ptr::copy_nonoverlapping(
        wide_path.as_ptr() as *const u8,
        buf.as_mut_ptr().add(header_sz),
        wide_path.len() * 2,
    );
    buf
}

pub fn write_clipboard_text(owner: HWND, text: &str) -> bool {
    let wide = to_wide(text);
    let bytes = unsafe {
        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
    };
    unsafe {
        if !open_clipboard_with_retry(owner) {
            return false;
        }
        EmptyClipboard();
        let ok = set_clipboard_bytes(CF_UNICODETEXT, bytes);
        CloseClipboard();
        ok
    }
}

pub fn write_clipboard_image(
    owner: HWND,
    mime_type: &str,
    blob_bytes: &[u8],
    blob_path: Option<&str>,
    dib: Option<&[u8]>,
    fmt_png: UINT,
    fmt_gif: UINT,
) -> bool {
    unsafe {
        if !open_clipboard_with_retry(owner) {
            return false;
        }
        EmptyClipboard();
        let mut any_ok = false;

        let lower = mime_type.to_ascii_lowercase();
        if lower.starts_with("image/gif") {
            if fmt_gif != 0 {
                any_ok |= set_clipboard_bytes(fmt_gif, blob_bytes);
            }
            if let Some(path) = blob_path {
                if Path::new(path).exists() {
                    let hdrop = build_hdrop_bytes(path);
                    any_ok |= set_clipboard_bytes(CF_HDROP, &hdrop);
                }
            }
            if let Some(d) = dib {
                any_ok |= set_clipboard_bytes(CF_DIB, d);
            }
        } else {
            if lower.starts_with("image/png") && fmt_png != 0 {
                any_ok |= set_clipboard_bytes(fmt_png, blob_bytes);
            }
            if let Some(d) = dib {
                any_ok |= set_clipboard_bytes(CF_DIB, d);
            }
            if !any_ok {
                if let Some(path) = blob_path {
                    if Path::new(path).exists() {
                        let hdrop = build_hdrop_bytes(path);
                        any_ok |= set_clipboard_bytes(CF_HDROP, &hdrop);
                    }
                }
            }
        }

        CloseClipboard();
        any_ok
    }
}

pub fn send_ctrl_v() -> bool {
    unsafe {
        let mut inputs: Vec<INPUT> = Vec::with_capacity(8);

        // Release any stuck Win / Alt / Shift modifiers so we don't send Win+Ctrl+V.
        for &vk in &[VK_LWIN, VK_RWIN, VK_MENU, VK_SHIFT] {
            if GetAsyncKeyState(vk) < 0 {
                let scan = MapVirtualKeyW(vk as UINT, MAPVK_VK_TO_VSC) as WORD;
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    u: INPUT_UNION {
                        ki: KEYBDINPUT {
                            wVk: vk as WORD,
                            wScan: scan,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }

        let make_key = |vk: WORD, up: bool| {
            let scan = MapVirtualKeyW(vk as UINT, MAPVK_VK_TO_VSC) as WORD;
            INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: scan,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        };

        inputs.push(make_key(VK_CONTROL as WORD, false));
        inputs.push(make_key(VK_V as WORD, false));
        inputs.push(make_key(VK_V as WORD, true));
        inputs.push(make_key(VK_CONTROL as WORD, true));

        let sent = SendInput(
            inputs.len() as UINT,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        sent == inputs.len() as UINT
    }
}

pub unsafe fn create_window_simple(
    ex_style: DWORD,
    class: &str,
    title: &str,
    style: DWORD,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    instance: HINSTANCE,
) -> HWND {
    let c = to_wide(class);
    let t = to_wide(title);
    CreateWindowExW(
        ex_style,
        c.as_ptr(),
        t.as_ptr(),
        style,
        x,
        y,
        w,
        h,
        parent,
        id as HMENU,
        instance,
        null_mut(),
    )
}

pub fn hiword(l: usize) -> WORD {
    ((l >> 16) & 0xffff) as WORD
}

pub fn loword(l: usize) -> WORD {
    (l & 0xffff) as WORD
}

pub fn rgb(r: u8, g: u8, b: u8) -> DWORD {
    (r as DWORD) | ((g as DWORD) << 8) | ((b as DWORD) << 16)
}

pub fn null_ptr<T>() -> *const T {
    null()
}

pub unsafe fn combo_get_text(hwnd: HWND, idx: i32) -> String {
    if idx < 0 {
        return String::new();
    }
    let len = SendMessageW(hwnd, CB_GETLBTEXTLEN, idx as WPARAM, 0);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = SendMessageW(hwnd, CB_GETLBTEXT, idx as WPARAM, buf.as_mut_ptr() as LPARAM);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "ProClip";

/// Checks whether ProClip background autostart is registered in `HKCU\...\Run`.
pub fn is_windows_autostart_enabled() -> bool {
    unsafe {
        let mut hkey: HKEY = null_mut();
        let sub = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let val = to_wide(RUN_VALUE);
        let mut dw_type: DWORD = 0;
        let mut cb_data: DWORD = 0;
        let rc = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            &mut dw_type,
            null_mut(),
            &mut cb_data,
        );
        RegCloseKey(hkey);
        rc == 0 && dw_type == REG_SZ && cb_data > 2
    }
}

/// Registers or removes silent `--background` logon autostart in `HKCU\...\Run`
/// (avoids `shell:startup` Explorer boot delays and requires zero UAC elevation).
pub fn set_windows_autostart(enabled: bool) -> bool {
    unsafe {
        let mut hkey: HKEY = null_mut();
        let sub = to_wide(RUN_SUBKEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let val = to_wide(RUN_VALUE);
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --background", exe.display());
                let wide = to_wide(&cmd);
                let byte_len = (wide.len() * 2) as DWORD;
                RegSetValueExW(
                    hkey,
                    val.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                ) == 0
            } else {
                false
            }
        } else {
            let rc = RegDeleteValueW(hkey, val.as_ptr());
            rc == 0 || rc == 2 // ERROR_FILE_NOT_FOUND
        };
        RegCloseKey(hkey);
        ok
    }
}
