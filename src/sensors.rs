//! 센서 수집.
//! - CPU 온도/전력/클럭/VID: PawnIO IntelMSR 모듈로 MSR 직접 읽기 (관리자 + PawnIO 설치 필요)
//! - CPU 사용률/메모리: Win32 API (권한 불필요)
//! - GPU: NVML (NVIDIA 드라이버의 nvml.dll, 런타임 로드)
use crate::win::*;
use std::ffi::c_void;
use std::time::Instant;
use th240::Readings;

static INTEL_MSR_BIN: &[u8] = include_bytes!("../assets/IntelMSR.bin");

const IOCTL_LOAD: u32 = (41394u32 << 16) | (0x821 << 2);
const IOCTL_EXEC: u32 = (41394u32 << 16) | (0x841 << 2);

const MSR_RAPL_POWER_UNIT: u32 = 0x606;
const MSR_PKG_ENERGY_STATUS: u32 = 0x611;
const IA32_PERF_STATUS: u32 = 0x198;
const IA32_TEMPERATURE_TARGET: u32 = 0x1A2;
const IA32_PACKAGE_THERM_STATUS: u32 = 0x1B1;

pub struct PawnMsr {
    h: Handle,
}

impl PawnMsr {
    pub fn open() -> Result<PawnMsr, String> {
        let h = Handle::open(&wide(r"\\?\GLOBALROOT\Device\PawnIO"), GENERIC_READ | GENERIC_WRITE)
            .ok_or_else(|| format!("PawnIO 장치를 열 수 없음 (설치 여부/관리자 권한 확인, err={})", unsafe { GetLastError() }))?;
        let ok = unsafe {
            DeviceIoControl(h.0, IOCTL_LOAD, INTEL_MSR_BIN.as_ptr() as *const c_void, INTEL_MSR_BIN.len() as u32,
                std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(format!("IntelMSR 모듈 로드 실패 (err={})", unsafe { GetLastError() }));
        }
        Ok(PawnMsr { h })
    }

    /// 현재 스레드가 돌고 있는 CPU에서 MSR을 읽는다.
    pub fn read(&self, msr: u32) -> Option<u64> {
        let mut input = [0u8; 32 + 8];
        let name = b"ioctl_read_msr";
        input[..name.len()].copy_from_slice(name);
        input[32..40].copy_from_slice(&(msr as u64).to_le_bytes());
        let mut out = [0u64; 1];
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(self.h.0, IOCTL_EXEC, input.as_ptr() as *const c_void, input.len() as u32,
                out.as_mut_ptr() as *mut c_void, 8, &mut ret, std::ptr::null_mut())
        };
        (ok != 0 && ret >= 8).then_some(out[0])
    }

    /// 특정 논리 CPU에 스레드를 고정하고 읽는다.
    pub fn read_on(&self, cpu: u32, msr: u32) -> Option<u64> {
        unsafe {
            let th = GetCurrentThread();
            let prev = SetThreadAffinityMask(th, 1usize << cpu);
            if prev == 0 {
                return None;
            }
            let v = self.read(msr);
            SetThreadAffinityMask(th, prev);
            v
        }
    }
}

pub struct Sensors {
    pub msr: Result<PawnMsr, String>,
    pub nvml: Result<Nvml, String>,
    tjmax: f64,
    energy_unit: f64,
    last_energy: Option<(u32, Instant)>,
    last_cpu_times: Option<(u64, u64)>,
    ncpu: u32,
    pub last: Readings,
}

impl Sensors {
    pub fn new() -> Sensors {
        let msr = PawnMsr::open();
        let nvml = Nvml::init();
        let mut s = Sensors {
            msr,
            nvml,
            tjmax: 100.0,
            energy_unit: 1.0 / 16384.0,
            last_energy: None,
            last_cpu_times: None,
            ncpu: unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.clamp(1, 64),
            last: Readings::default(),
        };
        if let Ok(m) = &s.msr {
            if let Some(v) = m.read_on(0, IA32_TEMPERATURE_TARGET) {
                let t = ((v >> 16) & 0xFF) as f64;
                if t > 0.0 {
                    s.tjmax = t;
                }
            }
            if let Some(v) = m.read_on(0, MSR_RAPL_POWER_UNIT) {
                s.energy_unit = 1.0 / (1u64 << ((v >> 8) & 0x1F)) as f64;
            }
        }
        s
    }

    pub fn refresh(&mut self) -> Readings {
        let mut r = self.last;
        r.cpu_load = self.cpu_load().unwrap_or(r.cpu_load);
        r.mem_load = mem_load().unwrap_or(r.mem_load);

        if let Ok(m) = &self.msr {
            if let Some(v) = m.read_on(0, IA32_PACKAGE_THERM_STATUS) {
                r.cpu_temp = self.tjmax - ((v >> 16) & 0x7F) as f64;
            }
            if let Some(v) = m.read_on(0, MSR_PKG_ENERGY_STATUS) {
                let e = v as u32;
                let now = Instant::now();
                if let Some((pe, pt)) = self.last_energy {
                    let dt = now.duration_since(pt).as_secs_f64();
                    if dt > 0.05 {
                        r.cpu_power = e.wrapping_sub(pe) as f64 * self.energy_unit / dt;
                    }
                }
                self.last_energy = Some((e, now));
            }
            // 모든 논리 CPU의 현재 배수 중 최댓값 (버스 100MHz), VID는 그 코어 기준
            let mut best: Option<(u64, f64)> = None;
            for cpu in 0..self.ncpu {
                if let Some(v) = m.read_on(cpu, IA32_PERF_STATUS) {
                    let ratio = (v >> 8) & 0xFF;
                    let vid = ((v >> 32) & 0xFFFF) as f64 / 8192.0;
                    if best.is_none_or(|(b, _)| ratio > b) {
                        best = Some((ratio, vid));
                    }
                }
            }
            if let Some((ratio, vid)) = best {
                r.cpu_clock = ratio as f64 * 100.0;
                r.cpu_vid = vid;
            }
        }

        if let Ok(n) = &self.nvml {
            n.read(&mut r);
        }
        self.last = r;
        r
    }

    fn cpu_load(&mut self) -> Option<f64> {
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 {
            return None;
        }
        let idle = i.get();
        let total = k.get() + u.get(); // kernel 시간에 idle 포함
        let res = self.last_cpu_times.and_then(|(pi, pt)| {
            let dt = total.saturating_sub(pt);
            (dt > 0).then(|| 100.0 * (1.0 - idle.saturating_sub(pi) as f64 / dt as f64))
        });
        self.last_cpu_times = Some((idle, total));
        res
    }
}

fn mem_load() -> Option<f64> {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.dwMemoryLoad as f64)
}

type NvDev = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct NvUtil {
    gpu: u32,
    memory: u32,
}

/// nvml.dll 최소 바인딩. 반환값 0 = NVML_SUCCESS.
pub struct Nvml {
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
