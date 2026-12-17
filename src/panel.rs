//! HID 패널 탐색과 쓰기 (SetupAPI + CreateFile/WriteFile, hidapi 불필요).
use crate::win::*;
use std::ffi::c_void;

pub const VID: u16 = 0x5131;
pub const PIDS: [u16; 3] = [0x2007, 0x2009, 0x200A];
const USAGE_PAGE: u16 = 0xFF00;

pub struct Panel {
    h: Handle,
    pub pid: u16,
    report_len: usize,
}

impl Panel {
    /// 연결된 패널을 찾아 연다. 없으면 None.
    pub fn find() -> Option<Panel> {
        let api = HidApi::get()?;
        unsafe {
            let mut guid = GUID::default();
            (api.HidD_GetHidGuid)(&mut guid);
            let set = (api.SetupDiGetClassDevsW)(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut found = None;
            let mut idx = 0u32;
            loop {
                let mut data = SP_DEVICE_INTERFACE_DATA {
                    cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    InterfaceClassGuid: GUID::default(),
                    Flags: 0,
                    Reserved: 0,
                };
                if (api.SetupDiEnumDeviceInterfaces)(set, std::ptr::null(), &guid, idx, &mut data) == 0 {
                    break;
                }
                idx += 1;

                let mut need = 0u32;
                (api.SetupDiGetDeviceInterfaceDetailW)(set, &data, std::ptr::null_mut(), 0, &mut need, std::ptr::null_mut());
                if need < 8 {
                    continue;
                }
                // SP_DEVICE_INTERFACE_DETAIL_DATA_W: cbSize(u32) + WCHAR DevicePath[]; x64에서 cbSize 값은 8
                let mut buf = vec![0u64; (need as usize).div_ceil(8)];
                *(buf.as_mut_ptr() as *mut u32) = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
                if (api.SetupDiGetDeviceInterfaceDetailW)(set, &data, buf.as_mut_ptr() as *mut c_void, need, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                    continue;
                }
                let path_ptr = (buf.as_ptr() as *const u8).add(4) as *const u16;
                let mut len = 0;
                while *path_ptr.add(len) != 0 {
                    len += 1;
                }
                let mut path: Vec<u16> = std::slice::from_raw_parts(path_ptr, len).to_vec();
                path.push(0);

                if let Some(p) = Self::try_open(api, &path) {
                    found = Some(p);
                    break;
                }
            }
            (api.SetupDiDestroyDeviceInfoList)(set);
            found
        }
    }

    unsafe fn try_open(api: &HidApi, path: &[u16]) -> Option<Panel> {
        // 속성 조회는 접근 권한 0으로 열어도 된다.
        let probe = Handle::open(path, 0)?;
        let mut attr = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        if (api.HidD_GetAttributes)(probe.0, &mut attr) == 0 || attr.VendorID != VID || !PIDS.contains(&attr.ProductID) {
            return None;
        }
        let mut pp = 0isize;
        if (api.HidD_GetPreparsedData)(probe.0, &mut pp) == 0 {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let st = (api.HidP_GetCaps)(pp, &mut caps);
        (api.HidD_FreePreparsedData)(pp);
        if st != HIDP_STATUS_SUCCESS || caps.UsagePage != USAGE_PAGE || caps.OutputReportByteLength == 0 {
            return None;
        }
        drop(probe);
        let h = Handle::open(path, GENERIC_WRITE)?;
        Some(Panel { h, pid: attr.ProductID, report_len: caps.OutputReportByteLength as usize })
    }

    /// 64바이트 페이로드 앞에 report ID 0x00을 붙여 65바이트로 쓴다.
    pub fn write(&self, payload: &[u8; 64]) -> bool {
        let mut buf = vec![0u8; self.report_len.max(65)];
        buf[1..65].copy_from_slice(payload);
        let mut written = 0u32;
        let ok = unsafe { WriteFile(self.h.0, buf.as_ptr(), self.report_len.max(65) as u32, &mut written, std::ptr::null_mut()) };
        ok != 0
    }
}
