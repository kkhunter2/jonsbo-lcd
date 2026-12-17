// 백그라운드 실행 시 콘솔 창이 뜨지 않도록 GUI 서브시스템으로 빌드.
// --dump 등 진단 모드에서는 부모 콘솔에 붙는다.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod panel;
mod sensors;
mod win;

use std::time::{Duration, Instant};
use th240::{describe, pack, LocalTime, TempUnit};

struct Opts {
    dump: bool,
    unit: TempUnit,
    frame_ms: u64,
    sensor_ms: u64,
    display_mode: u8,
}

fn parse() -> Opts {
    let mut o = Opts { dump: false, unit: TempUnit::Celsius, frame_ms: 200, sensor_ms: 1000, display_mode: 0 };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dump" => o.dump = true,
            "--fahrenheit" => o.unit = TempUnit::Fahrenheit,
            "--frame-ms" => o.frame_ms = it.next().and_then(|v| v.parse().ok()).unwrap_or(200).max(50),
            "--sensor-ms" => o.sensor_ms = it.next().and_then(|v| v.parse().ok()).unwrap_or(1000).max(200),
            "--display-mode" => o.display_mode = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            _ => {
                console();
                println!("th240-lcd [--dump] [--fahrenheit] [--frame-ms 200] [--sensor-ms 1000] [--display-mode 0|1]");
                std::process::exit(2);
            }
        }
    }
    o
}

fn console() {
    unsafe { win::AttachConsole(win::ATTACH_PARENT_PROCESS) };
}

fn now_local() -> LocalTime {
    let mut t = win::SYSTEMTIME::default();
    unsafe { win::GetLocalTime(&mut t) };
    LocalTime {
        year: t.wYear,
        month: t.wMonth as u8,
        day: t.wDay as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
        weekday: t.wDayOfWeek as u8,
    }
}

fn single_instance() -> Option<win::Handle> {
    let name = win::wide(r"Global\th240-lcd-single-instance");
    let h = unsafe { win::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let err = unsafe { win::GetLastError() };
    if h.is_null() {
        // Global 이름 생성 권한이 없으면(비관리자) 세션 단위로 재시도
        let name = win::wide(r"Local\th240-lcd-single-instance");
        let h = unsafe { win::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        let err = unsafe { win::GetLastError() };
        if h.is_null() || err == win::ERROR_ALREADY_EXISTS {
            return None;
        }
        return Some(win::Handle(h));
    }
    if err == win::ERROR_ALREADY_EXISTS {
        drop(win::Handle(h));
        return None;
    }
    Some(win::Handle(h))
}

fn main() {
    let o = parse();
    if o.dump {
        console();
    }

    let mut s = sensors::Sensors::new();
    if o.dump {
        match &s.msr {
            Ok(_) => println!("[OK] PawnIO IntelMSR 로드됨"),
            Err(e) => println!("[!!] {e}"),
        }
        match &s.nvml {
            Ok(_) => println!("[OK] NVML 초기화됨"),
            Err(e) => println!("[!!] {e}"),
        }
        match panel::Panel::find() {
            Some(p) => println!("[OK] 패널 발견 PID {:04X}", p.pid),
            None => println!("[!!] 패널(VID 5131) 못 찾음"),
        }
        s.refresh();
        std::thread::sleep(Duration::from_millis(1000));
        for _ in 0..5 {
            let r = s.refresh();
            println!("{}", describe(&pack(&r, o.unit, o.display_mode, &now_local())));
            std::thread::sleep(Duration::from_millis(1000));
        }
        return;
    }

    // 중복 실행 방지: 세션 전역 이름 있는 뮤텍스. 이미 있으면 조용히 종료.
    // 핸들은 프로세스가 끝날 때까지 유지해야 하므로 변수에 붙잡아 둔다.
    let _guard = match single_instance() {
        Some(h) => h,
        None => std::process::exit(0),
    };

    let mut dev: Option<panel::Panel> = None;
    let mut next_probe = Instant::now();
    let mut next_sensor = Instant::now();
    let mut r = s.refresh();
    loop {
        let now = Instant::now();
        if now >= next_sensor {
            r = s.refresh();
            next_sensor = now + Duration::from_millis(o.sensor_ms);
        }
        if dev.is_none() && now >= next_probe {
            dev = panel::Panel::find();
            next_probe = now + Duration::from_secs(2);
        }
        if let Some(p) = &dev {
            let frame = pack(&r, o.unit, o.display_mode, &now_local());
            if !p.write(&frame) {
                dev = None; // 절전/분리 등. 2초 뒤 재탐색
            }
        }
        std::thread::sleep(Duration::from_millis(o.frame_ms));
    }
}
