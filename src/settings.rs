//! 사용자 설정: 트레이 창에서 바꾸고 %LOCALAPPDATA%\th240-lcd\config.txt 에 저장한다.
//! 패널 루프 스레드와 UI 스레드가 공유하므로 원자 변수로 둔다.
use std::sync::atomic::{AtomicU8, Ordering};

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

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::Ko }
}
pub fn fahrenheit() -> bool {
    FAHRENHEIT.load(Ordering::Relaxed) == 1
}
pub fn cpu_field() -> CpuField {
    if CPU_FIELD.load(Ordering::Relaxed) == 1 { CpuField::Load } else { CpuField::Temp }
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
    Some(std::path::Path::new(&base).join("th240-lcd").join("config.txt"))
}

pub fn load() {
    let Some(p) = path() else { return };
    let Ok(text) = std::fs::read_to_string(p) else { return };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let on = matches!(v.trim(), "1" | "en" | "f" | "load");
        match k.trim() {
            "lang" => LANG.store(on as u8, Ordering::Relaxed),
            "unit" => FAHRENHEIT.store(on as u8, Ordering::Relaxed),
            "cpu" => CPU_FIELD.store(on as u8, Ordering::Relaxed),
            _ => {}
        }
    }
}

fn save() {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = format!(
        "lang={}\nunit={}\ncpu={}\n",
        if lang() == Lang::En { "en" } else { "ko" },
        if fahrenheit() { "f" } else { "c" },
        if cpu_field() == CpuField::Load { "load" } else { "temp" },
    );
    let _ = std::fs::write(p, text);
}

/// UI 문자열 (한/영)
pub struct Text {
    pub title: &'static str,
    pub language: &'static str,
    pub unit: &'static str,
    pub celsius: &'static str,
    pub fahrenheit: &'static str,
    pub cpu: &'static str,
    pub cpu_temp: &'static str,
    pub cpu_load: &'static str,
    pub menu_settings: &'static str,
    pub menu_exit: &'static str,
    pub tip_no_panel: &'static str,
}

pub fn text() -> &'static Text {
    static KO: Text = Text {
        title: "TH-240 LCD 설정",
        language: "언어",
        unit: "온도 단위",
        celsius: "섭씨 (°C)",
        fahrenheit: "화씨 (°F)",
        cpu: "CPU 표시 항목",
        cpu_temp: "온도",
        cpu_load: "사용률",
        menu_settings: "설정...",
        menu_exit: "종료",
        tip_no_panel: "패널 연결 안 됨",
    };
    static EN: Text = Text {
        title: "TH-240 LCD Settings",
        language: "Language",
        unit: "Temperature unit",
        celsius: "Celsius (°C)",
        fahrenheit: "Fahrenheit (°F)",
        cpu: "CPU field",
        cpu_temp: "Temperature",
        cpu_load: "Usage",
        menu_settings: "Settings...",
        menu_exit: "Exit",
        tip_no_panel: "Panel not connected",
    };
    if lang() == Lang::En { &EN } else { &KO }
}
