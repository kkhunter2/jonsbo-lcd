//! 시스템 트레이 아이콘 + 작은 설정 창 (순수 Win32, user32/shell32/gdi32 런타임 로드).
//! - 왼쪽 클릭: 설정 창 열기
//! - 오른쪽 클릭: 메뉴 (설정 / 종료)
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use crate::settings::{self, CpuField, Lang};
use crate::win::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::OnceLock;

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
#[derive(Default)]
struct POINT {
    x: i32,
    y: i32,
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

struct Api {
    RegisterClassExW: unsafe extern "system" fn(*const WNDCLASSEXW) -> u16,
    CreateWindowExW: unsafe extern "system" fn(u32, *const u16, *const u16, u32, i32, i32, i32, i32, HWND, HANDLE, HANDLE, *const c_void) -> HWND,
    DefWindowProcW: WndProc,
    DestroyWindow: unsafe extern "system" fn(HWND) -> BOOL,
    GetMessageW: unsafe extern "system" fn(*mut MSG, HWND, u32, u32) -> BOOL,
    TranslateMessage: unsafe extern "system" fn(*const MSG) -> BOOL,
    DispatchMessageW: unsafe extern "system" fn(*const MSG) -> isize,
    IsDialogMessageW: unsafe extern "system" fn(HWND, *mut MSG) -> BOOL,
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
    SendMessageW: unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
    PostMessageW: unsafe extern "system" fn(HWND, u32, usize, isize) -> BOOL,
    ChangeWindowMessageFilterEx: unsafe extern "system" fn(HWND, u32, u32, *mut c_void) -> BOOL,
    RegisterWindowMessageW: unsafe extern "system" fn(*const u16) -> u32,
    GetSystemMetrics: unsafe extern "system" fn(i32) -> i32,
    SetTimer: unsafe extern "system" fn(HWND, usize, u32, *const c_void) -> usize,
    Shell_NotifyIconW: unsafe extern "system" fn(u32, *const NOTIFYICONDATAW) -> BOOL,
    GetStockObject: unsafe extern "system" fn(i32) -> HANDLE,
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
            IsDialogMessageW: u.sym("IsDialogMessageW")?,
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
            SendMessageW: u.sym("SendMessageW")?,
            PostMessageW: u.sym("PostMessageW")?,
            ChangeWindowMessageFilterEx: u.sym("ChangeWindowMessageFilterEx")?,
            RegisterWindowMessageW: u.sym("RegisterWindowMessageW")?,
            GetSystemMetrics: u.sym("GetSystemMetrics")?,
            SetTimer: u.sym("SetTimer")?,
            Shell_NotifyIconW: s.sym("Shell_NotifyIconW")?,
            GetStockObject: g.sym("GetStockObject")?,
            _dlls: [u, s, g],
        })
    })
    .as_ref()
}

// 메시지 / 상수
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_NULL: u32 = 0x0000;
const WM_APP_TRAY: u32 = 0x8000 + 1;
const WM_APP_RELABEL: u32 = 0x8000 + 2;
const MSGFLT_ALLOW: u32 = 1;
const BM_SETCHECK: u32 = 0x00F1;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CAPTION_SYSMENU: u32 = 0x00C0_0000 | 0x0008_0000;
const WS_GROUP: u32 = 0x0002_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_TOPMOST: u32 = 0x8;
const BS_AUTORADIOBUTTON: u32 = 9;
const BS_GROUPBOX: u32 = 7;
const CBS_DROPDOWNLIST: u32 = 3;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_DISABLED: u32 = 0x0800_0000;
const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const CBN_SELCHANGE: u16 = 1;
const SW_SHOW: i32 = 5;
const TPM_RIGHTBUTTON_RETURNCMD: u32 = 0x0002 | 0x0100;
const DEFAULT_GUI_FONT: i32 = 17;
const IDI_APPLICATION: usize = 32512;
const IDC_ARROW: usize = 32512;
const COLOR_BTNFACE_BRUSH: usize = 15 + 1;

// 컨트롤 ID
const ID_KO: u16 = 101;
const ID_EN: u16 = 102;
const ID_C: u16 = 201;
const ID_F: u16 = 202;
const ID_TEMP: u16 = 301;
const ID_LOAD: u16 = 302;
const ID_FAN: u16 = 401;
const ID_PUMP: u16 = 402;
const MENU_SETTINGS: usize = 1;
const MENU_EXIT: usize = 2;

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static SETTINGS_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);

/// 패널 연결 상태 (패널 스레드가 갱신, 트레이 툴팁에 표시)
pub static PANEL_CONNECTED: AtomicBool = AtomicBool::new(false);

fn tip_text() -> String {
    if PANEL_CONNECTED.load(Ordering::Relaxed) {
        "TH-240 LCD".to_string()
    } else {
        format!("TH-240 LCD ({})", settings::text().tip_no_panel)
    }
}

unsafe fn tray(api: &Api, hwnd: HWND, op: u32) -> bool {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    nid.hIcon = (api.LoadIconW)(std::ptr::null_mut(), IDI_APPLICATION as *const u16);
    for (i, c) in tip_text().encode_utf16().take(127).enumerate() {
        nid.szTip[i] = c;
    }
    (api.Shell_NotifyIconW)(op, &nid) != 0
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(api) = api() else { return 0 };
    if msg == WM_APP_TRAY {
        match lp as u32 & 0xFFFF {
            WM_LBUTTONUP => open_settings(api),
            WM_RBUTTONUP => {
                let t = settings::text();
                let m = (api.CreatePopupMenu)();
                (api.AppendMenuW)(m, 0, MENU_SETTINGS, wide(t.menu_settings).as_ptr());
                (api.AppendMenuW)(m, 0, MENU_EXIT, wide(t.menu_exit).as_ptr());
                let mut pt = POINT::default();
                (api.GetCursorPos)(&mut pt);
                (api.SetForegroundWindow)(hwnd);
                let cmd = (api.TrackPopupMenu)(m, TPM_RIGHTBUTTON_RETURNCMD, pt.x, pt.y, 0, hwnd, std::ptr::null());
                (api.DestroyMenu)(m);
                (api.PostMessageW)(hwnd, WM_NULL, 0, 0); // 메뉴가 제대로 닫히도록 (KB135788)
                match cmd as usize {
                    MENU_SETTINGS => open_settings(api),
                    MENU_EXIT => {
                        tray(api, hwnd, NIM_DELETE);
                        (api.PostQuitMessage)(0);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        return 0;
    }
    if msg == WM_TIMER {
        // 툴팁 갱신. 로그온 직후 탐색기가 늦게 떠서 NIM_ADD가 실패했으면 다시 추가.
        if !tray(api, hwnd, NIM_MODIFY) {
            tray(api, hwnd, NIM_ADD);
        }
        return 0;
    }
    // 탐색기 재시작 시 아이콘 다시 등록
    let tc = TASKBAR_CREATED.load(Ordering::Relaxed);
    if tc != 0 && msg == tc as u32 {
        tray(api, hwnd, NIM_ADD);
        return 0;
    }
    (api.DefWindowProcW)(hwnd, msg, wp, lp)
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(api) = api() else { return 0 };
    match msg {
        WM_COMMAND => {
            match (wp & 0xFFFF) as u16 {
                // 버튼 알림을 처리하는 도중에 창을 부수지 않도록 다시 만들기는 메시지로 미룬다
                ID_KO if settings::lang() != Lang::Ko => {
                    settings::set_lang(Lang::Ko);
                    (api.PostMessageW)(hwnd, WM_APP_RELABEL, 0, 0);
                }
                ID_EN if settings::lang() != Lang::En => {
                    settings::set_lang(Lang::En);
                    (api.PostMessageW)(hwnd, WM_APP_RELABEL, 0, 0);
                }
                ID_C => settings::set_fahrenheit(false),
                ID_F => settings::set_fahrenheit(true),
                ID_TEMP => settings::set_cpu_field(CpuField::Temp),
                ID_LOAD => settings::set_cpu_field(CpuField::Load),
                // 드롭다운: 0번 항목 = 표시 안 함, n번 = 채널 n-1
                id @ (ID_FAN | ID_PUMP) if (wp >> 16) as u16 == CBN_SELCHANGE => {
                    let sel = (api.SendMessageW)(lp as HWND, CB_GETCURSEL, 0, 0);
                    let ch = (sel > 0).then(|| sel as usize - 1);
                    if id == ID_FAN {
                        settings::set_fan_channel(ch);
                    } else {
                        settings::set_pump_channel(ch);
                    }
                }
                _ => {}
            }
            0
        }
        WM_APP_RELABEL => {
            relabel(api);
            0
        }
        WM_CLOSE => {
            (api.DestroyWindow)(hwnd);
            0
        }
        WM_DESTROY => {
            SETTINGS_HWND.store(0, Ordering::Relaxed);
            0
        }
        _ => (api.DefWindowProcW)(hwnd, msg, wp, lp),
    }
}

/// 언어가 바뀌면 창을 같은 자리에 다시 만든다.
unsafe fn relabel(api: &Api) {
    let h = SETTINGS_HWND.swap(0, Ordering::Relaxed);
    if h != 0 {
        (api.DestroyWindow)(h as HWND);
    }
    open_settings(api);
}

const SET_W: i32 = 250;
const SET_H: i32 = 360;

unsafe fn open_settings(api: &Api) {
    let existing = SETTINGS_HWND.load(Ordering::Relaxed);
    if existing != 0 {
        (api.SetForegroundWindow)(existing as HWND);
        return;
    }
    let t = settings::text();
    // 화면 오른쪽 아래 (트레이 근처)
    let sw = (api.GetSystemMetrics)(0);
    let sh = (api.GetSystemMetrics)(1);
    let (x, y) = (sw - SET_W - 24, sh - SET_H - 64);

    let hwnd = (api.CreateWindowExW)(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        wide("th240-settings").as_ptr(),
        wide(t.title).as_ptr(),
        WS_CAPTION_SYSMENU,
        x, y, SET_W, SET_H,
        std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
    );
    if hwnd.is_null() {
        return;
    }
    SETTINGS_HWND.store(hwnd as isize, Ordering::Relaxed);
    let font = (api.GetStockObject)(DEFAULT_GUI_FONT);

    let ctl = |class: &str, text: &str, style: u32, id: u16, x: i32, y: i32, w: i32, h: i32| -> HWND {
        let c = (api.CreateWindowExW)(
            0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style,
            x, y, w, h, hwnd, id as usize as HANDLE, std::ptr::null_mut(), std::ptr::null(),
        );
        (api.SendMessageW)(c, WM_SETFONT, font as usize, 1);
        c
    };
    let check = |c: HWND, on: bool| {
        (api.SendMessageW)(c, BM_SETCHECK, on as usize, 0);
    };

    let radio = BS_AUTORADIOBUTTON | WS_TABSTOP;
    // 그룹 1: 언어
    ctl("BUTTON", t.language, BS_GROUPBOX, 0, 10, 6, 214, 70);
    let ko = ctl("BUTTON", "한국어", radio | WS_GROUP, ID_KO, 24, 26, 180, 20);
    let en = ctl("BUTTON", "English", radio, ID_EN, 24, 48, 180, 20);
    check(ko, settings::lang() == Lang::Ko);
    check(en, settings::lang() == Lang::En);
    // 그룹 2: 온도 단위
    ctl("BUTTON", t.unit, BS_GROUPBOX, 0, 10, 84, 214, 70);
    let c = ctl("BUTTON", t.celsius, radio | WS_GROUP, ID_C, 24, 104, 180, 20);
    let f = ctl("BUTTON", t.fahrenheit, radio, ID_F, 24, 126, 180, 20);
    check(c, !settings::fahrenheit());
    check(f, settings::fahrenheit());
    // 그룹 3: CPU 표시 항목
    ctl("BUTTON", t.cpu, BS_GROUPBOX, 0, 10, 162, 214, 70);
    let tmp = ctl("BUTTON", t.cpu_temp, radio | WS_GROUP, ID_TEMP, 24, 182, 180, 20);
    let ld = ctl("BUTTON", t.cpu_load, radio, ID_LOAD, 24, 204, 180, 20);
    check(tmp, settings::cpu_field() == CpuField::Temp);
    check(ld, settings::cpu_field() == CpuField::Load);
    // 그룹 4: 팬/펌프 RPM에 쓸 메인보드 헤더 (창을 열 때의 RPM을 같이 보여 준다)
    ctl("BUTTON", t.fans, BS_GROUPBOX, 0, 10, 240, 214, 76);
    let fans = settings::fans();
    let combo_style = CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP | if fans.is_empty() { WS_DISABLED } else { 0 };
    for (row, (label, id, cur)) in [(t.fan, ID_FAN, settings::fan_channel()), (t.pump, ID_PUMP, settings::pump_channel())].into_iter().enumerate() {
        let y = 260 + row as i32 * 26;
        ctl("STATIC", label, 0, 0, 24, y + 3, 40, 20);
        let cb = ctl("COMBOBOX", "", combo_style | if row == 0 { WS_GROUP } else { 0 }, id, 66, y, 150, 200);
        let first = if fans.is_empty() { t.no_superio } else { t.none };
        (api.SendMessageW)(cb, CB_ADDSTRING, 0, wide(first).as_ptr() as isize);
        for (name, rpm) in &fans {
            let item = match rpm {
                Some(v) => format!("{name} ({v} RPM)"),
                None => name.clone(),
            };
            (api.SendMessageW)(cb, CB_ADDSTRING, 0, wide(&item).as_ptr() as isize);
        }
        let sel = cur.filter(|&c| c < fans.len()).map_or(0, |c| c + 1);
        (api.SendMessageW)(cb, CB_SETCURSEL, sel, 0);
    }

    (api.ShowWindow)(hwnd, SW_SHOW);
    (api.SetForegroundWindow)(hwnd);
}

unsafe fn register(api: &Api, name: &[u16], proc_: WndProc) {
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: proc_,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: GetModuleHandleW(std::ptr::null()),
        hIcon: (api.LoadIconW)(std::ptr::null_mut(), IDI_APPLICATION as *const u16),
        hCursor: (api.LoadCursorW)(std::ptr::null_mut(), IDC_ARROW as *const u16),
        hbrBackground: COLOR_BTNFACE_BRUSH as HANDLE,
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
        let tray_cls = wide("th240-tray");
        let set_cls = wide("th240-settings");
        register(api, &tray_cls, tray_proc);
        register(api, &set_cls, settings_proc);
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
        tray(api, hwnd, NIM_ADD);
        (api.SetTimer)(hwnd, 1, 2000, std::ptr::null());

        let mut msg: MSG = std::mem::zeroed();
        while (api.GetMessageW)(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            let s = SETTINGS_HWND.load(Ordering::Relaxed);
            if s != 0 && (api.IsDialogMessageW)(s as HWND, &mut msg) != 0 {
                continue; // Tab/방향키로 라디오 버튼 이동
            }
            (api.TranslateMessage)(&msg);
            (api.DispatchMessageW)(&msg);
        }
        tray(api, hwnd, NIM_DELETE);
    }
    Ok(())
}
