//! GPU 센서.
//! - NVIDIA: NVML (드라이버의 nvml.dll, 런타임 로드). 온도/사용률/전력/클럭. 실측 확인.
//! - 그 외(AMD, Intel 등): WDDM 범용 경로. 작업 관리자와 같은 출처라 제조사 SDK가 필요 없다.
//!   - 온도: D3DKMT 어댑터 성능 데이터 (드라이버가 값을 줘야 함, 내장 GPU는 대개 없음)
//!   - 클럭: D3DKMT 노드 성능 데이터 (노드 0 = 보통 3D 엔진)
//!   - 사용률: PDH "GPU Engine" 카운터 (엔진 종류별 합 중 최댓값, 작업 관리자와 같은 방식)
//!   - 전력: 와트 값이 없어 읽지 않음 (0)
//!
//! AMD/Intel 실기기에서는 측정하지 않았다. NVIDIA GPU에서 NVML 값과 비교해 확인했다.
#![allow(non_snake_case)]

use crate::win::*;
use std::ffi::c_void;
use std::sync::OnceLock;
use jonsbo_lcd::Readings;

pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_INTEL: u32 = 0x8086;
const VENDOR_MICROSOFT: u32 = 0x1414;

pub struct Gpu {
    pub name: String,
    pub vendor: u32,
    backend: Backend,
}

enum Backend {
    Nvml(Nvml),
    Wddm(Wddm),
}

impl Gpu {
    /// 가장 알맞은 GPU를 고른다: 온도를 주는 외장 GPU > 내장 GPU. NVIDIA면 NVML을 쓴다.
    pub fn init() -> Result<Gpu, String> {
        let wddm = Wddm::open();
        let nvidia = match &wddm {
            Ok(w) => w.vendor == VENDOR_NVIDIA,
            Err(_) => true,
        };
        if nvidia {
            if let Ok(n) = Nvml::init() {
                let name = wddm.as_ref().map(|w| w.name.clone()).unwrap_or_else(|_| "NVIDIA GPU".to_string());
                return Ok(Gpu { name, vendor: VENDOR_NVIDIA, backend: Backend::Nvml(n) });
            }
        }
        let w = wddm?;
        Ok(Gpu { name: w.name.clone(), vendor: w.vendor, backend: Backend::Wddm(w) })
    }

    pub fn source(&self) -> &'static str {
        match self.backend {
            Backend::Nvml(_) => "NVML",
            Backend::Wddm(_) if self.vendor == VENDOR_NVIDIA => "WDDM 범용",
            Backend::Wddm(_) => "WDDM 범용, 실측 안 함",
        }
    }

    pub fn read(&self, r: &mut Readings) {
        match &self.backend {
            Backend::Nvml(n) => n.read(r),
            Backend::Wddm(w) => w.read(r),
        }
    }
}

/// --dump 비교용: NVML을 쓰는 중이어도 같은 GPU를 WDDM 범용 경로로 읽어 본다.
pub fn wddm_probe() -> Result<(String, Readings), String> {
    let w = Wddm::open()?;
    let mut r = Readings::default();
    w.read(&mut r); // PDH 사용률은 두 번째 표본부터 나온다
    std::thread::sleep(std::time::Duration::from_millis(1000));
    w.read(&mut r);
    Ok((w.name.clone(), r))
}

// ---------------------------------------------------------------- NVML

type NvDev = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct NvUtil {
    gpu: u32,
    memory: u32,
}

/// nvml.dll 최소 바인딩. 반환값 0 = NVML_SUCCESS.
struct Nvml {
    get_handle: unsafe extern "C" fn(u32, *mut NvDev) -> i32,
    temperature: unsafe extern "C" fn(NvDev, i32, *mut u32) -> i32,
    utilization: unsafe extern "C" fn(NvDev, *mut NvUtil) -> i32,
    power: unsafe extern "C" fn(NvDev, *mut u32) -> i32,
    clock: unsafe extern "C" fn(NvDev, i32, *mut u32) -> i32,
    _dll: Dll,
}

impl Nvml {
    fn init() -> Result<Nvml, String> {
        let dll = Dll::load("nvml.dll")
            .or_else(|| Dll::load(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll"))
            .ok_or("nvml.dll 없음 (NVIDIA 드라이버 확인)")?;
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = dll.sym("nvmlInit_v2").ok_or("nvmlInit_v2 없음")?;
            let rc = init();
            if rc != 0 {
                return Err(format!("nvmlInit 실패 rc={rc}"));
            }
            Ok(Nvml {
                get_handle: dll.sym("nvmlDeviceGetHandleByIndex_v2").ok_or("심볼 없음")?,
                temperature: dll.sym("nvmlDeviceGetTemperature").ok_or("심볼 없음")?,
                utilization: dll.sym("nvmlDeviceGetUtilizationRates").ok_or("심볼 없음")?,
                power: dll.sym("nvmlDeviceGetPowerUsage").ok_or("심볼 없음")?,
                clock: dll.sym("nvmlDeviceGetClockInfo").ok_or("심볼 없음")?,
                _dll: dll,
            })
        }
    }

    fn read(&self, r: &mut Readings) {
        unsafe {
            let mut d: NvDev = std::ptr::null_mut();
            if (self.get_handle)(0, &mut d) != 0 {
                return;
            }
            let mut v = 0u32;
            if (self.temperature)(d, 0 /* NVML_TEMPERATURE_GPU */, &mut v) == 0 {
                r.gpu_temp = v as f64;
            }
            let mut u = NvUtil::default();
            if (self.utilization)(d, &mut u) == 0 {
                r.gpu_load = u.gpu as f64;
            }
            if (self.power)(d, &mut v) == 0 {
                r.gpu_power = v as f64 / 1000.0; // mW
            }
            if (self.clock)(d, 0 /* NVML_CLOCK_GRAPHICS */, &mut v) == 0 {
                r.gpu_clock = v as f64;
            }
        }
    }
}

// ---------------------------------------------------------------- WDDM (D3DKMT + PDH)

const KMTQAITYPE_ADAPTERREGISTRYINFO: u32 = 8;
const KMTQAITYPE_ADAPTERTYPE: u32 = 15;
const KMTQAITYPE_PHYSICALADAPTERDEVICEIDS: u32 = 31;
const KMTQAITYPE_NODEPERFDATA: u32 = 61;
const KMTQAITYPE_ADAPTERPERFDATA: u32 = 62;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    handle: u32,
    luid_lo: u32,
    luid_hi: i32,
    sources: u32,
    precise_present: BOOL,
}

#[repr(C)]
struct EnumAdapters2 {
    count: u32,
    adapters: *mut AdapterInfo,
}

#[repr(C)]
struct QueryAdapterInfo {
    handle: u32,
    kind: u32,
    data: *mut c_void,
    size: u32,
}

#[repr(C)]
#[derive(Default)]
struct AdapterPerf {
    physical: u32,
    memory_frequency: u64,
    max_memory_frequency: u64,
    max_memory_frequency_oc: u64,
    memory_bandwidth: u64,
    pcie_bandwidth: u64,
    fan_rpm: u32,
    /// 최대 전력 대비 1/10 %
    power: u32,
    /// 1/10 °C
    temperature: u32,
    power_state_override: u8,
}

#[repr(C)]
#[derive(Default)]
struct NodePerf {
    node: u32,
    physical: u32,
    /// Hz
    frequency: u64,
    max_frequency: u64,
    max_frequency_oc: u64,
    voltage: u32,
    voltage_max: u32,
    voltage_max_oc: u32,
    max_transition_latency: u64,
}

#[repr(C)]
#[derive(Default)]
struct DeviceIds {
    physical: u32,
    vendor: u32,
    device: u32,
    sub_vendor: u32,
    sub_system: u32,
    revision: u32,
    bus_type: u32,
}

#[repr(C)]
struct RegistryInfo {
    adapter: [u16; 260],
    bios: [u16; 260],
    dac: [u16; 260],
    chip: [u16; 260],
}

struct D3dApi {
    EnumAdapters2: unsafe extern "system" fn(*mut EnumAdapters2) -> i32,
    QueryAdapterInfo: unsafe extern "system" fn(*const QueryAdapterInfo) -> i32,
    CloseAdapter: unsafe extern "system" fn(*const u32) -> i32,
    _dll: Dll,
}

#[allow(non_snake_case)]
fn d3d() -> Option<&'static D3dApi> {
    static API: OnceLock<Option<D3dApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let d = Dll::load("gdi32.dll")?;
        Some(D3dApi {
            EnumAdapters2: d.sym("D3DKMTEnumAdapters2")?,
            QueryAdapterInfo: d.sym("D3DKMTQueryAdapterInfo")?,
            CloseAdapter: d.sym("D3DKMTCloseAdapter")?,
            _dll: d,
        })
    })
    .as_ref()
}

unsafe fn query<T>(api: &D3dApi, handle: u32, kind: u32, out: &mut T) -> bool {
    let q = QueryAdapterInfo { handle, kind, data: out as *mut T as *mut c_void, size: std::mem::size_of::<T>() as u32 };
    (api.QueryAdapterInfo)(&q) == 0
}

struct Wddm {
    api: &'static D3dApi,
    handle: u32,
    name: String,
    vendor: u32,
    pdh: Option<Pdh>,
}

// 핸들은 커널 객체 번호라 스레드 사이에 옮겨도 된다
unsafe impl Send for Wddm {}

impl Wddm {
    fn open() -> Result<Wddm, String> {
        let api = d3d().ok_or("D3DKMT 없음")?;
        unsafe {
            let mut e = EnumAdapters2 { count: 0, adapters: std::ptr::null_mut() };
            if (api.EnumAdapters2)(&mut e) != 0 || e.count == 0 {
                return Err("GPU 어댑터 없음".into());
            }
            let mut list = vec![AdapterInfo::default(); e.count as usize];
            e.adapters = list.as_mut_ptr();
            if (api.EnumAdapters2)(&mut e) != 0 {
                return Err("GPU 어댑터 열거 실패".into());
            }
            list.truncate(e.count as usize);

            // (점수, 순번, 제조사, 이름)
            let mut best: Option<(u32, usize, u32, String)> = None;
            for (i, a) in list.iter().enumerate() {
                let mut kind = 0u32;
                if query(api, a.handle, KMTQAITYPE_ADAPTERTYPE, &mut kind) && (kind & 0b1 == 0 || kind & 0b100 != 0) {
                    continue; // 렌더링 불가 또는 소프트웨어 장치
                }
                let mut ids = DeviceIds::default();
                if !query(api, a.handle, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids) || ids.vendor == VENDOR_MICROSOFT || ids.vendor == 0 {
                    continue;
                }
                let mut reg: Box<RegistryInfo> = Box::new(std::mem::zeroed());
                let name = if query(api, a.handle, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut *reg) {
                    let n = reg.adapter.iter().position(|&c| c == 0).unwrap_or(260);
                    String::from_utf16_lossy(&reg.adapter[..n]).trim().to_string()
                } else {
                    String::new()
                };
                let mut perf = AdapterPerf::default();
                let has_temp = query(api, a.handle, KMTQAITYPE_ADAPTERPERFDATA, &mut perf) && perf.temperature > 0;
                let score = 1 + (has_temp as u32) * 4 + (ids.vendor != VENDOR_INTEL) as u32 * 2;
                if best.as_ref().is_none_or(|b| score > b.0) {
                    let name = if name.is_empty() { format!("GPU {:04X}", ids.vendor) } else { name };
                    best = Some((score, i, ids.vendor, name));
                }
            }
            let chosen = best.as_ref().map(|b| b.1);
            for (i, a) in list.iter().enumerate() {
                if Some(i) != chosen {
                    (api.CloseAdapter)(&a.handle);
                }
            }
            let (_, i, vendor, name) = best.ok_or("하드웨어 GPU 없음")?;
            let a = list[i];
            Ok(Wddm { api, handle: a.handle, name, vendor, pdh: Pdh::open(a.luid_hi, a.luid_lo) })
        }
    }

    fn read(&self, r: &mut Readings) {
        unsafe {
            let mut perf = AdapterPerf::default();
            if query(self.api, self.handle, KMTQAITYPE_ADAPTERPERFDATA, &mut perf) && perf.temperature > 0 {
                r.gpu_temp = perf.temperature as f64 / 10.0;
            }
            let mut node = NodePerf::default();
            if query(self.api, self.handle, KMTQAITYPE_NODEPERFDATA, &mut node) && node.frequency > 0 {
                r.gpu_clock = node.frequency as f64 / 1_000_000.0;
            }
        }
        if let Some(u) = self.pdh.as_ref().and_then(|p| p.usage()) {
            r.gpu_load = u;
        }
        r.gpu_power = 0.0; // 와트 값 없음
    }
}

impl Drop for Wddm {
    fn drop(&mut self) {
        unsafe { (self.api.CloseAdapter)(&self.handle) };
    }
}

struct PdhApi {
    CloseQuery: unsafe extern "system" fn(isize) -> u32,
    CollectQueryData: unsafe extern "system" fn(isize) -> u32,
    GetFormattedCounterArrayW: unsafe extern "system" fn(isize, u32, *mut u32, *mut u32, *mut c_void) -> u32,
    _dll: Dll,
}

/// PDH_FMT_COUNTERVALUE_ITEM_W
#[repr(C)]
struct CounterItem {
    name: *const u16,
    status: u32,
    value: f64,
}

struct Pdh {
    api: PdhApi,
    query: isize,
    counter: isize,
    /// 인스턴스 이름에서 이 어댑터를 가리키는 부분 (소문자)
    luid_tag: String,
}

#[allow(non_snake_case)]
impl Pdh {
    fn open(luid_hi: i32, luid_lo: u32) -> Option<Pdh> {
        unsafe {
            let d = Dll::load("pdh.dll")?;
            let OpenQueryW: unsafe extern "system" fn(*const u16, usize, *mut isize) -> u32 = d.sym("PdhOpenQueryW")?;
            let AddEnglishCounterW: unsafe extern "system" fn(isize, *const u16, usize, *mut isize) -> u32 = d.sym("PdhAddEnglishCounterW")?;
            let api = PdhApi {
                CloseQuery: d.sym("PdhCloseQuery")?,
                CollectQueryData: d.sym("PdhCollectQueryData")?,
                GetFormattedCounterArrayW: d.sym("PdhGetFormattedCounterArrayW")?,
                _dll: d,
            };
            let mut query = 0isize;
            if OpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut counter = 0isize;
            if AddEnglishCounterW(query, wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut counter) != 0 {
                (api.CloseQuery)(query);
                return None;
            }
            (api.CollectQueryData)(query); // 첫 표본
            let luid_tag = format!("luid_0x{:08x}_0x{:08x}_", luid_hi as u32, luid_lo);
            Some(Pdh { api, query, counter, luid_tag })
        }
    }

    /// 이 어댑터의 엔진 종류별 사용률 합 중 최댓값 (%).
    fn usage(&self) -> Option<f64> {
        const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
        const PDH_FMT_NOCAP100: u32 = 0x0000_8000;
        const PDH_MORE_DATA: u32 = 0x8000_07D2;
        unsafe {
            if (self.api.CollectQueryData)(self.query) != 0 {
                return None;
            }
            let fmt = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
            let (mut size, mut count) = (0u32, 0u32);
            if (self.api.GetFormattedCounterArrayW)(self.counter, fmt, &mut size, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8) + 1];
            if (self.api.GetFormattedCounterArrayW)(self.counter, fmt, &mut size, &mut count, buf.as_mut_ptr() as *mut c_void) != 0 {
                return None;
            }
            let items = std::slice::from_raw_parts(buf.as_ptr() as *const CounterItem, count as usize);
            let mut per_engine: Vec<(String, f64)> = Vec::new();
            for it in items {
                if it.status > 1 || it.name.is_null() {
                    continue; // VALID_DATA(0) / NEW_DATA(1)만
                }
                let mut n = 0;
                while *it.name.add(n) != 0 {
                    n += 1;
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.name, n)).to_lowercase();
                if !name.contains(&self.luid_tag) {
                    continue;
                }
                let engine = name.rsplit("engtype_").next().unwrap_or("").to_string();
                match per_engine.iter_mut().find(|e| e.0 == engine) {
                    Some(e) => e.1 += it.value,
                    None => per_engine.push((engine, it.value)),
                }
            }
            Some(per_engine.iter().map(|e| e.1).fold(0.0, f64::max).min(100.0))
        }
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { (self.api.CloseQuery)(self.query) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts() {
        assert_eq!(std::mem::size_of::<AdapterInfo>(), 20);
        assert_eq!(std::mem::size_of::<QueryAdapterInfo>(), 24);
        assert_eq!(std::mem::size_of::<AdapterPerf>(), 64);
        assert_eq!(std::mem::size_of::<NodePerf>(), 56);
        assert_eq!(std::mem::size_of::<DeviceIds>(), 28);
        assert_eq!(std::mem::size_of::<CounterItem>(), 24);
    }
}
