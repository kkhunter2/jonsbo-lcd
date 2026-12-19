//! 시스템 트레이 아이콘 + 모니터링 플라이아웃 + 설정 창.
//! 순수 Win32(user32/shell32/gdi32 런타임 로드)와 GDI+로 직접 그리며 시스템 라이트/다크 테마를 따른다.
//! - 트레이 왼쪽 클릭: 모니터링 플라이아웃 (톱니바퀴 → 설정 창)
//! - 트레이 오른쪽 클릭: 메뉴 (모니터 열기 / 설정 / 종료)
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use crate::gfx::{self, font, Align, Canvas, Face, RectF, Theme};
use crate::settings::{self, CpuField, Lang};
use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use jonsbo_lcd::Readings;

type HWND = HANDLE;
type WndProc = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: WndProc,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HANDLE,
    hIcon: HANDLE,
    hCursor: HANDLE,
    hbrBackground: HANDLE,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HANDLE,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RECT {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
    lPrivate: u32,
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cbSize: u32,
    hWnd: HWND,
    uID: u32,
    uFlags: u32,
    uCallbackMessage: u32,
    hIcon: HANDLE,
    szTip: [u16; 128],
    dwState: u32,
    dwStateMask: u32,
    szInfo: [u16; 256],
    uVersion: u32,
    szInfoTitle: [u16; 64],
    dwInfoFlags: u32,
    guidItem: GUID,
    hBalloonIcon: HANDLE,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HANDLE,
    fErase: BOOL,
    rcPaint: RECT,
    fRestore: BOOL,
    fIncUpdate: BOOL,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: u32,
    dwFlags: u32,
    hwndTrack: HWND,
    dwHoverTime: u32,
}

#[repr(C)]
#[derive(Default)]
struct MONITORINFO {
    cbSize: u32,
    rcMonitor: RECT,
    rcWork: RECT,
    dwFlags: u32,
}

struct Api {
    RegisterClassExW: unsafe extern "system" fn(*const WNDCLASSEXW) -> u16,
    CreateWindowExW: unsafe extern "system" fn(u32, *const u16, *const u16, u32, i32, i32, i32, i32, HWND, HANDLE, HANDLE, *const c_void) -> HWND,
    DefWindowProcW: WndProc,
    DestroyWindow: unsafe extern "system" fn(HWND) -> BOOL,
    GetMessageW: unsafe extern "system" fn(*mut MSG, HWND, u32, u32) -> BOOL,
    TranslateMessage: unsafe extern "system" fn(*const MSG) -> BOOL,
    DispatchMessageW: unsafe extern "system" fn(*const MSG) -> isize,
    PostQuitMessage: unsafe extern "system" fn(i32),
    ShowWindow: unsafe extern "system" fn(HWND, i32) -> BOOL,
    SetForegroundWindow: unsafe extern "system" fn(HWND) -> BOOL,
    CreatePopupMenu: unsafe extern "system" fn() -> HANDLE,
    AppendMenuW: unsafe extern "system" fn(HANDLE, u32, usize, *const u16) -> BOOL,
    TrackPopupMenu: unsafe extern "system" fn(HANDLE, u32, i32, i32, i32, HWND, *const c_void) -> BOOL,
    DestroyMenu: unsafe extern "system" fn(HANDLE) -> BOOL,
    GetCursorPos: unsafe extern "system" fn(*mut POINT) -> BOOL,
    LoadIconW: unsafe extern "system" fn(HANDLE, *const u16) -> HANDLE,
    LoadCursorW: unsafe extern "system" fn(HANDLE, *const u16) -> HANDLE,
    DestroyIcon: unsafe extern "system" fn(HANDLE) -> BOOL,
    SendMessageW: unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
    PostMessageW: unsafe extern "system" fn(HWND, u32, usize, isize) -> BOOL,
    ChangeWindowMessageFilterEx: unsafe extern "system" fn(HWND, u32, u32, *mut c_void) -> BOOL,
    RegisterWindowMessageW: unsafe extern "system" fn(*const u16) -> u32,
    GetSystemMetrics: unsafe extern "system" fn(i32) -> i32,
    SetTimer: unsafe extern "system" fn(HWND, usize, u32, *const c_void) -> usize,
    Shell_NotifyIconW: unsafe extern "system" fn(u32, *const NOTIFYICONDATAW) -> BOOL,
    BeginPaint: unsafe extern "system" fn(HWND, *mut PAINTSTRUCT) -> HANDLE,
    EndPaint: unsafe extern "system" fn(HWND, *const PAINTSTRUCT) -> BOOL,
    GetClientRect: unsafe extern "system" fn(HWND, *mut RECT) -> BOOL,
    InvalidateRect: unsafe extern "system" fn(HWND, *const RECT, BOOL) -> BOOL,
    SetWindowPos: unsafe extern "system" fn(HWND, HWND, i32, i32, i32, i32, u32) -> BOOL,
    SetWindowTextW: unsafe extern "system" fn(HWND, *const u16) -> BOOL,
    TrackMouseEvent: unsafe extern "system" fn(*mut TRACKMOUSEEVENT) -> BOOL,
    MonitorFromPoint: unsafe extern "system" fn(POINT, u32) -> HANDLE,
    GetMonitorInfoW: unsafe extern "system" fn(HANDLE, *mut MONITORINFO) -> BOOL,
    ClientToScreen: unsafe extern "system" fn(HWND, *mut POINT) -> BOOL,
    AdjustWindowRectEx: unsafe extern "system" fn(*mut RECT, u32, BOOL, u32) -> BOOL,
    GetWindowRect: unsafe extern "system" fn(HWND, *mut RECT) -> BOOL,
    // Windows 10 1607+ (없으면 96 DPI로 동작)
    GetDpiForWindow: Option<unsafe extern "system" fn(HWND) -> u32>,
    GetSystemMetricsForDpi: Option<unsafe extern "system" fn(i32, u32) -> i32>,
    SetProcessDpiAwarenessContext: Option<unsafe extern "system" fn(isize) -> BOOL>,
    AdjustWindowRectExForDpi: Option<unsafe extern "system" fn(*mut RECT, u32, BOOL, u32, u32) -> BOOL>,
    CreateCompatibleDC: unsafe extern "system" fn(HANDLE) -> HANDLE,
    CreateCompatibleBitmap: unsafe extern "system" fn(HANDLE, i32, i32) -> HANDLE,
    SelectObject: unsafe extern "system" fn(HANDLE, HANDLE) -> HANDLE,
    BitBlt: unsafe extern "system" fn(HANDLE, i32, i32, i32, i32, HANDLE, i32, i32, u32) -> BOOL,
    DeleteDC: unsafe extern "system" fn(HANDLE) -> BOOL,
    DeleteObject: unsafe extern "system" fn(HANDLE) -> BOOL,
    _dlls: [Dll; 3],
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let u = Dll::load("user32.dll")?;
        let s = Dll::load("shell32.dll")?;
        let g = Dll::load("gdi32.dll")?;
        Some(Api {
            RegisterClassExW: u.sym("RegisterClassExW")?,
            CreateWindowExW: u.sym("CreateWindowExW")?,
            DefWindowProcW: u.sym("DefWindowProcW")?,
            DestroyWindow: u.sym("DestroyWindow")?,
            GetMessageW: u.sym("GetMessageW")?,
            TranslateMessage: u.sym("TranslateMessage")?,
            DispatchMessageW: u.sym("DispatchMessageW")?,
            PostQuitMessage: u.sym("PostQuitMessage")?,
            ShowWindow: u.sym("ShowWindow")?,
            SetForegroundWindow: u.sym("SetForegroundWindow")?,
            CreatePopupMenu: u.sym("CreatePopupMenu")?,
            AppendMenuW: u.sym("AppendMenuW")?,
            TrackPopupMenu: u.sym("TrackPopupMenu")?,
            DestroyMenu: u.sym("DestroyMenu")?,
            GetCursorPos: u.sym("GetCursorPos")?,
            LoadIconW: u.sym("LoadIconW")?,
            LoadCursorW: u.sym("LoadCursorW")?,
            DestroyIcon: u.sym("DestroyIcon")?,
            SendMessageW: u.sym("SendMessageW")?,
            PostMessageW: u.sym("PostMessageW")?,
            ChangeWindowMessageFilterEx: u.sym("ChangeWindowMessageFilterEx")?,
            RegisterWindowMessageW: u.sym("RegisterWindowMessageW")?,
            GetSystemMetrics: u.sym("GetSystemMetrics")?,
            SetTimer: u.sym("SetTimer")?,
            Shell_NotifyIconW: s.sym("Shell_NotifyIconW")?,
            BeginPaint: u.sym("BeginPaint")?,
            EndPaint: u.sym("EndPaint")?,
            GetClientRect: u.sym("GetClientRect")?,
            InvalidateRect: u.sym("InvalidateRect")?,
            SetWindowPos: u.sym("SetWindowPos")?,
            SetWindowTextW: u.sym("SetWindowTextW")?,
            TrackMouseEvent: u.sym("TrackMouseEvent")?,
            MonitorFromPoint: u.sym("MonitorFromPoint")?,
            GetMonitorInfoW: u.sym("GetMonitorInfoW")?,
            ClientToScreen: u.sym("ClientToScreen")?,
            AdjustWindowRectEx: u.sym("AdjustWindowRectEx")?,
            GetWindowRect: u.sym("GetWindowRect")?,
            GetDpiForWindow: u.sym("GetDpiForWindow"),
            GetSystemMetricsForDpi: u.sym("GetSystemMetricsForDpi"),
            SetProcessDpiAwarenessContext: u.sym("SetProcessDpiAwarenessContext"),
            AdjustWindowRectExForDpi: u.sym("AdjustWindowRectExForDpi"),
            CreateCompatibleDC: g.sym("CreateCompatibleDC")?,
            CreateCompatibleBitmap: g.sym("CreateCompatibleBitmap")?,
            SelectObject: g.sym("SelectObject")?,
            BitBlt: g.sym("BitBlt")?,
            DeleteDC: g.sym("DeleteDC")?,
            DeleteObject: g.sym("DeleteObject")?,
            _dlls: [u, s, g],
        })
    })
    .as_ref()
}

// 메시지 / 상수
const WM_NULL: u32 = 0x0000;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETTINGCHANGE: u32 = 0x001A;
const WM_SETICON: u32 = 0x0080;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_NCHITTEST: u32 = 0x0084;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const HWND_TOPMOST: HWND = -1isize as HWND;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_SHOWWINDOW: u32 = 0x40;
const WM_APP_TRAY: u32 = 0x8000 + 1;
/// wParam 0 = 모니터, 1 = 설정
const WM_APP_OPEN: u32 = 0x8000 + 2;
const MSGFLT_ALLOW: u32 = 1;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_TOPMOST: u32 = 0x8;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;
const MF_STRING: u32 = 0;
const MF_CHECKED: u32 = 0x8;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RETURNCMD: u32 = 0x0100;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TME_LEAVE: u32 = 2;
const SRCCOPY: u32 = 0x00CC_0020;
const VK_ESCAPE: usize = 0x1B;
const SM_CXSMICON: i32 = 49;
const IDI_APPLICATION: usize = 32512;
const IDC_ARROW: usize = 32512;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
const SETTINGS_STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
const MENU_MONITOR: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_EXIT: usize = 3;

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static FLY_HWND: AtomicIsize = AtomicIsize::new(0);
static SET_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);
/// 사용자가 끌어서 옮긴 모니터 창 위치 (이번 실행 동안 유지)
static FLY_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);

// ---------------------------------------------------------------- 센서 스레드와 공유하는 상태

/// 패널 연결 상태 (패널 스레드가 갱신)
pub static PANEL_CONNECTED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GpuState {
    Off = 0,
    On = 1,
    Missing = 2,
}
static GPU_STATE: AtomicU8 = AtomicU8::new(0);
static GPU_NAME: Mutex<String> = Mutex::new(String::new());
pub fn set_gpu_state(s: GpuState, name: &str) {
    GPU_STATE.store(s as u8, Ordering::Relaxed);
    if let Ok(mut n) = GPU_NAME.lock() {
        if n.as_str() != name {
            *n = name.to_string();
        }
    }
}
fn gpu_name() -> String {
    GPU_NAME.lock().map(|n| n.clone()).unwrap_or_default()
}
fn gpu_state() -> GpuState {
    match GPU_STATE.load(Ordering::Relaxed) {
        1 => GpuState::On,
        2 => GpuState::Missing,
        _ => GpuState::Off,
    }
}

static LATEST: Mutex<Option<Readings>> = Mutex::new(None);
/// 센서 스레드가 새 측정값을 올린다 (모니터 창, 트레이 아이콘용).
pub fn publish(r: Readings) {
    if let Ok(mut g) = LATEST.lock() {
        *g = Some(r);
    }
}
fn latest() -> Readings {
    LATEST.lock().ok().and_then(|g| *g).unwrap_or_default()
}

// ---------------------------------------------------------------- 표시 형식

fn temp_parts(celsius: f64) -> (String, &'static str) {
    if settings::fahrenheit() {
        (format!("{:.0}", celsius * 9.0 / 5.0 + 32.0), "°F")
    } else {
        (format!("{celsius:.0}"), "°C")
    }
}

fn grouped(v: f64) -> String {
    let s = format!("{:.0}", v.max(0.0));
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

// ---------------------------------------------------------------- 공통: 그리기, 마우스

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Close,
    Gear,
    GpuCard,
    Lang(Lang),
    Fahrenheit(bool),
    Cpu(CpuField),
    FanMenu,
    PumpMenu,
    Gpu,
}

type Hits = Vec<(RectF, Act)>;

struct Ui {
    hits: Hits,
    hover: Option<Act>,
    tracking: bool,
    scale: f32,
}

impl Ui {
    const fn new() -> Ui {
        Ui { hits: Vec::new(), hover: None, tracking: false, scale: 1.0 }
    }
    fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let s = self.scale.max(0.5);
        self.hits.iter().rev().find(|(r, _)| r.contains(x / s, y / s)).map(|h| h.1)
    }
    fn rect_of(&self, a: Act) -> Option<RectF> {
        self.hits.iter().find(|h| h.1 == a).map(|h| h.0)
    }
}

thread_local! {
    static FLY: RefCell<Ui> = const { RefCell::new(Ui::new()) };
    static SET: RefCell<Ui> = const { RefCell::new(Ui::new()) };
}

type DrawFn = fn(&Canvas, &Theme, &mut Hits, Option<Act>, f32, f32);

unsafe fn dpi_scale(api: &Api, hwnd: HWND) -> f32 {
    let dpi = api.GetDpiForWindow.map(|f| f(hwnd)).filter(|&d| d > 0).unwrap_or(96);
    dpi as f32 / 96.0
}

/// 메모리 DC에 그린 뒤 한 번에 복사 (깜빡임 없음).
unsafe fn paint(api: &Api, hwnd: HWND, ui: &RefCell<Ui>, draw: DrawFn) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = (api.BeginPaint)(hwnd, &mut ps);
    let mut rc = RECT::default();
    (api.GetClientRect)(hwnd, &mut rc);
    let (w, h) = (rc.r - rc.l, rc.b - rc.t);
    if w > 0 && h > 0 {
        let mem = (api.CreateCompatibleDC)(hdc);
        let bmp = (api.CreateCompatibleBitmap)(hdc, w, h);
        let old = (api.SelectObject)(mem, bmp);
        let scale = dpi_scale(api, hwnd);
        let t = gfx::theme();
        if let Some(c) = Canvas::from_hdc(mem, scale) {
            c.clear(t.bg);
            let mut u = ui.borrow_mut();
            u.scale = scale;
            let hover = u.hover;
            u.hits.clear();
            draw(&c, &t, &mut u.hits, hover, w as f32 / scale, h as f32 / scale);
        }
        (api.BitBlt)(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        (api.SelectObject)(mem, old);
        (api.DeleteObject)(bmp);
        (api.DeleteDC)(mem);
    }
    (api.EndPaint)(hwnd, &ps);
}

unsafe fn redraw(api: &Api, hwnd: HWND) {
    (api.InvalidateRect)(hwnd, std::ptr::null(), 0);
}

/// 마우스 이동/이탈로 hover를 갱신하고, 버튼을 떼면 눌린 항목을 돌려준다.
unsafe fn mouse(api: &Api, hwnd: HWND, ui: &RefCell<Ui>, msg: u32, lp: isize) -> Option<Act> {
    let x = (lp & 0xFFFF) as i16 as f32;
    let y = ((lp >> 16) & 0xFFFF) as i16 as f32;
    let mut u = ui.borrow_mut();
    match msg {
        WM_MOUSEMOVE => {
            if !u.tracking {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                (api.TrackMouseEvent)(&mut tme);
                u.tracking = true;
            }
            let h = u.hit(x, y);
            if h != u.hover {
                u.hover = h;
                redraw(api, hwnd);
            }
            None
        }
        WM_MOUSELEAVE => {
            u.tracking = false;
            if u.hover.take().is_some() {
                redraw(api, hwnd);
            }
            None
        }
        WM_LBUTTONUP => u.hit(x, y),
        _ => None,
    }
}

unsafe fn work_area(api: &Api, pt: POINT) -> RECT {
    let mon = (api.MonitorFromPoint)(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if (api.GetMonitorInfoW)(mon, &mut mi) == 0 {
        return RECT { l: 0, t: 0, r: (api.GetSystemMetrics)(0), b: (api.GetSystemMetrics)(1) };
    }
    mi.rcWork
}

fn clamp_i(v: i32, lo: i32, hi: i32) -> i32 {
    v.min(hi).max(lo)
}

// ---------------------------------------------------------------- 트레이

struct TrayState {
    added: bool,
    key: String,
    icon: HANDLE,
}

thread_local! {
    static TRAY: RefCell<TrayState> = const { RefCell::new(TrayState { added: false, key: String::new(), icon: std::ptr::null_mut() }) };
}

unsafe fn notify(api: &Api, hwnd: HWND, op: u32, icon: HANDLE, tip: &str) -> bool {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    nid.hIcon = icon;
    for (i, c) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = c;
    }
    (api.Shell_NotifyIconW)(op, &nid) != 0
}

/// 트레이 아이콘: CPU 온도 게이지 + 숫자. 바뀐 게 있거나 아직 등록되지 않았을 때만 갱신한다.
unsafe fn update_tray(api: &Api, hwnd: HWND, force: bool) {
    let r = latest();
    let t = settings::text();
    let connected = PANEL_CONNECTED.load(Ordering::Relaxed);
    let has = r.cpu_temp > 0.0;
    let (num, unit) = temp_parts(r.cpu_temp);
    let color = gfx::temp_color(&gfx::DARK, r.cpu_temp);
    let mut tip = t.app.to_string();
    if has {
        tip += &format!(" · CPU {num}{unit}");
    }
    if !connected {
        tip += &format!("\n{}", t.disconnected);
    }
    // 작업 표시줄이 있는 모니터의 DPI에 맞는 크기
    let size = match (api.GetSystemMetricsForDpi, api.GetDpiForWindow) {
        (Some(m), Some(d)) => m(SM_CXSMICON, d(hwnd)),
        _ => (api.GetSystemMetrics)(SM_CXSMICON),
    }
    .max(16);
    let key = format!("{}|{color:x}|{size}|{tip}", if has { num.as_str() } else { "" });
    if !force && TRAY.with(|s| { let s = s.borrow(); s.added && s.key == key }) {
        return;
    }
    let mut icon = gfx::make_icon(size, (r.cpu_temp / 100.0) as f32, color, has.then_some(num.as_str()));
    let generated = !icon.is_null();
    if !generated {
        icon = (api.LoadIconW)(std::ptr::null_mut(), IDI_APPLICATION as *const u16);
    }
    // Shell_NotifyIconW는 탐색기와 교차 프로세스로 통신하는 동안 보낸 메시지를 처리할 수 있으므로
    // TRAY를 빌린 채로 부르지 않는다. 탐색기가 바쁘면 성공해도 FALSE를 줄 수 있어 MODIFY를 먼저 시도한다.
    let ok = notify(api, hwnd, NIM_MODIFY, icon, &tip) || notify(api, hwnd, NIM_ADD, icon, &tip);
    let old = TRAY.with(|s| {
        let mut s = s.borrow_mut();
        s.added = ok;
        s.key = if ok { key } else { String::new() };
        std::mem::replace(&mut s.icon, if generated { icon } else { std::ptr::null_mut() })
    });
    if !old.is_null() {
        (api.DestroyIcon)(old);
    }
}

unsafe fn tray_menu(api: &Api, hwnd: HWND) {
    let t = settings::text();
    gfx::menu_theme(gfx::theme().dark);
    let m = (api.CreatePopupMenu)();
    (api.AppendMenuW)(m, MF_STRING, MENU_MONITOR, wide(t.menu_monitor).as_ptr());
    (api.AppendMenuW)(m, MF_STRING, MENU_SETTINGS, wide(t.menu_settings).as_ptr());
    (api.AppendMenuW)(m, MF_SEPARATOR, 0, std::ptr::null());
    (api.AppendMenuW)(m, MF_STRING, MENU_EXIT, wide(t.menu_exit).as_ptr());
    let mut pt = POINT::default();
    (api.GetCursorPos)(&mut pt);
    (api.SetForegroundWindow)(hwnd);
    let cmd = (api.TrackPopupMenu)(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
    (api.DestroyMenu)(m);
    (api.PostMessageW)(hwnd, WM_NULL, 0, 0); // 메뉴가 제대로 닫히도록 (KB135788)
    match cmd as usize {
        MENU_MONITOR => open_monitor(api),
        MENU_SETTINGS => open_settings(api),
        MENU_EXIT => {
            notify(api, hwnd, NIM_DELETE, std::ptr::null_mut(), "");
            (api.PostQuitMessage)(0);
        }
        _ => {}
    }
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(api) = api() else { return 0 };
    match msg {
        WM_APP_TRAY => {
            match lp as u32 & 0xFFFF {
                WM_LBUTTONUP => open_monitor(api),
                WM_RBUTTONUP => tray_menu(api, hwnd),
                _ => {}
            }
            0
        }
        WM_APP_OPEN => {
            if wp == 1 {
                open_settings(api)
            } else {
                open_monitor(api)
            }
            0
        }
        WM_TIMER => {
            update_tray(api, hwnd, false);
            0
        }
        _ => {
            // 탐색기 재시작 시 아이콘 다시 등록
            let tc = TASKBAR_CREATED.load(Ordering::Relaxed);
            if tc != 0 && msg == tc as u32 {
                // 아이콘 갱신 도중(보낸 메시지로) 들어왔다면 끝난 뒤 다시 처리한다
                if TRAY.with(|s| s.try_borrow_mut().map(|mut s| s.added = false).is_err()) {
                    (api.PostMessageW)(hwnd, msg, wp, lp);
                    return 0;
                }
                update_tray(api, hwnd, true);
                return 0;
            }
            (api.DefWindowProcW)(hwnd, msg, wp, lp)
        }
    }
}

// ---------------------------------------------------------------- 모니터링 플라이아웃

const FLY_W: f32 = 360.0;
const FLY_H: f32 = 400.0;

unsafe fn close_monitor(api: &Api) {
    let h = FLY_HWND.load(Ordering::Relaxed);
    if h != 0 {
        (api.DestroyWindow)(h as HWND);
    }
}

/// 맨 앞으로 올리고 포커스를 준다.
unsafe fn bring_front(api: &Api, hwnd: HWND) {
    (api.SetWindowPos)(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
    (api.ShowWindow)(hwnd, SW_RESTORE);
    (api.SetForegroundWindow)(hwnd);
}

/// 모니터 창을 연다. 이미 열려 있으면 맨 앞으로. 닫기 버튼을 누르기 전에는 닫히지 않는다.
unsafe fn open_monitor(api: &Api) {
    let h = FLY_HWND.load(Ordering::Relaxed);
    if h != 0 {
        bring_front(api, h as HWND);
        return;
    }
    let mut pt = POINT::default();
    (api.GetCursorPos)(&mut pt);
    let saved = FLY_POS.lock().ok().and_then(|p| *p);
    let anchor = saved.map_or(pt, |(x, y)| POINT { x, y });
    let hwnd = (api.CreateWindowExW)(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        wide("jonsbo-monitor").as_ptr(),
        wide(settings::text().app).as_ptr(),
        WS_POPUP,
        anchor.x, anchor.y, 1, 1,
        std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
    );
    if hwnd.is_null() {
        return;
    }
    FLY_HWND.store(hwnd as isize, Ordering::Relaxed);
    gfx::style_window(hwnd, &gfx::theme(), false);
    // 그 모니터의 DPI로 크기를 정한다. 처음에는 트레이 쪽 작업 영역 안, 옮긴 적이 있으면 그 자리.
    let s = dpi_scale(api, hwnd);
    let (w, h) = ((FLY_W * s).round() as i32, (FLY_H * s).round() as i32);
    let wa = work_area(api, anchor);
    let m = (12.0 * s) as i32;
    let (x, y) = match saved {
        Some((x, y)) => (clamp_i(x, wa.l, wa.r - w), clamp_i(y, wa.t, wa.b - h)),
        None => {
            let x = clamp_i(pt.x - w / 2, wa.l + m, wa.r - w - m);
            let y = if pt.y >= wa.b {
                wa.b - h - m
            } else if pt.y < wa.t {
                wa.t + m
            } else {
                clamp_i(pt.y - h / 2, wa.t + m, wa.b - h - m)
            };
            (x, y)
        }
    };
    (api.SetWindowPos)(hwnd, HWND_TOPMOST, x, y, w, h, 0);
    (api.SetTimer)(hwnd, 1, 1000, std::ptr::null());
    bring_front(api, hwnd);
}

fn draw_monitor(c: &Canvas, t: &Theme, hits: &mut Hits, hover: Option<Act>, w: f32, _h: f32) {
    let tx = settings::text();
    let r = latest();

    // 머리글: 로고 링, 이름, 패널 연결 상태, 설정 버튼
    let logo = RectF::new(18.0, 19.0, 24.0, 24.0);
    c.arc(logo, 135.0, 270.0, t.track, 3.5);
    c.arc(logo, 135.0, 190.0, t.accent, 3.5);
    c.text(tx.app, RectF::new(52.0, 13.0, 200.0, 22.0), font(Face::Strong, 15.0), t.text, Align::Left);
    let connected = PANEL_CONNECTED.load(Ordering::Relaxed);
    c.ellipse(RectF::new(53.0, 40.5, 7.0, 7.0), if connected { t.ok } else { t.text3 });
    let status = if connected { tx.connected } else { tx.disconnected };
    c.text(status, RectF::new(65.0, 35.0, 200.0, 18.0), font(Face::Text, 12.0), t.text2, Align::Left);
    let close = RectF::new(w - 12.0 - 36.0, 15.0, 36.0, 36.0);
    let gear = RectF::new(close.x - 4.0 - 36.0, 15.0, 36.0, 36.0);
    if hover == Some(Act::Gear) {
        c.fill_round(gear, 6.0, t.control_hover);
    }
    c.text("\u{E713}", gear, font(Face::Icon, 16.0), t.text, Align::Center);
    let close_hover = hover == Some(Act::Close);
    if close_hover {
        c.fill_round(close, 6.0, 0xFFC4_2B1C); // Windows 닫기 버튼 빨강
    }
    c.text("\u{E8BB}", close, font(Face::Icon, 12.0), if close_hover { 0xFFFF_FFFF } else { t.text }, Align::Center);
    hits.push((gear, Act::Gear));
    hits.push((close, Act::Close));

    // CPU / GPU 게이지 카드
    let top = 66.0;
    let cw = (w - 32.0 - 12.0) / 2.0;
    let ch = 206.0;
    let cpu = RectF::new(16.0, top, cw, ch);
    let gpu = RectF::new(16.0 + cw + 12.0, top, cw, ch);
    // 0은 "읽지 못함" (예: 범용 GPU 경로의 전력)
    let pct = |v: f64| format!("{v:.0}%");
    let watt = |v: f64| if v > 0.0 { format!("{v:.1} W") } else { "—".to_string() };
    let ghz = |v: f64| if v > 0.0 { format!("{:.2} GHz", v / 1000.0) } else { "—".to_string() };
    gauge_card(c, t, cpu, "CPU", "", Gauge::Temp(r.cpu_temp), &[(tx.load, pct(r.cpu_load)), (tx.power, watt(r.cpu_power)), (tx.clock, ghz(r.cpu_clock))], false);
    match gpu_state() {
        GpuState::On => {
            let name = gpu_name();
            gauge_card(c, t, gpu, "GPU", &short_gpu_name(&name), Gauge::Temp(r.gpu_temp), &[(tx.load, pct(r.gpu_load)), (tx.power, watt(r.gpu_power)), (tx.clock, ghz(r.gpu_clock))], false)
        }
        GpuState::Missing => gauge_card(c, t, gpu, "GPU", "", Gauge::Off(tx.gpu_none, tx.gpu_none_hint), &[], false),
        GpuState::Off => {
            gauge_card(c, t, gpu, "GPU", "", Gauge::Off(tx.off, tx.gpu_off_hint), &[], hover == Some(Act::GpuCard));
            hits.push((gpu, Act::GpuCard));
        }
    }

    // 팬 / 펌프 / 메모리 타일
    let ty = top + ch + 12.0;
    let tw = (w - 32.0 - 20.0) / 3.0;
    let th = 96.0;
    let fans = settings::fans();
    let fan_tile = |x: f32, label: &str, ch: Option<usize>, rpm: f64| {
        let name = ch.and_then(|i| fans.get(i)).map(|f| f.0.as_str());
        let (value, sub) = if fans.is_empty() {
            (None, tx.no_superio)
        } else {
            match name {
                Some(n) => (Some(grouped(rpm)), n),
                None => (None, tx.not_shown),
            }
        };
        tile(c, t, RectF::new(x, ty, tw, th), label, value, "RPM", sub, None);
    };
    fan_tile(16.0, tx.fan, settings::fan_channel(), r.fan_rpm);
    fan_tile(16.0 + tw + 10.0, tx.pump, settings::pump_channel(), r.pump_rpm);
    tile(c, t, RectF::new(16.0 + 2.0 * (tw + 10.0), ty, tw, th), tx.memory, Some(format!("{:.0}", r.mem_load)), "%", "", Some(r.mem_load / 100.0));
}

enum Gauge<'a> {
    Temp(f64),
    /// (가운데 글자, 아래 안내)
    Off(&'a str, &'a str),
}

/// "NVIDIA GeForce RTX 4070" → "RTX 4070", "AMD Radeon RX 7800 XT" → "RX 7800 XT"
fn short_gpu_name(n: &str) -> String {
    let mut s = n.to_string();
    for p in ["NVIDIA ", "GeForce ", "AMD ", "Radeon(TM) ", "Radeon ", "Intel(R) ", "Intel "] {
        if let Some(rest) = s.strip_prefix(p) {
            s = rest.to_string();
        }
    }
    s.replace("(R)", "").replace("(TM)", "").trim().to_string()
}

#[allow(clippy::too_many_arguments)]
fn gauge_card(c: &Canvas, t: &Theme, rc: RectF, title: &str, sub: &str, g: Gauge, rows: &[(&str, String)], hover: bool) {
    c.card(rc, 8.0, if hover { t.control } else { t.card }, t.stroke);
    c.text(title, RectF::new(rc.x + 14.0, rc.y + 10.0, 40.0, 20.0), font(Face::Strong, 13.0), t.text2, Align::Left);
    if !sub.is_empty() {
        c.text(sub, RectF::new(rc.x + 50.0, rc.y + 10.0, rc.w - 64.0, 20.0), font(Face::Text, 11.0), t.text3, Align::Right);
    }
    let d = 104.0;
    let sw = 8.0;
    let ring = RectF::new(rc.x + (rc.w - d) / 2.0, rc.y + 34.0, d, d);
    let arc = ring.inset(sw / 2.0);
    let cy = ring.y + d / 2.0;
    c.arc(arc, 135.0, 270.0, t.track, sw);
    match g {
        Gauge::Temp(celsius) if celsius <= 0.0 => {
            c.text("—", RectF::new(ring.x, cy - 20.0, d, 40.0), font(Face::Num, 30.0), t.text3, Align::Center);
        }
        Gauge::Temp(celsius) => {
            c.arc(arc, 135.0, 270.0 * (celsius / 100.0).clamp(0.0, 1.0) as f32, gfx::temp_color(t, celsius), sw);
            let (num, unit) = temp_parts(celsius);
            let nf = font(Face::Num, 30.0);
            let uf = font(Face::Num, 13.0);
            let nw = c.measure(&num, nf);
            let uw = c.measure(unit, uf);
            let x0 = ring.x + (d - nw - uw - 2.0) / 2.0;
            c.text(&num, RectF::new(x0, cy - 22.0, nw + 4.0, 40.0), nf, t.text, Align::Left);
            c.text(unit, RectF::new(x0 + nw + 2.0, cy - 17.0, uw + 4.0, 18.0), uf, t.text2, Align::Left);
        }
        Gauge::Off(big, hint) => {
            c.text(big, RectF::new(ring.x, cy - 12.0, d, 24.0), font(Face::Strong, 15.0), t.text3, Align::Center);
            c.text(hint, RectF::new(rc.x + 8.0, rc.y + 154.0, rc.w - 16.0, 20.0), font(Face::Text, 12.0), t.text3, Align::Center);
        }
    }
    for (i, (k, v)) in rows.iter().enumerate() {
        let y = rc.y + 142.0 + i as f32 * 20.0;
        c.text(k, RectF::new(rc.x + 14.0, y, 70.0, 20.0), font(Face::Text, 12.0), t.text2, Align::Left);
        c.text(v, RectF::new(rc.x + 14.0, y, rc.w - 28.0, 20.0), font(Face::Num, 12.5), t.text, Align::Right);
    }
}

#[allow(clippy::too_many_arguments)]
fn tile(c: &Canvas, t: &Theme, rc: RectF, label: &str, value: Option<String>, unit: &str, sub: &str, bar: Option<f64>) {
    c.card(rc, 8.0, t.card, t.stroke);
    c.text(label, RectF::new(rc.x + 12.0, rc.y + 10.0, rc.w - 24.0, 18.0), font(Face::Text, 12.0), t.text2, Align::Left);
    let nf = font(Face::Num, 22.0);
    match value {
        Some(v) => {
            let nw = c.measure(&v, nf);
            c.text(&v, RectF::new(rc.x + 12.0, rc.y + 30.0, nw + 4.0, 32.0), nf, t.text, Align::Left);
            c.text(unit, RectF::new(rc.x + 12.0 + nw + 3.0, rc.y + 38.0, 40.0, 20.0), font(Face::Num, 11.0), t.text3, Align::Left);
        }
        None => c.text("—", RectF::new(rc.x + 12.0, rc.y + 30.0, 40.0, 32.0), nf, t.text3, Align::Left),
    }
    match bar {
        Some(b) => {
            let track = RectF::new(rc.x + 12.0, rc.y + 72.0, rc.w - 24.0, 4.0);
            c.fill_round(track, 2.0, t.track);
            let b = b.clamp(0.0, 1.0) as f32;
            if b > 0.0 {
                let color = if b >= 0.85 { t.warm } else { t.accent };
                c.fill_round(RectF::new(track.x, track.y, (track.w * b).max(4.0), track.h), 2.0, color);
            }
        }
        None => c.text(sub, RectF::new(rc.x + 12.0, rc.y + 66.0, rc.w - 24.0, 18.0), font(Face::Text, 11.0), t.text3, Align::Left),
    }
}

/// 머리글(버튼 제외)을 끌어서 창을 옮길 수 있게 한다.
unsafe fn monitor_hittest(api: &Api, hwnd: HWND, lp: isize) -> isize {
    let mut rc = RECT::default();
    (api.GetWindowRect)(hwnd, &mut rc);
    let s = dpi_scale(api, hwnd);
    let x = ((lp & 0xFFFF) as i16 as i32 - rc.l) as f32 / s;
    let y = (((lp >> 16) & 0xFFFF) as i16 as i32 - rc.t) as f32 / s;
    let on_button = FLY.with(|u| u.borrow().hits.iter().any(|(r, a)| matches!(a, Act::Gear | Act::Close) && r.contains(x, y)));
    if y < 60.0 && !on_button {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn monitor_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(api) = api() else { return 0 };
    match msg {
        WM_PAINT => {
            FLY.with(|u| paint(api, hwnd, u, draw_monitor));
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => monitor_hittest(api, hwnd, lp),
        WM_TIMER => {
            redraw(api, hwnd);
            0
        }
        // 끈 뒤 위치 기억
        WM_EXITSIZEMOVE => {
            let mut rc = RECT::default();
            (api.GetWindowRect)(hwnd, &mut rc);
            if let Ok(mut p) = FLY_POS.lock() {
                *p = Some((rc.l, rc.t));
            }
            0
        }
        // 배율이 바뀌면(다른 모니터로 끌어 옮김 등) 제안된 크기로 맞춘다
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            (api.SetWindowPos)(hwnd, std::ptr::null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER | SWP_NOACTIVATE);
            redraw(api, hwnd);
            0
        }
        WM_SETTINGCHANGE => {
            gfx::style_window(hwnd, &gfx::theme(), false);
            redraw(api, hwnd);
            0
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP => {
            match FLY.with(|u| mouse(api, hwnd, u, msg, lp)) {
                Some(Act::Close) => close_monitor(api),
                Some(Act::Gear | Act::GpuCard) => open_settings(api),
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            FLY_HWND.store(0, Ordering::Relaxed);
            FLY.with(|u| *u.borrow_mut() = Ui::new());
            0
        }
        _ => (api.DefWindowProcW)(hwnd, msg, wp, lp),
    }
}

// ---------------------------------------------------------------- 설정 창

const SET_W: f32 = 500.0;
const ROW_H: f32 = 64.0;
const ROW_GAP: f32 = 4.0;
const SECTION_H: f32 = 36.0;
const SET_H: f32 = 16.0 + 2.0 * (SECTION_H + 3.0 * ROW_H + 2.0 * ROW_GAP) + 16.0 + 44.0;

fn brand_icons() -> (HANDLE, HANDLE) {
    static ICONS: OnceLock<(usize, usize)> = OnceLock::new();
    let (a, b) = *ICONS.get_or_init(|| {
        let accent = gfx::DARK.accent;
        (gfx::make_icon(16, 0.72, accent, None) as usize, gfx::make_icon(32, 0.72, accent, None) as usize)
    });
    (a as HANDLE, b as HANDLE)
}

unsafe fn open_settings(api: &Api) {
    let h = SET_HWND.load(Ordering::Relaxed);
    if h != 0 {
        (api.ShowWindow)(h as HWND, SW_RESTORE);
        (api.SetForegroundWindow)(h as HWND);
        return;
    }
    let mut pt = POINT::default();
    (api.GetCursorPos)(&mut pt);
    let hwnd = (api.CreateWindowExW)(
        0,
        wide("jonsbo-settings").as_ptr(),
        wide(settings::text().settings_title).as_ptr(),
        SETTINGS_STYLE,
        pt.x, pt.y, 1, 1, // 커서가 있는 모니터의 DPI를 받도록 작게 만든 뒤 크기를 잡는다
        std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
    );
    if hwnd.is_null() {
        return;
    }
    SET_HWND.store(hwnd as isize, Ordering::Relaxed);
    let (small, big) = brand_icons();
    (api.SendMessageW)(hwnd, WM_SETICON, 0, small as isize);
    (api.SendMessageW)(hwnd, WM_SETICON, 1, big as isize);
    gfx::style_window(hwnd, &gfx::theme(), true);

    // 클라이언트 영역 = 논리 크기 × DPI 배율, 커서가 있는 모니터 가운데
    let s = dpi_scale(api, hwnd);
    let mut rc = RECT { l: 0, t: 0, r: (SET_W * s).round() as i32, b: (SET_H * s).round() as i32 };
    match api.AdjustWindowRectExForDpi {
        Some(f) => f(&mut rc, SETTINGS_STYLE, 0, 0, (s * 96.0) as u32),
        None => (api.AdjustWindowRectEx)(&mut rc, SETTINGS_STYLE, 0, 0),
    };
    let (w, h) = (rc.r - rc.l, rc.b - rc.t);
    let wa = work_area(api, pt);
    let x = wa.l + ((wa.r - wa.l) - w) / 2;
    let y = (wa.t + ((wa.b - wa.t) - h) / 2).max(wa.t);
    (api.SetWindowPos)(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    (api.SetTimer)(hwnd, 1, 1000, std::ptr::null()); // 드롭다운의 RPM 갱신
    (api.ShowWindow)(hwnd, SW_SHOW);
    (api.SetForegroundWindow)(hwnd);
}

fn draw_settings(c: &Canvas, t: &Theme, hits: &mut Hits, hover: Option<Act>, w: f32, h: f32) {
    let tx = settings::text();
    let right = w - 32.0;
    let mut y = 16.0;

    let section = |y: f32, title: &str| {
        c.text(title, RectF::new(18.0, y, w - 36.0, SECTION_H - 8.0), font(Face::Strong, 14.0), t.text, Align::Left);
    };
    let row = |y: f32, title: &str, desc: &str| {
        c.card(RectF::new(16.0, y, w - 32.0, ROW_H), 6.0, t.card, t.stroke);
        c.text(title, RectF::new(32.0, y + 12.0, w * 0.5, 20.0), font(Face::Text, 14.0), t.text, Align::Left);
        c.text(desc, RectF::new(32.0, y + 34.0, w - 32.0 - 16.0 - 250.0, 18.0), font(Face::Text, 12.0), t.text2, Align::Left);
    };

    section(y, tx.sec_display);
    y += SECTION_H;
    row(y, tx.language, tx.language_desc);
    let ko = settings::lang() == Lang::Ko;
    segmented(c, t, hits, hover, right, y + ROW_H / 2.0, &[("한국어", Act::Lang(Lang::Ko)), ("English", Act::Lang(Lang::En))], if ko { 0 } else { 1 });
    y += ROW_H + ROW_GAP;
    row(y, tx.unit, tx.unit_desc);
    let f = settings::fahrenheit();
    segmented(c, t, hits, hover, right, y + ROW_H / 2.0, &[("°C", Act::Fahrenheit(false)), ("°F", Act::Fahrenheit(true))], f as usize);
    y += ROW_H + ROW_GAP;
    row(y, tx.cpu_field, tx.cpu_field_desc);
    let load = settings::cpu_field() == CpuField::Load;
    segmented(c, t, hits, hover, right, y + ROW_H / 2.0, &[(tx.temp, Act::Cpu(CpuField::Temp)), (tx.load, Act::Cpu(CpuField::Load))], load as usize);
    y += ROW_H + 16.0;

    section(y, tx.sec_sensors);
    y += SECTION_H;
    let fans = settings::fans();
    let channel_label = |ch: Option<usize>| -> (String, bool) {
        if fans.is_empty() {
            return (tx.no_superio.to_string(), false);
        }
        match ch.and_then(|i| fans.get(i)) {
            Some((name, Some(rpm))) => (format!("{name} · {} RPM", grouped(*rpm as f64)), true),
            Some((name, None)) => (name.clone(), true),
            None => (tx.not_shown.to_string(), true),
        }
    };
    row(y, tx.fan_row, tx.fan_desc);
    let (l, en) = channel_label(settings::fan_channel());
    dropdown(c, t, hits, hover, right, y + ROW_H / 2.0, &l, Act::FanMenu, en);
    y += ROW_H + ROW_GAP;
    row(y, tx.pump_row, tx.pump_desc);
    let (l, en) = channel_label(settings::pump_channel());
    dropdown(c, t, hits, hover, right, y + ROW_H / 2.0, &l, Act::PumpMenu, en);
    y += ROW_H + ROW_GAP;
    row(y, tx.gpu_row, tx.gpu_desc);
    toggle(c, t, hits, hover, right, y + ROW_H / 2.0, settings::gpu(), Act::Gpu, tx);

    c.text(tx.footer, RectF::new(18.0, h - 36.0, w - 36.0, 20.0), font(Face::Text, 12.0), t.text3, Align::Left);
}

#[allow(clippy::too_many_arguments)]
fn segmented(c: &Canvas, t: &Theme, hits: &mut Hits, hover: Option<Act>, right: f32, cy: f32, items: &[(&str, Act)], sel: usize) {
    let sw = 86.0;
    let x0 = right - sw * items.len() as f32;
    let outer = RectF::new(x0, cy - 16.0, sw * items.len() as f32, 32.0);
    c.fill_round(outer, 6.0, t.control);
    c.stroke_round(outer.inset(0.5), 6.0, t.stroke, 1.0);
    for (i, (label, act)) in items.iter().enumerate() {
        let seg = RectF::new(x0 + i as f32 * sw, outer.y, sw, outer.h);
        let inner = seg.inset(3.0);
        if i == sel {
            c.fill_round(inner, 4.0, t.accent);
            c.text(label, inner, font(Face::Strong, 12.5), t.on_accent, Align::Center);
        } else {
            if hover == Some(*act) {
                c.fill_round(inner, 4.0, t.control_hover);
            }
            c.text(label, inner, font(Face::Text, 12.5), t.text, Align::Center);
            hits.push((seg, *act));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dropdown(c: &Canvas, t: &Theme, hits: &mut Hits, hover: Option<Act>, right: f32, cy: f32, label: &str, act: Act, enabled: bool) {
    let rc = RectF::new(right - 220.0, cy - 16.0, 220.0, 32.0);
    let hov = enabled && hover == Some(act);
    c.fill_round(rc, 6.0, if hov { t.control_hover } else { t.control });
    c.stroke_round(rc.inset(0.5), 6.0, t.stroke, 1.0);
    c.text(label, RectF::new(rc.x + 12.0, rc.y, rc.w - 44.0, rc.h), font(Face::Text, 12.5), if enabled { t.text } else { t.text3 }, Align::Left);
    c.text("\u{E70D}", RectF::new(rc.right() - 30.0, rc.y, 20.0, rc.h), font(Face::Icon, 10.0), t.text2, Align::Center);
    if enabled {
        hits.push((rc, act));
    }
}

#[allow(clippy::too_many_arguments)]
fn toggle(c: &Canvas, t: &Theme, hits: &mut Hits, hover: Option<Act>, right: f32, cy: f32, on: bool, act: Act, tx: &settings::Text) {
    let track = RectF::new(right - 44.0, cy - 10.0, 44.0, 20.0);
    let hov = hover == Some(act);
    c.text(if on { tx.on } else { tx.off }, RectF::new(track.x - 72.0, cy - 10.0, 60.0, 20.0), font(Face::Text, 12.5), t.text, Align::Right);
    if on {
        c.fill_round(track, 10.0, t.accent);
        let d = if hov { 14.0 } else { 12.0 };
        c.ellipse(RectF::new(track.right() - 10.0 - d / 2.0, cy - d / 2.0, d, d), t.on_accent);
    } else {
        if hov {
            c.fill_round(track, 10.0, t.control_hover);
        }
        c.stroke_round(track.inset(0.5), 10.0, t.text2, 1.0);
        let d = if hov { 12.0 } else { 10.0 };
        c.ellipse(RectF::new(track.x + 10.0 - d / 2.0, cy - d / 2.0, d, d), t.text2);
    }
    hits.push((RectF::new(track.x - 76.0, cy - 16.0, 120.0, 32.0), act));
}

/// 팬/펌프 채널 고르기: 드롭다운 아래에 팝업 메뉴.
unsafe fn channel_menu(api: &Api, hwnd: HWND, act: Act) {
    let Some(rc) = SET.with(|u| u.borrow().rect_of(act)) else { return };
    let s = dpi_scale(api, hwnd);
    let tx = settings::text();
    let fans = settings::fans();
    let cur = if act == Act::FanMenu { settings::fan_channel() } else { settings::pump_channel() };
    gfx::menu_theme(gfx::theme().dark);
    let m = (api.CreatePopupMenu)();
    let check = |on: bool| if on { MF_CHECKED } else { 0 };
    (api.AppendMenuW)(m, MF_STRING | check(cur.is_none()), 1, wide(tx.not_shown).as_ptr());
    (api.AppendMenuW)(m, MF_SEPARATOR, 0, std::ptr::null());
    for (i, (name, rpm)) in fans.iter().enumerate() {
        let item = match rpm {
            Some(v) => format!("{name}\t{} RPM", grouped(*v as f64)),
            None => name.clone(),
        };
        (api.AppendMenuW)(m, MF_STRING | check(cur == Some(i)), 2 + i, wide(&item).as_ptr());
    }
    let mut pt = POINT { x: (rc.x * s) as i32, y: ((rc.bottom() + 4.0) * s) as i32 };
    (api.ClientToScreen)(hwnd, &mut pt);
    let cmd = (api.TrackPopupMenu)(m, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, std::ptr::null()) as usize;
    (api.DestroyMenu)(m);
    if cmd == 0 {
        return;
    }
    let ch = (cmd >= 2).then(|| cmd - 2);
    if act == Act::FanMenu {
        settings::set_fan_channel(ch);
    } else {
        settings::set_pump_channel(ch);
    }
}

unsafe fn settings_action(api: &Api, hwnd: HWND, act: Act) {
    match act {
        Act::Lang(l) => {
            settings::set_lang(l);
            (api.SetWindowTextW)(hwnd, wide(settings::text().settings_title).as_ptr());
        }
        Act::Fahrenheit(f) => settings::set_fahrenheit(f),
        Act::Cpu(c) => settings::set_cpu_field(c),
        Act::Gpu => settings::set_gpu(!settings::gpu()),
        Act::FanMenu | Act::PumpMenu => channel_menu(api, hwnd, act),
        Act::Close | Act::Gear | Act::GpuCard => {}
    }
    redraw(api, hwnd);
    let tray = TRAY_HWND.load(Ordering::Relaxed);
    if tray != 0 {
        update_tray(api, tray as HWND, true); // 단위/언어가 바뀌면 아이콘과 툴팁도
    }
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(api) = api() else { return 0 };
    match msg {
        WM_PAINT => {
            SET.with(|u| paint(api, hwnd, u, draw_settings));
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            redraw(api, hwnd);
            0
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP => {
            if let Some(a) = SET.with(|u| mouse(api, hwnd, u, msg, lp)) {
                settings_action(api, hwnd, a);
            }
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE => {
            (api.DestroyWindow)(hwnd);
            0
        }
        WM_SETTINGCHANGE => {
            // 라이트/다크 전환
            gfx::style_window(hwnd, &gfx::theme(), true);
            redraw(api, hwnd);
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            (api.SetWindowPos)(hwnd, std::ptr::null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, SWP_NOZORDER | SWP_NOACTIVATE);
            redraw(api, hwnd);
            0
        }
        WM_CLOSE => {
            (api.DestroyWindow)(hwnd);
            0
        }
        WM_DESTROY => {
            SET_HWND.store(0, Ordering::Relaxed);
            SET.with(|u| *u.borrow_mut() = Ui::new());
            0
        }
        _ => (api.DefWindowProcW)(hwnd, msg, wp, lp),
    }
}

// ---------------------------------------------------------------- 실행

unsafe fn register(api: &Api, name: &[u16], proc_: WndProc) {
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: proc_,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: GetModuleHandleW(std::ptr::null()),
        hIcon: std::ptr::null_mut(),
        hCursor: (api.LoadCursorW)(std::ptr::null_mut(), IDC_ARROW as *const u16),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: name.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    (api.RegisterClassExW)(&wc);
}

/// 트레이 메시지 루프. 종료 메뉴를 누르면 반환한다.
pub fn run() -> Result<(), &'static str> {
    let api = api().ok_or("user32/shell32 로드 실패")?;
    unsafe {
        // 고해상도 모니터에서 흐려지지 않도록 모니터별 DPI 인식 (창을 만들기 전에)
        if let Some(f) = api.SetProcessDpiAwarenessContext {
            f(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let tray_cls = wide("jonsbo-tray");
        register(api, &tray_cls, tray_proc);
        register(api, &wide("jonsbo-monitor"), monitor_proc);
        register(api, &wide("jonsbo-settings"), settings_proc);
        TASKBAR_CREATED.store((api.RegisterWindowMessageW)(wide("TaskbarCreated").as_ptr()) as isize, Ordering::Relaxed);

        // 보이지 않는 최상위 창 (메시지 전용 창은 TaskbarCreated 브로드캐스트를 못 받음)
        let hwnd = (api.CreateWindowExW)(
            WS_EX_TOOLWINDOW, tray_cls.as_ptr(), tray_cls.as_ptr(), 0,
            0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err("트레이 창 생성 실패");
        }
        TRAY_HWND.store(hwnd as isize, Ordering::Relaxed);
        // 관리자 권한으로 돌면 UIPI가 일반 권한 탐색기의 TaskbarCreated 브로드캐스트를 막는다.
        let tc = TASKBAR_CREATED.load(Ordering::Relaxed) as u32;
        if tc != 0 {
            (api.ChangeWindowMessageFilterEx)(hwnd, tc, MSGFLT_ALLOW, std::ptr::null_mut());
        }
        update_tray(api, hwnd, true);
        // 1초마다 아이콘 갱신. 로그온 직후 탐색기가 늦게 떠서 등록이 실패했으면 이때 다시 시도한다.
        (api.SetTimer)(hwnd, 1, 1000, std::ptr::null());
        // 화면 확인용: JONSBO_OPEN=monitor|settings 이면 시작하자마자 연다
        if let Ok(v) = std::env::var("JONSBO_OPEN") {
            (api.PostMessageW)(hwnd, WM_APP_OPEN, (v == "settings") as usize, 0);
        }

        let mut msg: MSG = std::mem::zeroed();
        while (api.GetMessageW)(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            (api.TranslateMessage)(&msg);
            (api.DispatchMessageW)(&msg);
        }
        notify(api, hwnd, NIM_DELETE, std::ptr::null_mut(), "");
    }
    Ok(())
}
