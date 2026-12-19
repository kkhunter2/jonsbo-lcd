// 백그라운드 실행 시 콘솔 창이 뜨지 않도록 GUI 서브시스템으로 빌드.
// --dump 등 진단 모드에서는 부모 콘솔에 붙는다.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod gfx;
mod gpu;
mod panel;
mod sensors;
mod settings;
mod superio;
mod ui;
mod win;

use std::time::{Duration, Instant};
use jonsbo_lcd::{describe, pack, LocalTime, TempUnit};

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
                println!("jonsbo-lcd [--dump] [--fahrenheit] [--frame-ms 200] [--sensor-ms 1000] [--display-mode 0|1]");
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
    let name = win::wide(r"Global\jonsbo-lcd-single-instance");
    let h = unsafe { win::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let err = unsafe { win::GetLastError() };
    if h.is_null() {
        // Global 이름 생성 권한이 없으면(비관리자) 세션 단위로 재시도
        let name = win::wide(r"Local\jonsbo-lcd-single-instance");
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

    // 중복 실행 방지: 이름 있는 뮤텍스. 이미 있으면 PawnIO/NVML을 건드리기 전에 조용히 종료.
    // 핸들은 프로세스가 끝날 때까지 유지해야 하므로 변수에 붙잡아 둔다. --dump는 패널에 쓰지 않으므로 예외.
    let _guard = if o.dump {
        None
    } else {
        match single_instance() {
            Some(h) => Some(h),
            None => std::process::exit(0),
        }
    };

    settings::load();
    let mut s = sensors::Sensors::new();
    if o.dump {
        let unit = TempUnit::Celsius; // LCD는 섭씨 전용 (build_frame 참고)
        match &s.cpu {
            Ok(c) => println!("[OK] PawnIO {} 로드됨", c.name()),
            Err(e) => println!("[!!] {e}"),
        }
        match &s.gpu {
            None => println!("[--] GPU 읽기 꺼짐 (TH-240/360에는 표시 안 됨, 설정 gpu=on)"),
            Some(Ok(g)) => {
                println!("[OK] GPU {} ({})", g.name, g.source());
                // 범용 경로 확인용: NVML을 쓰는 중이어도 같은 GPU를 WDDM으로 읽어 비교
                match gpu::wddm_probe() {
                    Ok((name, r)) => println!("     WDDM 범용: {name} {:.1}C {:.0}% {:.0}MHz", r.gpu_temp, r.gpu_load, r.gpu_clock),
                    Err(e) => println!("     WDDM 범용: {e}"),
                }
            }
            Some(Err(e)) => println!("[!!] GPU: {e}"),
        }
        match &s.sio {
            Ok(sio) => {
                for c in &sio.chips {
                    println!("[OK] Super I/O {} (id {:#06X}) port {:#X} base {:#X}", c.name, c.id, c.port, c.base);
                }
            }
            Err(e) => {
                println!("[!!] Super I/O: {e}");
                for l in &s.sio_log {
                    println!("     {l}");
                }
            }
        }
        match panel::Panel::find() {
            Some(p) => println!("[OK] 패널 발견 PID {:04X}", p.pid),
            None => println!("[!!] 패널(VID 5131) 못 찾음"),
        }
        s.refresh();
        std::thread::sleep(Duration::from_millis(1000));
        for _ in 0..5 {
            let r = s.refresh();
            println!("{}", describe(&pack(&r, unit, o.display_mode, &now_local())));
            std::thread::sleep(Duration::from_millis(1000));
        }
        let fans = settings::fans();
        if !fans.is_empty() {
            println!("팬 채널 (설정의 fan=/pump= 번호):");
            for (i, (name, rpm)) in fans.iter().enumerate() {
                let rpm = rpm.map_or("읽기 실패".to_string(), |v| format!("{v} RPM"));
                println!("  {i}: {name:<24} {rpm}");
            }
        }
        return;
    }

    if o.unit == TempUnit::Fahrenheit {
        settings::set_fahrenheit(true);
    }

    // 패널 루프는 별도 스레드, 메인 스레드는 트레이 메시지 루프
    std::thread::spawn(move || panel_loop(s, o.frame_ms, o.sensor_ms, o.display_mode));
    let _ = ui::run();
    std::process::exit(0);
}

fn panel_loop(mut s: sensors::Sensors, frame_ms: u64, sensor_ms: u64, display_mode: u8) {
    let mut dev: Option<panel::Panel> = None;
    let mut next_probe = Instant::now();
    let mut next_sensor = Instant::now();
    let mut r = s.refresh();
    loop {
        let now = Instant::now();
        if now >= next_sensor {
            r = s.refresh();
            ui::publish(r);
            next_sensor = now + Duration::from_millis(sensor_ms);
        }
        if dev.is_none() && now >= next_probe {
            dev = panel::Panel::find();
            next_probe = now + Duration::from_secs(2);
        }
        if let Some(p) = &dev {
            let frame = build_frame(&r, display_mode);
            if !p.write(&frame) {
                dev = None; // 절전/분리 등. 2초 뒤 재탐색
            }
        }
        ui::PANEL_CONNECTED.store(dev.is_some(), std::sync::atomic::Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(frame_ms));
    }
}

/// 현재 설정을 반영한 프레임. 모든 PID 공통 방식:
/// CPU 표시 항목이 "사용률"이면 CPU 온도 자리(오프셋 3, 4)에 사용률을 넣는다.
/// TH-240/360 LCD는 온도 칸이 2자리이고 단위 표시가 섭씨 고정이라 화씨(대부분 3자리,
/// 단위 바이트도 반영 안 됨)를 보내면 엉뚱하게 보인다. 그래서 LCD는 항상 섭씨로 보내고,
/// 화씨 설정은 모니터 창·트레이에만 적용한다. 같은 이유로 2자리를 넘는 값은 99로 묶는다.
fn build_frame(r: &jonsbo_lcd::Readings, display_mode: u8) -> [u8; 64] {
    let mut p = pack(r, TempUnit::Celsius, display_mode, &now_local());
    p[3] = p[3].min(99);
    if settings::cpu_field() == settings::CpuField::Load {
        p[3] = r.cpu_load.clamp(0.0, 99.0) as u8;
        p[4] = 0;
    }
    p
}
