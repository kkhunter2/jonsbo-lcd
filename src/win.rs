//! 최소한의 Win32 FFI. 외부 크레이트(windows-sys) 없이 필요한 것만 선언한다.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type BOOL = i32;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_RW: u32 = 0x1 | 0x2;
pub const OPEN_EXISTING: u32 = 3;
pub const DIGCF_PRESENT: u32 = 0x2;
pub const DIGCF_DEVICEINTERFACE: u32 = 0x10;
pub const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
pub const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
pub const ALL_PROCESSOR_GROUPS: u16 = 0xFFFF;
pub const ERROR_ALREADY_EXISTS: u32 = 183;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

#[repr(C)]
pub struct SP_DEVICE_INTERFACE_DATA {
    pub cbSize: u32,
    pub InterfaceClassGuid: GUID,
    pub Flags: u32,
    pub Reserved: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct HIDD_ATTRIBUTES {
    pub Size: u32,
    pub VendorID: u16,
    pub ProductID: u16,
    pub VersionNumber: u16,
}

#[repr(C)]
#[derive(Default)]
pub struct HIDP_CAPS {
    pub Usage: u16,
    pub UsagePage: u16,
    pub InputReportByteLength: u16,
    pub OutputReportByteLength: u16,
    pub FeatureReportByteLength: u16,
    pub Reserved: [u16; 17],
    pub Counts: [u16; 10],
}

#[repr(C)]
#[derive(Default)]
pub struct MEMORYSTATUSEX {
    pub dwLength: u32,
    pub dwMemoryLoad: u32,
    pub rest: [u64; 7],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct FILETIME {
    pub lo: u32,
    pub hi: u32,
}
impl FILETIME {
    pub fn get(&self) -> u64 {
        ((self.hi as u64) << 32) | self.lo as u64
    }
}

#[repr(C)]
#[derive(Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    pub fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *const c_void, disp: u32, flags: u32, tmpl: HANDLE) -> HANDLE;
    pub fn WriteFile(h: HANDLE, buf: *const u8, len: u32, written: *mut u32, ov: *mut c_void) -> BOOL;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn DeviceIoControl(h: HANDLE, code: u32, inb: *const c_void, inlen: u32, outb: *mut c_void, outlen: u32, ret: *mut u32, ov: *mut c_void) -> BOOL;
    pub fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> BOOL;
    pub fn GlobalMemoryStatusEx(m: *mut MEMORYSTATUSEX) -> BOOL;
    pub fn GetCurrentThread() -> HANDLE;
    pub fn SetThreadAffinityMask(h: HANDLE, mask: usize) -> usize;
    pub fn GetActiveProcessorCount(group: u16) -> u32;
    pub fn GetLocalTime(t: *mut SYSTEMTIME);
    pub fn GetLastError() -> u32;
    pub fn AttachConsole(pid: u32) -> BOOL;
    pub fn GetModuleHandleW(name: *const u16) -> HANDLE;
    pub fn CreateMutexW(sa: *const c_void, initial_owner: BOOL, name: *const u16) -> HANDLE;
    pub fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    pub fn ReleaseMutex(h: HANDLE) -> BOOL;
}

pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_ABANDONED: u32 = 0x80;

/// 다른 하드웨어 모니터링 도구(LibreHardwareMonitor, HWiNFO 등)와 공유하는 이름 있는 뮤텍스.
/// 열지 못하면 None (그래도 단독 실행에는 지장 없음).
pub fn shared_mutex(name: &str) -> Option<Handle> {
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) };
    (!h.is_null()).then(|| Handle(h))
}

/// 뮤텍스를 잡은 채로 f를 실행한다. 시간 안에 못 잡으면 None.
pub fn with_mutex<T>(m: Option<&Handle>, timeout_ms: u32, f: impl FnOnce() -> T) -> Option<T> {
    let Some(m) = m else { return Some(f()) };
    let w = unsafe { WaitForSingleObject(m.0, timeout_ms) };
    if w != WAIT_OBJECT_0 && w != WAIT_ABANDONED {
        return None;
    }
    let v = f();
    unsafe { ReleaseMutex(m.0) };
    Some(v)
}

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    pub fn LoadLibraryW(name: *const u16) -> HANDLE;
    pub fn GetProcAddress(m: HANDLE, name: *const u8) -> *const c_void;
}

/// DLL을 런타임에 로드해서 함수 포인터를 얻는다. (import lib, dlltool 불필요)
pub struct Dll(HANDLE);
unsafe impl Send for Dll {}
unsafe impl Sync for Dll {}
impl Dll {
    pub fn load(name: &str) -> Option<Dll> {
        let h = unsafe { LoadLibraryW(wide(name).as_ptr()) };
        (!h.is_null()).then_some(Dll(h))
    }
    /// # Safety
    /// T는 해당 심볼의 실제 시그니처와 일치하는 함수 포인터 타입이어야 한다.
    pub unsafe fn sym<T: Copy>(&self, name: &str) -> Option<T> {
        let mut n = name.as_bytes().to_vec();
        n.push(0);
        let p = GetProcAddress(self.0, n.as_ptr());
        (!p.is_null()).then(|| std::mem::transmute_copy::<*const c_void, T>(&p))
    }
    /// 서수(ordinal)로 내보낸 심볼.
    ///
    /// # Safety
    /// T는 해당 심볼의 실제 시그니처와 일치하는 함수 포인터 타입이어야 한다.
    pub unsafe fn ord<T: Copy>(&self, n: u16) -> Option<T> {
        let p = GetProcAddress(self.0, n as usize as *const u8);
        (!p.is_null()).then(|| std::mem::transmute_copy::<*const c_void, T>(&p))
    }
}

pub struct HidApi {
    pub HidD_GetHidGuid: unsafe extern "system" fn(*mut GUID),
    pub HidD_GetAttributes: unsafe extern "system" fn(HANDLE, *mut HIDD_ATTRIBUTES) -> u8,
    pub HidD_GetPreparsedData: unsafe extern "system" fn(HANDLE, *mut isize) -> u8,
    pub HidD_FreePreparsedData: unsafe extern "system" fn(isize) -> u8,
    pub HidP_GetCaps: unsafe extern "system" fn(isize, *mut HIDP_CAPS) -> i32,
    pub SetupDiGetClassDevsW: unsafe extern "system" fn(*const GUID, *const u16, *mut c_void, u32) -> HANDLE,
    pub SetupDiEnumDeviceInterfaces: unsafe extern "system" fn(HANDLE, *const c_void, *const GUID, u32, *mut SP_DEVICE_INTERFACE_DATA) -> BOOL,
    pub SetupDiGetDeviceInterfaceDetailW: unsafe extern "system" fn(HANDLE, *const SP_DEVICE_INTERFACE_DATA, *mut c_void, u32, *mut u32, *mut c_void) -> BOOL,
    pub SetupDiDestroyDeviceInfoList: unsafe extern "system" fn(HANDLE) -> BOOL,
    _hid: Dll,
    _setup: Dll,
}

impl HidApi {
    pub fn get() -> Option<&'static HidApi> {
        static API: std::sync::OnceLock<Option<HidApi>> = std::sync::OnceLock::new();
        API.get_or_init(|| unsafe {
            let hid = Dll::load("hid.dll")?;
            let setup = Dll::load("setupapi.dll")?;
            Some(HidApi {
                HidD_GetHidGuid: hid.sym("HidD_GetHidGuid")?,
                HidD_GetAttributes: hid.sym("HidD_GetAttributes")?,
                HidD_GetPreparsedData: hid.sym("HidD_GetPreparsedData")?,
                HidD_FreePreparsedData: hid.sym("HidD_FreePreparsedData")?,
                HidP_GetCaps: hid.sym("HidP_GetCaps")?,
                SetupDiGetClassDevsW: setup.sym("SetupDiGetClassDevsW")?,
                SetupDiEnumDeviceInterfaces: setup.sym("SetupDiEnumDeviceInterfaces")?,
                SetupDiGetDeviceInterfaceDetailW: setup.sym("SetupDiGetDeviceInterfaceDetailW")?,
                SetupDiDestroyDeviceInfoList: setup.sym("SetupDiDestroyDeviceInfoList")?,
                _hid: hid,
                _setup: setup,
            })
        })
        .as_ref()
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 소유권을 가진 핸들. Drop 시 닫힌다.
pub struct Handle(pub HANDLE);
impl Handle {
    pub fn open(path: &[u16], access: u32) -> Option<Handle> {
        let h = unsafe { CreateFileW(path.as_ptr(), access, FILE_SHARE_RW, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            None
        } else {
            Some(Handle(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
unsafe impl Send for Handle {}
