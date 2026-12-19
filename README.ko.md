# jonsbo-lcd (JONSBO TH LCD)

[English](README.md) | **한국어**

JONSBO TH-240 / TH-360 수냉 쿨러 LCD(HID `5131:2007`)용 비공식 경량 드라이버입니다. Rust로 작성했고 실행 파일 하나로 동작합니다.

## 만든 이유

공식 JONSBO 모니터링 프로그램이 무겁고 늦게 떠서 만들었습니다. 이 드라이버는 센서 값을 LCD로 보내는 일만 하고, 자원을 거의 쓰지 않습니다.

| | GPU 읽기 꺼짐 (기본) | GPU 읽기 켜짐 (NVML) |
|---|---|---|
| CPU | **한 코어의 약 0.4%** (전체 CPU의 0.01%) | 한 코어의 약 0.8% (전체 CPU의 0.03%) |
| 메모리 (전용) | **약 2.5MB** | 약 28MB (대부분 nvml.dll) |
| 메모리 (작업 집합) | 약 15MB | 약 35MB |
| 실행 후 트레이 준비까지 | **약 0.2~0.3초** | |
| 실행 파일 | 약 550KB exe 하나 (자체 설치 프로그램·런타임·서비스 없음, PawnIO 드라이버만 필요) | |

i9-14900KF(32스레드), Windows 11, 패널 연결, 모니터 창 닫은 상태에서 60초 평균으로 잰 값입니다. 패널은 200ms마다, 센서는 1초마다 갱신합니다 (`--frame-ms`, `--sensor-ms`).

- **지원 모델**: 패널은 모델 이름이 아니라 USB ID(VID `5131`, PID `2007`/`2009`/`200A`)로 찾습니다. TH-240(`2007`)은 실측 확인, TH-360은 같은 매뉴얼·같은 패널 계열로 보이나 실측 안 함. JONSBO에 TH-280 모델은 확인되지 않았습니다 (Thermaltake TH280은 다른 회사 제품, 비호환).

- 패널 프로토콜: danieyal/jonsbolite 의 `reverse-engineering/PROTOCOL.md` 기준 (64바이트 HID 출력 리포트, 200ms 주기)
- CPU 온도/전력/클럭/VID: **PawnIO** 드라이버 + 서명 모듈로 MSR/SMN 직접 읽기 (WinRing0 미사용)
  - Intel: IntelMSR 모듈
  - AMD Ryzen/EPYC (Zen, family 17h~1Ah): AMDFamily17 모듈 — **실측 안 함** (아래 참고)
- 팬/펌프 RPM: PawnIO LpcIO 모듈로 메인보드 Super I/O 칩 직접 읽기 (Nuvoton/ITE)
- CPU 사용률/메모리: Win32 API
- GPU (모니터 창 표시용, **TH-240/360 화면에는 표시되지 않아 기본 꺼짐**, 설정에서 켜기)
  - NVIDIA: NVML (nvml.dll) — 실측 확인
  - AMD / Intel 등: WDDM 범용 경로 (D3DKMT 온도·클럭 + PDH 사용률, 작업 관리자와 같은 출처) — **AMD/Intel 실측 안 함** (NVIDIA RTX 3050에서 NVML과 비교 확인: 35.8°C vs 36°C, 210 vs 210MHz). 전력(W)은 범용 경로에 없어 "—"로 표시. 내장 GPU는 드라이버가 온도를 주지 않는 경우가 많음
- 외부 크레이트 의존성 없음. hid.dll, setupapi.dll, nvml.dll, user32.dll 등은 런타임에 직접 로드

## 1. 준비

1. **PawnIO 설치**: https://pawnio.eu 에서 설치 파일을 받아 설치합니다. (서명된 드라이버라 Defender의 WinRing0 차단과 무관합니다.)
2. **실행 파일**: [Releases](https://github.com/kkhunter2/jonsbo-lcd/releases)에서 `jonsbo-lcd.exe`를 받거나, 직접 빌드합니다 (Rust: https://rustup.rs, MSVC 툴체인 또는 GNU 툴체인 중 하나)

## 2. 빌드

```powershell
cd jonsbo-lcd
cargo build --release                                  # MSVC (VS C++ 빌드 도구 필요)
cargo +stable-x86_64-pc-windows-gnu build --release    # GNU (VS 불필요)
# 결과물: target\release\jonsbo-lcd.exe (exe 아이콘은 build.rs가 assets/app.ico를 넣음)
```

## 3. 진단 실행 (관리자 PowerShell)

```powershell
.\target\release\jonsbo-lcd.exe --dump
```

정상이면 다음과 같이 나옵니다. (i9-14900KF + MSI PRO B760M-A DDR4 II 실측)

```
[OK] PawnIO IntelMSR / Intel(R) Core(TM) i9-14900KF (family 6h model B7h) 로드됨
[--] GPU 읽기 꺼짐 (TH-240/360에는 표시 안 됨, 설정 gpu=on)
[OK] Super I/O NCT6687D (id 0xD592) port 0x4E base 0xA20
[OK] 패널 발견 PID 2007
CPU 40.00C 4% 32.62W 5700MHz 1.38V | GPU 0.00C 0% 0.00W 0MHz | FAN 940 PUMP 2404 | MEM 49%
...
팬 채널 (설정의 fan=/pump= 번호):
  0: CPU Fan                  908 RPM
  1: Pump Fan                 2404 RPM
  2: System Fan 1             1264 RPM
  3: System Fan 2             0 RPM
  ...
```

- `[!!] PawnIO 장치를 열 수 없음`: PawnIO 설치 여부와 관리자 권한을 확인하세요.
- `[!!] Super I/O: ...`: 감지 과정(포트별 칩 ID)이 함께 출력됩니다. 지원 칩 추가 요청 시 이 내용을 첨부해 주세요.

## 4. 로그온 시 자동 실행

PawnIO 접근에는 관리자 권한이 필요하므로 "가장 높은 권한"으로 작업 스케줄러에 등록합니다. 콘솔 창은 뜨지 않고 트레이 아이콘만 생깁니다.

`schtasks /Create`로 만들면 **"72시간 넘게 실행되면 중지"**와 "배터리 모드에서 중지"가 기본으로 켜집니다. 상주 프로그램이므로 아래처럼 등록하세요.

```powershell
$exe = "$env:LOCALAPPDATA\jonsbo-lcd\jonsbo-lcd.exe"   # 원하는 위치로 복사 후 경로 지정
$action   = New-ScheduledTaskAction -Execute $exe
$trigger  = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Highest
Register-ScheduledTask -TaskName "jonsbo-lcd" -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force
Start-ScheduledTask -TaskName "jonsbo-lcd"
```

이미 `schtasks`로 등록했다면 설정만 고칠 수 있습니다.

```powershell
Set-ScheduledTask -TaskName "jonsbo-lcd" -Settings (New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew)
```

업데이트: 트레이 메뉴 "종료" → exe 덮어쓰기 → `Start-ScheduledTask -TaskName "jonsbo-lcd"`
해제: `Unregister-ScheduledTask -TaskName "jonsbo-lcd" -Confirm:$false`

예전 이름(`th240-lcd`)으로 등록했다면: 트레이에서 종료 → `Unregister-ScheduledTask -TaskName "th240-lcd" -Confirm:$false` → 위 방법으로 `jonsbo-lcd`를 등록합니다. 설정(`%LOCALAPPDATA%\th240-lcd\config.txt`)은 처음 실행할 때 새 폴더로 자동으로 옮겨 옵니다.

## 옵션

| 옵션 | 설명 |
|---|---|
| `--dump` | 진단 정보와 5초간 측정값, 팬 채널 목록 출력 후 종료 |
| `--fahrenheit` | 모니터 창을 화씨로 (설정에도 저장됨, LCD는 섭씨 고정) |
| `--frame-ms N` | 패널 전송 주기 (기본 200) |
| `--sensor-ms N` | 센서 갱신 주기 (기본 1000) |
| `--display-mode 0/1` | Ocypus/Ruituo 패널용 표시 모드 바이트 |

## 시스템 트레이

실행하면 작업 표시줄 트레이에 원형 게이지 아이콘이 생깁니다. 아이콘 가운데 숫자가 현재 CPU 온도이고, 게이지 색은 60°C 미만 파랑, 80°C 미만 주황, 그 이상 빨강입니다.

- **왼쪽 클릭**: 모니터 창. 항상 맨 앞에 뜨고, 오른쪽 위 닫기(✕) 버튼을 누르기 전에는 닫히지 않습니다. 머리글을 끌어서 옮길 수 있고, 옮긴 위치는 다음에 열 때도 유지됩니다(실행 중에만). 이미 열려 있으면 맨 앞으로 가져옵니다
  - CPU / GPU: 온도 게이지, 사용률, 전력, 클럭
  - 팬 / 펌프: 설정에서 고른 메인보드 헤더의 RPM
  - 메모리 사용률
  - 패널 연결 상태
  - 오른쪽 위 톱니바퀴: 설정 창
- **설정 창**
  - 언어: 한국어 / English
  - 온도 단위: 섭씨 / 화씨. **모니터 창과 트레이에만 적용**되고 LCD는 항상 섭씨입니다 (LCD 온도 칸이 2자리에 단위 표시가 섭씨 고정이라 화씨를 보내면 이상하게 보임. 99를 넘는 값은 99로 표시)
  - CPU 표시 항목: 온도 / 사용률
  - 팬 / 펌프 RPM: 패널의 FAN, PUMP 칸에 보낼 메인보드 헤더 선택 (현재 RPM이 함께 보임, "표시 안 함" 가능)
  - GPU 읽기 (NVIDIA / AMD / Intel): 기본 꺼짐. 패킷에 GPU 칸이 있어 같은 계열의 다른 패널용으로 남겨 둔 기능이며, 끄면 GPU 라이브러리를 불러오지 않고 0을 보냅니다
- **오른쪽 클릭**: 메뉴 (모니터 열기, 설정, 종료)
- 패널이 연결되지 않으면 아이콘 툴팁과 모니터 창에 표시됩니다.
- 설정은 바로 패널에 반영되고 `%LOCALAPPDATA%\jonsbo-lcd\config.txt`에 저장됩니다.
- 화면은 Windows 라이트/다크 테마를 따르고, 모니터별 DPI에 맞춰 선명하게 그립니다 (GDI+, 런타임 로드). 둥근 모서리는 Windows 11에서만 적용됩니다.
- 관리자 권한으로 실행되므로 탐색기 재시작 알림(`TaskbarCreated`)을 UIPI 필터에서 허용해 두었고, 로그온 직후 트레이가 늦게 준비돼도 1초마다 다시 등록을 시도합니다.

CPU 표시 항목을 "사용률"로 고르면 CPU 온도 자리(오프셋 3, 4)에 사용률 값을 넣어 보냅니다. 패널 펌웨어에 의존하지 않는 방식이라 지원하는 모든 PID(2007, 2009, 200A)에서 같게 동작합니다.

`config.txt` 형식:

```
lang=ko        # ko | en
unit=c         # c | f (모니터 창만, LCD는 섭씨 고정)
cpu=temp       # temp | load
gpu=off        # off | on (GPU 읽기)
fan=0          # 팬 채널 번호 (--dump 목록) | none
pump=1         # 펌프 채널 번호 | none
```

기본값은 `fan=0`(첫 채널, 보통 CPU_FAN), `pump=1`(둘째 채널, MSI NCT6687D에서는 PUMP_FAN)입니다. 보드마다 헤더 순서가 다르니 `--dump` 목록이나 설정 창에서 실제로 꽂은 헤더를 골라 주세요.

## 팬/펌프 RPM (Super I/O)

설정 포트 0x2E, 0x4E 두 곳을 모두 탐색하고, 찾은 칩마다 LpcIO 모듈 인스턴스를 따로 엽니다. 레지스터 배치는 LibreHardwareMonitor 구현을 기준으로 했습니다.
읽기 동안에는 다른 모니터링 도구(LibreHardwareMonitor, HWiNFO, FanControl 등)와 같은 이름 있는 뮤텍스 `Global\Access_ISABUS.HTP.Method`를 잡으므로 함께 실행해도 서로 레지스터 접근이 꼬이지 않습니다.

| 칩 | 주 사용 보드 | 방식 | 상태 |
|---|---|---|---|
| Nuvoton NCT6687D | MSI 600/700 시리즈 | EC 페이지, RPM 레지스터 0x140~ (8채널) | **실측 확인** (MSI PRO B760M-A DDR4 II) |
| Nuvoton NCT6779D, NCT6791D~NCT6799D | ASUS, ASRock, 일부 MSI | 뱅크 4, RPM 레지스터 0x4C0~ (5~7채널) | 실측 안 함 |
| ITE IT86xx / IT87xx (16비트 카운터) | Gigabyte | 1,350,000 / (카운트 × 2) | 실측 안 함 |

- 실측 안 한 칩은 공개 구현(LHM)과 같은 레지스터를 읽도록 만든 예측 구현입니다. 값이 이상하면 `--dump` 출력을 확인해 주세요.
- NCT6791D 이후 칩은 LHM과 같이 HWM I/O 공간 잠금 비트(설정 레지스터 0x28 비트 4)를 해제합니다. 이 항목이 Super I/O에 쓰는 유일한 설정 변경입니다 (진입/종료 키 제외).
- IT8705F/IT8712F(8비트 카운터), Fintek, ASUS EC(0x25C) 센서는 지원하지 않습니다.
- RPM은 보드 헤더 기준입니다. TH-240의 펌프/팬을 메인보드 헤더가 아닌 SATA 전원이나 허브에 연결했다면 읽을 수 없습니다.

## AMD CPU 지원 (실측 안 함)

> **이 기능은 AMD 실기기에서 테스트하지 않았습니다.** 개발 PC는 Intel(i9-14900KF)이라 AMD 경로는 공개 문서와 다른 구현을 따라 만든 예측 구현입니다. 값이 이상하면 `--dump` 출력과 CPU 모델을 알려 주세요.

Zen 계열(family 17h~1Ah: Ryzen 1000~9000, Threadripper, EPYC)을 CPUID로 감지하면 IntelMSR 대신 `AMDFamily17` 모듈을 씁니다. 그 이전 AMD(Bulldozer 등)는 지원하지 않습니다.

| 항목 | 출처 | 계산 | 참고 |
|---|---|---|---|
| 온도 | SMN `0x59800` (THM_TCON_CUR_TMP) | 비트 31:21 × 0.125°C, 범위 선택 비트(19) 또는 TJ_SEL(17:16)=3이면 −49°C | Linux k10temp와 같음. Tctl 값이며, 1600X/1700X/1800X(−20), 2700X(−10), Threadripper 19xx/29xx(−27)는 Tdie로 보정 |
| 전력 | MSR `0xC0010299` / `0xC001029B` | RAPL 패키지 에너지 카운터 차분 ÷ 시간 | Intel과 같은 방식 |
| 클럭 | APERF/MPERF (`0xC00000E8`/`0xC00000E7`), P0 정의 `0xC0010064` | P0 주파수 × ΔAPERF/ΔMPERF, 전체 논리 코어 중 최댓값 | 실효 클럭. 실패 시 HW_PSTATE_STATUS의 FID/DID로 대체. P0 = FID/DID × 200MHz (17h~19h), FID × 5MHz (1Ah) |
| VID | HW_PSTATE_STATUS `0xC0010293` | SVI2: 1.55 − 0.00625 × VID, SVI3(Zen 4 이후): 0.245 + 0.005 × VID | 요청 전압이며 실제 코어 전압과 다를 수 있음. SVI3 판정(19h 10h~1Fh, 60h~7Fh, A0h~AFh, 1Ah 전체)과 9번째 VID 비트 위치는 특히 불확실 |

- SMN 읽기는 다른 모니터링 도구와 같은 뮤텍스 `Global\Access_PCI`를 잡고 합니다.
- CCD별 온도, SoC 전력, Ryzen SMU 값은 읽지 않습니다.

## 중복 실행 방지

이름 있는 뮤텍스(`Global\jonsbo-lcd-single-instance`)로 한 번에 하나만 실행됩니다. 이미 실행 중이면 새로 띄운 프로세스는 PawnIO/NVML을 열기 전에 바로 종료됩니다. `--dump`는 패널에 쓰지 않으므로 실행 중에도 함께 쓸 수 있습니다.

## 알려진 제한

- Intel CPU 클럭은 전체 논리 코어의 현재 배수 중 최댓값 × 100MHz, VID는 그 코어의 값입니다.
- 논리 CPU가 64개를 넘으면(프로세서 그룹 2개 이상) 첫 64개만 읽습니다.
- GPU는 하나만 읽습니다 (온도를 주는 외장 GPU 우선, 없으면 내장 GPU). 실행 중 껐다면 이미 불러온 GPU 라이브러리는 다음 실행까지 메모리에 남습니다.

## 라이선스

- 이 프로젝트 코드: MIT
- `assets/IntelMSR.bin`, `assets/AMDFamily17.bin`, `assets/LpcIO.bin`: PawnIO.Modules 0.2.11 서명 모듈, LGPL-2.1 (`assets/COPYING`)
