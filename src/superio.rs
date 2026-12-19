//! 메인보드 Super I/O 칩에서 팬/펌프 RPM 읽기 (PawnIO LpcIO 모듈).
//!
//! 지원 칩 (레지스터는 LibreHardwareMonitor의 Nct677X/IT87XX 구현 기준):
//! - Nuvoton NCT6687D (MSI 600/700 시리즈 등): EC 페이지 방식, RPM 레지스터 0x140~
//! - Nuvoton NCT6779D, NCT6791D~NCT6799D (ASUS/ASRock/MSI 등): 뱅크 4, RPM 레지스터 0x4C0~
//! - ITE IT86xx/IT87xx (Gigabyte 등): 16비트 타코 카운트, RPM = 1,350,000 / (count × 2)
//!
//! 실측 여부는 README의 "지원 칩" 표 참고.
//!
//! 슬롯(설정 포트 0x2E, 0x4E)마다 LpcIO 모듈을 따로 연다. 모듈이 "허용 포트 목록(BAR)"을
//! 핸들별 전역 상태로 들고 있어서, 한 핸들로 슬롯을 바꾸면 앞 칩의 BAR가 지워진다.
use crate::sensors::PawnModule;
use crate::win::*;

static LPCIO_BIN: &[u8] = include_bytes!("../assets/LpcIO.bin");
const ISA_MUTEX: &str = r"Global\Access_ISABUS.HTP.Method";
const MUTEX_WAIT_MS: u32 = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Nct6687,
    Nct67xx,
    Ite,
}

/// 팬 레지스터 주소와 보드 헤더 이름 (이름이 비면 "Fan #n")
type FanRegs = Vec<(u16, &'static str)>;

/// 감지된 칩 하나.
pub struct Chip {
    m: PawnModule,
    kind: Kind,
    pub id: u16,
    pub name: String,
    pub port: u16,
    pub base: u16,
    fans: FanRegs,
}

pub struct SuperIo {
    pub chips: Vec<Chip>,
    mutex: Option<Handle>,
}

/// 칩 감지 중 진단용으로 남기는 기록 (--dump)
pub type Log = Vec<String>;

impl SuperIo {
    pub fn open(log: &mut Log) -> Result<SuperIo, String> {
        let mutex = shared_mutex(ISA_MUTEX);
        let mut chips = Vec::new();
        for slot in 0..2u64 {
            let m = PawnModule::open(LPCIO_BIN, "LpcIO")?;
            let found = with_mutex(mutex.as_ref(), 1000, || detect(m, slot, log)).ok_or("ISA 버스 뮤텍스 대기 시간 초과")?;
            if let Some(c) = found {
                chips.push(c);
            }
        }
        if chips.is_empty() {
            return Err("지원하는 Super I/O 칩을 찾지 못함".to_string());
        }
        Ok(SuperIo { chips, mutex })
    }

    /// 모든 칩의 팬 채널을 이어 붙인 목록: (이름, RPM). 읽기 실패한 채널은 None.
    pub fn read(&self) -> Option<Vec<(String, Option<u32>)>> {
        with_mutex(self.mutex.as_ref(), MUTEX_WAIT_MS, || {
            let multi = self.chips.len() > 1;
            let mut out = Vec::new();
            for c in &self.chips {
                for (i, &(reg, label)) in c.fans.iter().enumerate() {
                    let name = match (multi, label.is_empty()) {
                        (false, false) => label.to_string(),
                        (false, true) => format!("Fan #{}", i + 1),
                        (true, false) => format!("{} {label}", c.name),
                        (true, true) => format!("{} Fan #{}", c.name, i + 1),
                    };
                    out.push((name, c.fan_rpm(reg)));
                }
            }
            out
        })
    }
}

impl Chip {
    fn inb(&self, port: u16) -> Option<u8> {
        self.m.call1("ioctl_pio_inb", port as u64).map(|v| v as u8)
    }
    fn outb(&self, port: u16, v: u8) -> bool {
        self.m.exec("ioctl_pio_outb", &[port as u64, v as u64], &mut [])
    }

    /// 하드웨어 모니터 레지스터 1바이트 읽기 (칩 종류별 접근 방식).
    fn read_reg(&self, addr: u16) -> Option<u8> {
        let b = self.base;
        match self.kind {
            Kind::Nct6687 => {
                // EC 공간: 페이지 레지스터가 0xFF(선택 대기)가 될 때까지 기다린 뒤 페이지/인덱스 지정
                const PAGE: u16 = 4;
                const INDEX: u16 = 5;
                const DATA: u16 = 6;
                const SELECT: u8 = 0xFF;
                let mut ready = false;
                for _ in 0..1000 {
                    if self.inb(b + PAGE)? == SELECT {
                        ready = true;
                        break;
                    }
                }
                if !ready {
                    return None;
                }
                self.outb(b + PAGE, SELECT);
                self.outb(b + PAGE, (addr >> 8) as u8);
                self.outb(b + INDEX, addr as u8);
                let v = self.inb(b + DATA);
                self.outb(b + PAGE, SELECT); // 다른 프로그램을 위해 접근 해제
                v
            }
            Kind::Nct67xx => {
                // 뱅크 선택 레지스터 0x4E
                self.outb(b + 5, 0x4E);
                self.outb(b + 6, (addr >> 8) as u8);
                self.outb(b + 5, addr as u8);
                self.inb(b + 6)
            }
            Kind::Ite => {
                self.outb(b + 5, addr as u8);
                self.inb(b + 6)
            }
        }
    }

    fn fan_rpm(&self, reg: u16) -> Option<u32> {
        match self.kind {
            Kind::Nct6687 | Kind::Nct67xx => {
                let hi = self.read_reg(reg)? as u32;
                let lo = self.read_reg(reg + 1)? as u32;
                let rpm = (hi << 8) | lo;
                // 0xFFFF 등 비정상 값은 팬 없음으로
                Some(if rpm > 20000 { 0 } else { rpm })
            }
            Kind::Ite => {
                // reg 하위 8비트 = 카운트 하위 레지스터, 상위 8비트 = 확장(상위 바이트) 레지스터
                let lo = self.read_reg(reg & 0xFF)? as u32;
                let hi = self.read_reg(reg >> 8)? as u32;
                let count = (hi << 8) | lo;
                Some(if count > 0x3F && count < 0xFFFF { 1_350_000 / (count * 2) } else { 0 })
            }
        }
    }
}

// ---- 설정 모드 진입/감지 ----

struct Cfg<'a> {
    m: &'a PawnModule,
    port: u16,
}

impl Cfg<'_> {
    fn out(&self, v: u8) {
        self.m.exec("ioctl_pio_outb", &[self.port as u64, v as u64], &mut []);
    }
    fn inb(&self, reg: u8) -> u8 {
        self.m.call1("ioctl_superio_inb", reg as u64).unwrap_or(0xFF) as u8
    }
    fn inw(&self, reg: u8) -> u16 {
        self.m.call1("ioctl_superio_inw", reg as u64).unwrap_or(0xFFFF) as u16
    }
    fn outb(&self, reg: u8, v: u8) {
        self.m.exec("ioctl_superio_outb", &[reg as u64, v as u64], &mut []);
    }
    fn select_ldn(&self, ldn: u8) {
        self.outb(0x07, ldn);
    }
}

fn detect(m: PawnModule, slot: u64, log: &mut Log) -> Option<Chip> {
    if !m.exec("ioctl_select_slot", &[slot], &mut []) {
        log.push(format!("slot {slot}: select 실패"));
        return None;
    }
    let port: u16 = if slot == 0 { 0x2E } else { 0x4E };
    let cfg = Cfg { m: &m, port };

    // 1) Winbond/Nuvoton/Fintek 진입 키: 0x87 0x87
    cfg.out(0x87);
    cfg.out(0x87);
    let id = cfg.inw(0x20);
    log.push(format!("port {port:#X}: Nuvoton 키 → chip id {id:#06X}"));
    if let Some((kind, name, fans)) = nuvoton(id) {
        cfg.select_ldn(0x0B); // 하드웨어 모니터 논리 장치
        let base = cfg.inw(0x60);
        // NCT6791D 이후: 일부 보드(ASUS 등)가 걸어 둔 HWM I/O 공간 잠금(0x28 비트4) 해제 (LHM과 동일)
        if kind == Kind::Nct67xx && id >> 8 != 0xC5 {
            let lock = cfg.inb(0x28);
            if lock & 0x10 != 0 {
                cfg.outb(0x28, lock & !0x10);
            }
        }
        let bars = m.exec("ioctl_find_bars", &[], &mut []);
        cfg.out(0xAA); // 설정 모드 종료
        return finish(m, kind, id, name, port, base, fans, bars, log);
    }
    cfg.out(0xAA);

    // 2) ITE 진입 키: 0x87 0x01 0x55 0x55(0x2E) / 0xAA(0x4E)
    cfg.out(0x87);
    cfg.out(0x01);
    cfg.out(0x55);
    cfg.out(if port == 0x2E { 0x55 } else { 0xAA });
    let id = cfg.inw(0x20);
    log.push(format!("port {port:#X}: ITE 키 → chip id {id:#06X}"));
    if let Some(fans) = ite(id) {
        cfg.select_ldn(0x04); // 환경 컨트롤러
        let base = cfg.inw(0x60);
        let base2 = cfg.inw(0x60);
        let bars = m.exec("ioctl_find_bars", &[], &mut []);
        cfg.outb(0x02, 0x02); // 설정 모드 종료
        if base != base2 {
            log.push(format!("  ITE base 불안정 {base:#X}/{base2:#X}"));
            return None;
        }
        return finish(m, Kind::Ite, id, format!("IT{id:04X}"), port, base, fans, bars, log);
    }
    cfg.outb(0x02, 0x02);
    None
}

#[allow(clippy::too_many_arguments)]
fn finish(m: PawnModule, kind: Kind, id: u16, name: String, port: u16, base: u16, fans: FanRegs, bars: bool, log: &mut Log) -> Option<Chip> {
    log.push(format!("  {name} base {base:#X} (find_bars {})", if bars { "ok" } else { "실패" }));
    if base == 0 || base == 0xFFFF || !bars {
        return None;
    }
    let chip = Chip { m, kind, id, name, port, base, fans };
    // 제조사 ID로 접근 확인. Nuvoton 0x5CA3 (NCT6687D는 EC 방식이라 생략), ITE 0x90
    let ok = match kind {
        Kind::Nct67xx => {
            let v = ((chip.read_reg(0x804F).unwrap_or(0) as u16) << 8) | chip.read_reg(0x004F).unwrap_or(0) as u16;
            log.push(format!("  vendor id {v:#06X}"));
            v == 0x5CA3
        }
        Kind::Ite => {
            let v = chip.read_reg(0x58).unwrap_or(0);
            log.push(format!("  vendor id {v:#04X}"));
            v == 0x90
        }
        Kind::Nct6687 => chip.read_reg(0x140).is_some(),
    };
    ok.then_some(chip)
}

/// Nuvoton 칩 ID(레지스터 0x20/0x21) → 종류, 이름, 팬 레지스터 목록.
fn nuvoton(id: u16) -> Option<(Kind, String, FanRegs)> {
    const NCT67XX_FANS: [u16; 7] = [0x4C0, 0x4C2, 0x4C4, 0x4C6, 0x4C8, 0x4CA, 0x4CE];
    let (name, count) = match id {
        0xD592 => {
            let fans = [0x140, 0x142, 0x144, 0x146, 0x148, 0x14A, 0x14C, 0x14E]
                .into_iter()
                .zip(["CPU Fan", "Pump Fan", "System Fan 1", "System Fan 2", "System Fan 3", "System Fan 4", "System Fan 5", "System Fan 6"])
                .collect();
            return Some((Kind::Nct6687, "NCT6687D".to_string(), fans));
        }
        _ => match (id >> 8, id & 0xFF) {
            (0xC5, r) if r & 0xF0 == 0x60 => ("NCT6779D", 5),
            (0xC8, 0x03) => ("NCT6791D", 6),
            (0xC9, 0x11) => ("NCT6792D", 6),
            (0xC9, 0x13) => ("NCT6792DA", 6),
            (0xD1, 0x21) => ("NCT6793D", 6),
            (0xD3, 0x52) => ("NCT6795D", 7),
            (0xD4, 0x23) => ("NCT6796D", 7),
            (0xD4, 0x2A) => ("NCT6796DR", 7),
            (0xD4, 0x51) => ("NCT6797D", 7),
            (0xD4, 0x2B) => ("NCT6798D", 7),
            (0xD8, 0x02) => ("NCT6799D", 7),
            _ => return None,
        },
    };
    let fans = NCT67XX_FANS[..count].iter().map(|&r| (r, "")).collect();
    Some((Kind::Nct67xx, name.to_string(), fans))
}

/// ITE 칩 ID → 팬 레지스터 (하위 바이트 = 카운트 하위, 상위 바이트 = 확장). 16비트 카운터 칩만.
fn ite(id: u16) -> Option<FanRegs> {
    const REGS: [(u8, u8); 6] = [(0x0D, 0x18), (0x0E, 0x19), (0x0F, 0x1A), (0x80, 0x81), (0x82, 0x83), (0x4C, 0x4D)];
    let count = match id {
        0x8705 | 0x8712 => return None, // 8비트 카운터 + 분주비 방식, 미지원
        0x8792 => 3,                     // Gigabyte 보조 칩 (IT8792E/IT8795E)
        0x8600..=0x86FF => 6,
        0x8700..=0x87FF => 5,
        _ => return None,
    };
    Some(REGS[..count].iter().map(|&(lo, hi)| (((hi as u16) << 8) | lo as u16, "")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(nuvoton(0xD592).unwrap().0, Kind::Nct6687);
        assert_eq!(nuvoton(0xD592).unwrap().2.len(), 8);
        assert_eq!(nuvoton(0xD42B).unwrap().1, "NCT6798D");
        assert_eq!(nuvoton(0xC562).unwrap().2.len(), 5);
        assert!(nuvoton(0x1234).is_none());
        assert_eq!(ite(0x8688).unwrap().len(), 6);
        assert_eq!(ite(0x8792).unwrap()[0].0, 0x180D);
        assert!(ite(0x8712).is_none());
    }
}
