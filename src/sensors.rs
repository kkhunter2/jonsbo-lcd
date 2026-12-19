//! 센서 수집.
//! - CPU 온도/전력/클럭/VID: PawnIO 모듈로 MSR/SMN 직접 읽기 (관리자 + PawnIO 설치 필요)
//!   - Intel: IntelMSR 모듈 (실측 검증됨)
//!   - AMD Zen (family 17h~1Ah): AMDFamily17 모듈 (공개 문서/k10temp/LHM 기준 구현, 실측 안 함)
//! - CPU 사용률/메모리: Win32 API (권한 불필요)
//! - GPU: NVML (NVIDIA 드라이버의 nvml.dll, 런타임 로드)
use crate::win::*;
use std::ffi::c_void;
use std::time::Instant;
use th240::Readings;

static INTEL_MSR_BIN: &[u8] = include_bytes!("../assets/IntelMSR.bin");
static AMD_FAMILY17_BIN: &[u8] = include_bytes!("../assets/AMDFamily17.bin");

const IOCTL_LOAD: u32 = (41394u32 << 16) | (0x821 << 2);
const IOCTL_EXEC: u32 = (41394u32 << 16) | (0x841 << 2);
/// PawnIO 실행 요청의 함수 이름 칸 크기
const FN_NAME_LEN: usize = 32;

// Intel
const MSR_RAPL_POWER_UNIT: u32 = 0x606;
const MSR_PKG_ENERGY_STATUS: u32 = 0x611;
const IA32_PERF_STATUS: u32 = 0x198;
const IA32_TEMPERATURE_TARGET: u32 = 0x1A2;
const IA32_PACKAGE_THERM_STATUS: u32 = 0x1B1;

// AMD Zen (PPR family 17h~1Ah)
const AMD_MPERF_RO: u32 = 0xC000_00E7;
const AMD_APERF_RO: u32 = 0xC000_00E8;
const AMD_PSTATE_0: u32 = 0xC001_0064;
const AMD_HW_PSTATE_STATUS: u32 = 0xC001_0293;
const AMD_PWR_UNIT: u32 = 0xC001_0299;
const AMD_PKG_ENERGY_STAT: u32 = 0xC001_029B;
/// SMN THM_TCON_CUR_TMP (Tctl)
const AMD_SMN_THM_TCON_CUR_TMP: u64 = 0x0005_9800;

/// PawnIO 장치 핸들 + 로드된 모듈 하나.
pub struct PawnModule {
    h: Handle,
}

impl PawnModule {
    pub fn open(bin: &[u8], what: &str) -> Result<PawnModule, String> {
        let h = Handle::open(&wide(r"\\?\GLOBALROOT\Device\PawnIO"), GENERIC_READ | GENERIC_WRITE)
            .ok_or_else(|| format!("PawnIO 장치를 열 수 없음 (설치 여부/관리자 권한 확인, err={})", unsafe { GetLastError() }))?;
        let ok = unsafe {
            DeviceIoControl(h.0, IOCTL_LOAD, bin.as_ptr() as *const c_void, bin.len() as u32,
                std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(format!("{what} 모듈 로드 실패 (err={})", unsafe { GetLastError() }));
        }
        Ok(PawnModule { h })
    }

    /// 모듈 함수 호출. 입력/출력은 u64 배열. 출력 칸을 다 채워 받았을 때만 true.
    pub fn exec(&self, func: &str, args: &[u64], out: &mut [u64]) -> bool {
        let mut input = vec![0u8; FN_NAME_LEN + 8 * args.len()];
        let name = func.as_bytes();
        input[..name.len().min(FN_NAME_LEN - 1)].copy_from_slice(&name[..name.len().min(FN_NAME_LEN - 1)]);
        for (i, a) in args.iter().enumerate() {
            input[FN_NAME_LEN + 8 * i..FN_NAME_LEN + 8 * (i + 1)].copy_from_slice(&a.to_le_bytes());
        }
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(self.h.0, IOCTL_EXEC, input.as_ptr() as *const c_void, input.len() as u32,
                out.as_mut_ptr() as *mut c_void, (out.len() * 8) as u32, &mut ret, std::ptr::null_mut())
        };
        ok != 0 && ret as usize >= out.len() * 8
    }

    pub fn call1(&self, func: &str, arg: u64) -> Option<u64> {
        let mut out = [0u64; 1];
        self.exec(func, &[arg], &mut out).then_some(out[0])
    }

    /// 현재 스레드가 돌고 있는 CPU에서 MSR을 읽는다.
    pub fn read_msr(&self, msr: u32) -> Option<u64> {
        self.call1("ioctl_read_msr", msr as u64)
    }

    /// 특정 논리 CPU에 스레드를 고정하고 MSR을 읽는다.
    pub fn read_msr_on(&self, cpu: u32, msr: u32) -> Option<u64> {
        on_cpu(cpu, || self.read_msr(msr)).flatten()
    }
}

fn on_cpu<T>(cpu: u32, f: impl FnOnce() -> T) -> Option<T> {
    if cpu >= usize::BITS {
        return None;
    }
    unsafe {
        let th = GetCurrentThread();
        let prev = SetThreadAffinityMask(th, 1usize << cpu);
        if prev == 0 {
            return None;
        }
        let v = f();
        SetThreadAffinityMask(th, prev);
        Some(v)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vendor {
    Intel,
    Amd,
    Other,
}

/// CPUID로 제조사/패밀리/모델/브랜드 문자열을 얻는다.
pub struct CpuId {
    pub vendor: Vendor,
    pub family: u32,
    pub model: u32,
    pub brand: String,
}

#[allow(unused_unsafe)] // __cpuid는 최근 Rust에서 safe
pub fn cpuid() -> CpuId {
    use std::arch::x86_64::__cpuid;
    let l0 = unsafe { __cpuid(0) };
    let mut v = [0u8; 12];
    v[0..4].copy_from_slice(&l0.ebx.to_le_bytes());
    v[4..8].copy_from_slice(&l0.edx.to_le_bytes());
    v[8..12].copy_from_slice(&l0.ecx.to_le_bytes());
    let vendor = match &v {
        b"GenuineIntel" => Vendor::Intel,
        b"AuthenticAMD" => Vendor::Amd,
        _ => Vendor::Other,
    };
    let eax = unsafe { __cpuid(1) }.eax;
    let base_family = (eax >> 8) & 0xF;
    let base_model = (eax >> 4) & 0xF;
    let family = if base_family == 0xF { base_family + ((eax >> 20) & 0xFF) } else { base_family };
    let model = if base_family == 0xF || base_family == 0x6 { base_model | (((eax >> 16) & 0xF) << 4) } else { base_model };

    let mut brand = Vec::with_capacity(48);
    if unsafe { __cpuid(0x8000_0000) }.eax >= 0x8000_0004 {
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let r = unsafe { __cpuid(leaf) };
            for w in [r.eax, r.ebx, r.ecx, r.edx] {
                brand.extend_from_slice(&w.to_le_bytes());
            }
        }
    }
    let brand = String::from_utf8_lossy(&brand).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
    CpuId { vendor, family, model, brand }
}

enum Backend {
    Intel {
        tjmax: f64,
    },
    Amd {
        /// Tctl → Tdie 보정값 (일부 Zen/Zen+ X 모델만 0이 아님)
        tctl_offset: f64,
        /// P0 주파수 (MHz). APERF/MPERF 비율에 곱해서 실효 클럭을 구한다.
        p0_mhz: f64,
        svi3: bool,
        last_perf: Vec<Option<(u64, u64)>>,
        /// SMN(PCI 설정 공간 0:0.0의 0x60/0x64) 접근은 다른 모니터링 도구와 이 뮤텍스로 직렬화한다.
        pci_mutex: Option<Handle>,
    },
}

/// CPU 온도/전력/클럭/VID 공급자.
pub struct Cpu {
    m: PawnModule,
    id: CpuId,
    backend: Backend,
    energy_unit: f64,
    last_energy: Option<(u32, Instant)>,
}

impl Cpu {
    pub fn open(ncpu: u32) -> Result<Cpu, String> {
        let id = cpuid();
        match id.vendor {
            Vendor::Intel => Self::open_intel(id),
            Vendor::Amd if (0x17..=0x1A).contains(&id.family) => Self::open_amd(id, ncpu),
            Vendor::Amd => Err(format!("AMD family {:X}h는 지원 안 함 (Zen 17h~1Ah만)", id.family)),
            Vendor::Other => Err("지원하지 않는 CPU 제조사".to_string()),
        }
    }

    pub fn name(&self) -> String {
        let module = match self.backend {
            Backend::Intel { .. } => "IntelMSR",
            Backend::Amd { .. } => "AMDFamily17 (실측 안 함)",
        };
        format!("{module} / {} (family {:X}h model {:X}h)", self.id.brand, self.id.family, self.id.model)
    }

    fn open_intel(id: CpuId) -> Result<Cpu, String> {
        let m = PawnModule::open(INTEL_MSR_BIN, "IntelMSR")?;
        let mut tjmax = 100.0;
        if let Some(v) = m.read_msr_on(0, IA32_TEMPERATURE_TARGET) {
            let t = ((v >> 16) & 0xFF) as f64;
            if t > 0.0 {
                tjmax = t;
            }
        }
        let energy_unit = rapl_unit(m.read_msr_on(0, MSR_RAPL_POWER_UNIT));
        Ok(Cpu { m, id, backend: Backend::Intel { tjmax }, energy_unit, last_energy: None })
    }

    fn open_amd(id: CpuId, ncpu: u32) -> Result<Cpu, String> {
        let m = PawnModule::open(AMD_FAMILY17_BIN, "AMDFamily17")?;
        let energy_unit = rapl_unit(m.read_msr_on(0, AMD_PWR_UNIT));
        let p0_mhz = m.read_msr_on(0, AMD_PSTATE_0).map(|v| amd_pstate_mhz(id.family, v)).unwrap_or(0.0);
        let backend = Backend::Amd {
            tctl_offset: amd_tctl_offset(id.family, &id.brand),
            p0_mhz,
            svi3: amd_is_svi3(id.family, id.model),
            last_perf: vec![None; ncpu as usize],
            pci_mutex: shared_mutex(r"Global\Access_PCI"),
        };
        Ok(Cpu { m, id, backend, energy_unit, last_energy: None })
    }

    pub fn read(&mut self, r: &mut Readings, ncpu: u32) {
        let energy_msr = match self.backend {
            Backend::Intel { .. } => MSR_PKG_ENERGY_STATUS,
            Backend::Amd { .. } => AMD_PKG_ENERGY_STAT,
        };
        if let Some(v) = self.m.read_msr_on(0, energy_msr) {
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

        let m = &self.m;
        match &mut self.backend {
            Backend::Intel { tjmax } => {
                if let Some(v) = m.read_msr_on(0, IA32_PACKAGE_THERM_STATUS) {
                    r.cpu_temp = *tjmax - ((v >> 16) & 0x7F) as f64;
                }
                // 모든 논리 CPU의 현재 배수 중 최댓값 (버스 100MHz), VID는 그 코어 기준
                let mut best: Option<(u64, f64)> = None;
                for cpu in 0..ncpu {
                    if let Some(v) = m.read_msr_on(cpu, IA32_PERF_STATUS) {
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
            Backend::Amd { tctl_offset, p0_mhz, svi3, last_perf, pci_mutex } => {
                let raw = with_mutex(pci_mutex.as_ref(), 50, || m.call1("ioctl_read_smn", AMD_SMN_THM_TCON_CUR_TMP)).flatten();
                if let Some(v) = raw {
                    let t = amd_tctl(v as u32) - *tctl_offset;
                    if (-20.0..150.0).contains(&t) {
                        r.cpu_temp = t;
                    }
                }

                // 실효 클럭 = P0 × ΔAPERF/ΔMPERF (C-state에서는 둘 다 멈추므로 활성 구간 평균).
                // 코어별 최댓값, VID는 그 코어의 HW P-state 기준.
                let mut best: Option<(f64, u32)> = None;
                for cpu in 0..ncpu {
                    let Some((mp, ap)) = on_cpu(cpu, || Some((m.read_msr(AMD_MPERF_RO)?, m.read_msr(AMD_APERF_RO)?))).flatten() else {
                        continue;
                    };
                    let slot = &mut last_perf[cpu as usize];
                    if let Some((pmp, pap)) = *slot {
                        let (dm, da) = (mp.wrapping_sub(pmp), ap.wrapping_sub(pap));
                        if dm > 0 && *p0_mhz > 0.0 {
                            let mhz = *p0_mhz * da as f64 / dm as f64;
                            if best.is_none_or(|(b, _)| mhz > b) {
                                best = Some((mhz, cpu));
                            }
                        }
                    }
                    *slot = Some((mp, ap));
                }
                let best_cpu = best.map(|(_, c)| c).unwrap_or(0);
                let hw = m.read_msr_on(best_cpu, AMD_HW_PSTATE_STATUS);
                match (best, hw) {
                    (Some((mhz, _)), _) if (200.0..10000.0).contains(&mhz) => r.cpu_clock = mhz,
                    (_, Some(v)) => {
                        let mhz = amd_pstate_mhz(self.id.family, v);
                        if mhz > 0.0 {
                            r.cpu_clock = mhz;
                        }
                    }
                    _ => {}
                }
                if let Some(v) = hw {
                    r.cpu_vid = amd_vid(v, *svi3);
                }
            }
        }
    }
}

/// RAPL 전력 단위 MSR (Intel 0x606, AMD 0xC0010299 같은 형식): 에너지 단위 = 1/2^ESU J (비트 12:8)
fn rapl_unit(v: Option<u64>) -> f64 {
    match v {
        Some(v) => 1.0 / (1u64 << ((v >> 8) & 0x1F)) as f64,
        None => 1.0 / 16384.0,
    }
}

/// Tctl (°C). 비트 31:21 = 0.125°C 단위. 범위 선택 비트(19) 또는 TJ_SEL(17:16)=3이면 -49°C (Linux k10temp).
fn amd_tctl(v: u32) -> f64 {
    let mut t = ((v >> 21) & 0x7FF) as f64 * 0.125;
    if v & (1 << 19) != 0 || (v >> 16) & 0x3 == 0x3 {
        t -= 49.0;
    }
    t
}

/// Tctl과 실제 다이 온도 차이 (Linux k10temp tctl_offset_table, family 17h만 해당).
fn amd_tctl_offset(family: u32, brand: &str) -> f64 {
    if family != 0x17 {
        return 0.0;
    }
    const TABLE: [(&str, f64); 6] = [
        ("AMD Ryzen 5 1600X", 20.0),
        ("AMD Ryzen 7 1700X", 20.0),
        ("AMD Ryzen 7 1800X", 20.0),
        ("AMD Ryzen 7 2700X", 10.0),
        ("AMD Ryzen Threadripper 19", 27.0), // 1950X, 1920X, 1900X
        ("AMD Ryzen Threadripper 29", 27.0), // 2990WX, 2970WX, 2950X, 2920X
    ];
    TABLE.iter().find(|(p, _)| brand.starts_with(p)).map(|(_, o)| *o).unwrap_or(0.0)
}

/// P-state 정의(PSTATE_n) 또는 HW_PSTATE_STATUS의 FID/DID → MHz.
/// 17h~19h: CpuFid[7:0], CpuDfsId[13:8], f = FID/DID × 200MHz.
/// 1Ah(Zen 5): CpuFid[11:0], f = FID × 5MHz.
fn amd_pstate_mhz(family: u32, v: u64) -> f64 {
    if family >= 0x1A {
        return (v & 0xFFF) as f64 * 5.0;
    }
    let fid = (v & 0xFF) as f64;
    let did = ((v >> 8) & 0x3F) as f64;
    if did == 0.0 { 0.0 } else { fid / did * 200.0 }
}

/// SVI3 전압 레귤레이터 인터페이스를 쓰는 세대인지 (Zen 4 이후).
/// 19h: 10h~1Fh(Genoa), 60h~7Fh(Raphael/Phoenix), A0h~AFh(Bergamo/Siena). 1Ah는 전부.
fn amd_is_svi3(family: u32, model: u32) -> bool {
    family >= 0x1A || (family == 0x19 && matches!(model, 0x10..=0x1F | 0x60..=0x7F | 0xA0..=0xAF))
}

/// HW_PSTATE_STATUS의 CpuVid → V.
/// SVI2: VID[21:14], V = 1.55 - 0.00625 × VID.  SVI3: VID[21:14] + VID[8]@비트32, V = 0.245 + 0.005 × VID.
fn amd_vid(v: u64, svi3: bool) -> f64 {
    let lo = (v >> 14) & 0xFF;
    let volts = if svi3 {
        let vid = lo | (((v >> 32) & 1) << 8);
        0.245 + 0.005 * vid as f64
    } else {
        1.55 - 0.00625 * lo as f64
    };
    if (0.2..2.0).contains(&volts) { volts } else { 0.0 }
}

pub struct Sensors {
    pub cpu: Result<Cpu, String>,
    pub nvml: Result<Nvml, String>,
    pub sio: Result<crate::superio::SuperIo, String>,
    /// Super I/O 감지 과정 기록 (--dump 출력용)
    pub sio_log: Vec<String>,
    last_cpu_times: Option<(u64, u64)>,
    ncpu: u32,
    pub last: Readings,
}

impl Sensors {
    pub fn new() -> Sensors {
        let ncpu = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.clamp(1, usize::BITS);
        let mut sio_log = Vec::new();
        let sio = crate::superio::SuperIo::open(&mut sio_log);
        Sensors {
            cpu: Cpu::open(ncpu),
            nvml: Nvml::init(),
            sio,
            sio_log,
            last_cpu_times: None,
            ncpu,
            last: Readings::default(),
        }
    }

    pub fn refresh(&mut self) -> Readings {
        let mut r = self.last;
        r.cpu_load = self.cpu_load().unwrap_or(r.cpu_load);
        r.mem_load = mem_load().unwrap_or(r.mem_load);
        if let Ok(c) = &mut self.cpu {
            c.read(&mut r, self.ncpu);
        }
        if let Ok(n) = &self.nvml {
            n.read(&mut r);
        }
        if let Ok(sio) = &self.sio {
            if let Some(fans) = sio.read() {
                let pick = |idx: Option<usize>| idx.and_then(|i| fans.get(i)).and_then(|f| f.1).map(|v| v as f64);
                r.fan_rpm = pick(crate::settings::fan_channel()).unwrap_or(0.0);
                r.pump_rpm = pick(crate::settings::pump_channel()).unwrap_or(0.0);
                crate::settings::publish_fans(fans);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amd_decoders() {
        // 60.0°C, 범위 선택 비트 없음
        assert_eq!(amd_tctl(480 << 21), 60.0);
        // 범위 선택 비트 → -49
        assert_eq!(amd_tctl((480 << 21) | (1 << 19)), 11.0);
        // Zen 3 P0 예시: FID 0x8C(140), DID 8 → 3500MHz
        assert_eq!(amd_pstate_mhz(0x19, 0x8C | (8 << 8)), 3500.0);
        // Zen 5: FID 940 × 5 = 4700MHz
        assert_eq!(amd_pstate_mhz(0x1A, 940), 4700.0);
        assert_eq!(amd_pstate_mhz(0x17, 0x90), 0.0); // DID 0
        // SVI2 VID 0x30 → 1.55 - 0.3 = 1.25V
        assert!((amd_vid(0x30 << 14, false) - 1.25).abs() < 1e-9);
        // SVI3 VID 200 → 0.245 + 1.0 = 1.245V
        assert!((amd_vid(200 << 14, true) - 1.245).abs() < 1e-9);
        assert!(amd_is_svi3(0x19, 0x61) && !amd_is_svi3(0x19, 0x21) && amd_is_svi3(0x1A, 0x44));
        assert_eq!(amd_tctl_offset(0x17, "AMD Ryzen 7 2700X Eight-Core Processor"), 10.0);
        assert_eq!(amd_tctl_offset(0x17, "AMD Ryzen Threadripper 2990WX 32-Core Processor"), 27.0);
        assert_eq!(amd_tctl_offset(0x19, "AMD Ryzen 7 5800X 8-Core Processor"), 0.0);
        assert_eq!(rapl_unit(Some(0x000A_1003)), 1.0 / 65536.0); // ESU 16
    }

    #[test]
    fn cpuid_detects_this_machine() {
        let id = cpuid();
        println!("{:?} family {:X}h model {:X}h {}", id.vendor, id.family, id.model, id.brand);
        assert_ne!(id.vendor, Vendor::Other);
    }
}
