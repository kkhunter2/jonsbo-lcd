//! 사용자 설정: 트레이 창에서 바꾸고 %LOCALAPPDATA%\jonsbo-lcd\config.txt 에 저장한다.
//! 패널 루프 스레드와 UI 스레드가 공유하므로 원자 변수로 둔다.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ko = 0,
    En = 1,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CpuField {
    /// CPU 온도 자리에 온도 표시 (기본)
    Temp = 0,
    /// CPU 온도 자리에 사용률 표시
    Load = 1,
}

static LANG: AtomicU8 = AtomicU8::new(0);
static FAHRENHEIT: AtomicU8 = AtomicU8::new(0);
static CPU_FIELD: AtomicU8 = AtomicU8::new(0);
/// GPU 읽기. TH-240/360 화면에는 GPU 값이 표시되지 않으므로 기본은 꺼짐.
static GPU: AtomicU8 = AtomicU8::new(0);
/// 패널 FAN/PUMP 칸에 보낼 Super I/O 팬 채널 번호. NONE이면 0 표시.
/// 기본값: 첫 채널(보통 CPU_FAN) / 둘째 채널(MSI NCT6687D에서는 PUMP_FAN).
static FAN_CH: AtomicU8 = AtomicU8::new(0);
static PUMP_CH: AtomicU8 = AtomicU8::new(1);
pub const NONE: u8 = 0xFF;

/// 센서 스레드가 마지막으로 읽은 팬 채널 목록 (설정 창 드롭다운 표시용)
static FANS: Mutex<Vec<(String, Option<u32>)>> = Mutex::new(Vec::new());

pub fn publish_fans(f: Vec<(String, Option<u32>)>) {
    if let Ok(mut g) = FANS.lock() {
        *g = f;
    }
}
pub fn fans() -> Vec<(String, Option<u32>)> {
    FANS.lock().map(|g| g.clone()).unwrap_or_default()
}

fn channel(a: &AtomicU8) -> Option<usize> {
    let v = a.load(Ordering::Relaxed);
    (v != NONE).then_some(v as usize)
}
pub fn fan_channel() -> Option<usize> {
    channel(&FAN_CH)
}
pub fn pump_channel() -> Option<usize> {
    channel(&PUMP_CH)
}
pub fn set_fan_channel(c: Option<usize>) {
    FAN_CH.store(c.map_or(NONE, |v| v.min(NONE as usize - 1) as u8), Ordering::Relaxed);
    save();
}
pub fn set_pump_channel(c: Option<usize>) {
    PUMP_CH.store(c.map_or(NONE, |v| v.min(NONE as usize - 1) as u8), Ordering::Relaxed);
    save();
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::Ko }
}
pub fn fahrenheit() -> bool {
    FAHRENHEIT.load(Ordering::Relaxed) == 1
}
pub fn cpu_field() -> CpuField {
    if CPU_FIELD.load(Ordering::Relaxed) == 1 { CpuField::Load } else { CpuField::Temp }
}

pub fn gpu() -> bool {
    GPU.load(Ordering::Relaxed) == 1
}
pub fn set_gpu(on: bool) {
    GPU.store(on as u8, Ordering::Relaxed);
    save();
}

pub fn set_lang(l: Lang) {
    LANG.store(l as u8, Ordering::Relaxed);
    save();
}
pub fn set_fahrenheit(f: bool) {
    FAHRENHEIT.store(f as u8, Ordering::Relaxed);
    save();
}
pub fn set_cpu_field(c: CpuField) {
    CPU_FIELD.store(c as u8, Ordering::Relaxed);
    save();
}

fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let p = std::path::Path::new(&base).join("jonsbo-lcd").join("config.txt");
    // 예전 이름(th240-lcd) 시절 설정이 있으면 한 번 옮겨 온다
    if !p.exists() {
        let old = std::path::Path::new(&base).join("th240-lcd").join("config.txt");
        if old.exists() && std::fs::create_dir_all(p.parent()?).is_ok() {
            let _ = std::fs::copy(&old, &p);
        }
    }
    Some(p)
}

pub fn load() {
    let Some(p) = path() else { return };
    let Ok(text) = std::fs::read_to_string(p) else { return };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let on = matches!(v.trim(), "1" | "en" | "f" | "load" | "on");
        match k.trim() {
            "lang" => LANG.store(on as u8, Ordering::Relaxed),
            "unit" => FAHRENHEIT.store(on as u8, Ordering::Relaxed),
            "cpu" => CPU_FIELD.store(on as u8, Ordering::Relaxed),
            "gpu" => GPU.store(on as u8, Ordering::Relaxed),
            // "none" 또는 채널 번호
            "fan" => FAN_CH.store(v.trim().parse::<u8>().unwrap_or(NONE), Ordering::Relaxed),
            "pump" => PUMP_CH.store(v.trim().parse::<u8>().unwrap_or(NONE), Ordering::Relaxed),
            _ => {}
        }
    }
}

fn save() {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let ch = |c: Option<usize>| c.map_or("none".to_string(), |v| v.to_string());
    let text = format!(
        "lang={}\nunit={}\ncpu={}\ngpu={}\nfan={}\npump={}\n",
        if lang() == Lang::En { "en" } else { "ko" },
        if fahrenheit() { "f" } else { "c" },
        if cpu_field() == CpuField::Load { "load" } else { "temp" },
        if gpu() { "on" } else { "off" },
        ch(fan_channel()),
        ch(pump_channel()),
    );
    let _ = std::fs::write(p, text);
}

/// UI 문자열 (한/영)
pub struct Text {
    pub app: &'static str,
    pub settings_title: &'static str,
    pub connected: &'static str,
    pub disconnected: &'static str,
    pub load: &'static str,
    pub power: &'static str,
    pub clock: &'static str,
    pub temp: &'static str,
    pub fan: &'static str,
    pub pump: &'static str,
    pub memory: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub gpu_off_hint: &'static str,
    pub gpu_none: &'static str,
    pub gpu_none_hint: &'static str,
    pub not_shown: &'static str,
    pub no_superio: &'static str,
    pub sec_display: &'static str,
    pub sec_sensors: &'static str,
    pub language: &'static str,
    pub language_desc: &'static str,
    pub unit: &'static str,
    pub unit_desc: &'static str,
    pub cpu_field: &'static str,
    pub cpu_field_desc: &'static str,
    pub fan_row: &'static str,
    pub fan_desc: &'static str,
    pub pump_row: &'static str,
    pub pump_desc: &'static str,
    pub gpu_row: &'static str,
    pub gpu_desc: &'static str,
    pub footer: &'static str,
    pub menu_monitor: &'static str,
    pub menu_settings: &'static str,
    pub menu_exit: &'static str,
}

pub fn text() -> &'static Text {
    static KO: Text = Text {
        app: "JONSBO TH LCD",
        settings_title: "JONSBO TH LCD 설정",
        connected: "패널 연결됨",
        disconnected: "패널 연결 안 됨",
        load: "사용률",
        power: "전력",
        clock: "클럭",
        temp: "온도",
        fan: "팬",
        pump: "펌프",
        memory: "메모리",
        on: "켬",
        off: "꺼짐",
        gpu_off_hint: "설정에서 켤 수 있음",
        gpu_none: "없음",
        gpu_none_hint: "GPU를 찾지 못함",
        not_shown: "표시 안 함",
        no_superio: "지원 칩 없음",
        sec_display: "표시",
        sec_sensors: "센서",
        language: "언어",
        language_desc: "Language",
        unit: "온도 단위",
        unit_desc: "모니터 화면에만 적용 (LCD는 섭씨 전용)",
        cpu_field: "CPU 표시 항목",
        cpu_field_desc: "LCD의 CPU 칸에 보낼 값",
        fan_row: "팬 RPM",
        fan_desc: "LCD FAN 칸에 보낼 메인보드 헤더",
        pump_row: "펌프 RPM",
        pump_desc: "LCD PUMP 칸에 보낼 메인보드 헤더",
        gpu_row: "GPU 읽기",
        gpu_desc: "NVIDIA · AMD · Intel, TH-240/360 화면에는 표시 안 됨",
        footer: "변경 사항은 바로 적용되고 자동 저장됩니다",
        menu_monitor: "모니터 열기",
        menu_settings: "설정",
        menu_exit: "종료",
    };
    static EN: Text = Text {
        app: "JONSBO TH LCD",
        settings_title: "JONSBO TH LCD Settings",
        connected: "Panel connected",
        disconnected: "Panel not connected",
        load: "Usage",
        power: "Power",
        clock: "Clock",
        temp: "Temp",
        fan: "Fan",
        pump: "Pump",
        memory: "Memory",
        on: "On",
        off: "Off",
        gpu_off_hint: "Turn on in Settings",
        gpu_none: "N/A",
        gpu_none_hint: "No GPU found",
        not_shown: "Not shown",
        no_superio: "No supported chip",
        sec_display: "Display",
        sec_sensors: "Sensors",
        language: "Language",
        language_desc: "언어",
        unit: "Temperature unit",
        unit_desc: "Monitor window only (the LCD is Celsius-only)",
        cpu_field: "CPU field",
        cpu_field_desc: "Value sent to the LCD CPU field",
        fan_row: "Fan RPM",
        fan_desc: "Board header for the LCD FAN field",
        pump_row: "Pump RPM",
        pump_desc: "Board header for the LCD PUMP field",
        gpu_row: "Read GPU",
        gpu_desc: "NVIDIA · AMD · Intel, not shown on the TH-240/360",
        footer: "Changes apply immediately and are saved",
        menu_monitor: "Open monitor",
        menu_settings: "Settings",
        menu_exit: "Exit",
    };
    if lang() == Lang::En { &EN } else { &KO }
}
