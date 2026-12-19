//! JONSBO TH-240/360 패널 프로토콜 (OS 독립 부분).
//! 출처: danieyal/jonsbolite reverse-engineering/PROTOCOL.md
//! 64바이트 페이로드, 모든 값은 10진수를 /100, %100 으로 쪼개서 바이트에 담는다.

pub const PAYLOAD_LEN: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Readings {
    pub cpu_temp: f64,  // °C
    pub cpu_load: f64,  // %
    pub cpu_power: f64, // W
    pub cpu_clock: f64, // MHz
    pub cpu_vid: f64,   // V
    pub gpu_temp: f64,
    pub gpu_load: f64,
    pub gpu_power: f64,
    pub gpu_clock: f64,
    pub fan_rpm: f64,
    pub pump_rpm: f64,
    pub mem_load: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempUnit {
    Celsius = 0,
    Fahrenheit = 1,
}

/// 패널에 표시할 날짜/시간 (로컬 시각).
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub weekday: u8, // 0 = 일요일
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() || v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn percent(v: f64) -> u8 {
    clamp(v, 0.0, 100.0) as u8
}

/// 정수부 + 1/100, 정수부는 한 바이트라 255로 제한.
fn fixed2(v: f64) -> (u8, u8) {
    let v = clamp(v, 0.0, 255.0);
    let whole = v.floor();
    (whole as u8, clamp(((v - whole) * 100.0).floor(), 0.0, 99.0) as u8)
}

/// 백의 자리 + 나머지 + 1/100 (전력용, 최대 9999).
fn fixed3(v: f64) -> (u8, u8, u8) {
    let v = clamp(v, 0.0, 9999.0);
    let whole = v.floor() as u32;
    (
        (whole / 100) as u8,
        (whole % 100) as u8,
        clamp(((v - whole as f64) * 100.0).floor(), 0.0, 99.0) as u8,
    )
}

/// 상/하위 쌍 (클럭, RPM, 최대 9999).
fn split100(v: f64) -> (u8, u8) {
    let w = clamp(v, 0.0, 9999.0) as u32;
    ((w / 100) as u8, (w % 100) as u8)
}

fn convert(c: f64, unit: TempUnit) -> f64 {
    match unit {
        TempUnit::Celsius => c,
        TempUnit::Fahrenheit => c * 9.0 / 5.0 + 32.0,
    }
}

pub fn pack(r: &Readings, unit: TempUnit, display_mode: u8, t: &LocalTime) -> [u8; PAYLOAD_LEN] {
    let mut p = [0u8; PAYLOAD_LEN];
    p[0] = 0x00;
    p[1] = 0x01;
    p[2] = 0x02;
    let u = unit as u8;

    (p[3], p[4]) = fixed2(convert(r.cpu_temp, unit));
    p[5] = u;
    p[6] = percent(r.cpu_load);
    (p[34], p[7], p[8]) = fixed3(r.cpu_power);
    (p[9], p[10]) = split100(r.cpu_clock);
    (p[11], p[12]) = fixed2(r.cpu_vid);

    (p[13], p[14]) = fixed2(convert(r.gpu_temp, unit));
    p[15] = u;
    p[16] = percent(r.gpu_load);
    (p[35], p[17], p[18]) = fixed3(r.gpu_power);
    (p[19], p[20]) = split100(r.gpu_clock);

    (p[21], p[22]) = split100(r.fan_rpm);
    (p[23], p[24]) = split100(r.pump_rpm);

    p[25] = (t.year / 1000) as u8;
    p[26] = (t.year % 100) as u8;
    p[27] = t.month;
    p[28] = t.day;
    p[29] = t.hour;
    p[30] = t.minute;
    p[31] = t.second;
    p[32] = t.weekday;

    p[33] = percent(r.mem_load);
    p[40] = display_mode;
    p[41] = display_mode;
    p
}

pub fn describe(p: &[u8; PAYLOAD_LEN]) -> String {
    let u = if p[5] == 1 { "F" } else { "C" };
    format!(
        "CPU {}.{:02}{u} {}% {}.{:02}W {}MHz {}.{:02}V | GPU {}.{:02}{u} {}% {}.{:02}W {}MHz | FAN {} PUMP {} | MEM {}%",
        p[3], p[4], p[6],
        p[34] as u32 * 100 + p[7] as u32, p[8],
        p[9] as u32 * 100 + p[10] as u32, p[11], p[12],
        p[13], p[14], p[16],
        p[35] as u32 * 100 + p[17] as u32, p[18],
        p[19] as u32 * 100 + p[20] as u32,
        p[21] as u32 * 100 + p[22] as u32,
        p[23] as u32 * 100 + p[24] as u32,
        p[33]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_like_reference() {
        let r = Readings {
            cpu_temp: 88.5,
            cpu_load: 42.0,
            cpu_power: 234.56,
            cpu_clock: 5700.0,
            cpu_vid: 1.32,
            gpu_temp: 46.0,
            gpu_load: 12.0,
            gpu_power: 16.31,
            gpu_clock: 1950.0,
            fan_rpm: 1450.0,
            pump_rpm: 2800.0,
            mem_load: 37.25,
        };
        let t = LocalTime { year: 2026, month: 12, day: 17, hour: 10, minute: 5, second: 9, weekday: 4 };
        let p = pack(&r, TempUnit::Celsius, 0, &t);
        assert_eq!(&p[0..3], &[0, 1, 2]);
        assert_eq!((p[3], p[4], p[5], p[6]), (88, 50, 0, 42));
        assert_eq!((p[34], p[7]), (2, 34));
        assert_eq!((p[9], p[10]), (57, 0));
        assert_eq!(p[11], 1);
        assert_eq!((p[19], p[20]), (19, 50));
        assert_eq!((p[21], p[22], p[23], p[24]), (14, 50, 28, 0));
        assert_eq!(&p[25..33], &[2, 26, 12, 17, 10, 5, 9, 4]);
        assert_eq!(p[33], 37);
        println!("{}", describe(&p));
    }

    #[test]
    fn clamps() {
        let r = Readings { cpu_temp: f64::NAN, cpu_clock: 123456.0, cpu_power: -5.0, ..Default::default() };
        let p = pack(&r, TempUnit::Fahrenheit, 0, &LocalTime::default());
        assert_eq!((p[3], p[9], p[10], p[34], p[7]), (0, 99, 99, 0, 0));
        let hot = Readings { cpu_temp: 130.0, ..Default::default() };
        assert_eq!(pack(&hot, TempUnit::Fahrenheit, 0, &LocalTime::default())[3], 255);
    }
}
