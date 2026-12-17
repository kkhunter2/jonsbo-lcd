# th240-lcd

JONSBO TH-240 수냉 쿨러 LCD(HID `5131:2007`)용 경량 드라이버입니다. Rust로 작성했고 실행 파일 하나로 동작합니다.

- 패널 프로토콜: danieyal/jonsbolite 의 `reverse-engineering/PROTOCOL.md` 기준 (64바이트 HID 출력 리포트, 200ms 주기)
- CPU 온도/전력/클럭/VID: **PawnIO** 드라이버 + IntelMSR 모듈로 MSR 직접 읽기 (WinRing0 미사용)
- CPU 사용률/메모리: Win32 API
- GPU: NVML (NVIDIA 드라이버에 포함된 nvml.dll, 런타임 로드)
- 외부 크레이트 의존성 없음. hid.dll, setupapi.dll, nvml.dll은 런타임에 직접 로드

## 1. 준비

1. **PawnIO 설치**: https://pawnio.eu 에서 설치 파일을 받아 설치합니다. (서명된 드라이버라 Defender의 WinRing0 차단과 무관합니다.)
2. **Rust 설치**: https://rustup.rs (MSVC 툴체인 또는 GNU 툴체인 중 하나)

## 2. 빌드

```powershell
cd th240-lcd
cargo build --release                                  # MSVC (VS C++ 빌드 도구 필요)
cargo +stable-x86_64-pc-windows-gnu build --release    # GNU (VS 불필요)
# 결과물: target\release\th240-lcd.exe (GNU는 target\release\ 동일)
```

## 3. 진단 실행 (관리자 PowerShell)

```powershell
.\target\release\th240-lcd.exe --dump
```

정상이면 다음과 같이 나옵니다.

```
[OK] PawnIO IntelMSR 로드됨
[OK] NVML 초기화됨
[OK] 패널 발견 PID 2007
CPU 41.00C 6% 38.52W 5700MHz 1.21V | GPU 46.00C 1% 16.31W 210MHz | FAN 0 PUMP 0 | MEM 37%
```

`[!!] PawnIO 장치를 열 수 없음`이 나오면 PawnIO 설치 여부와 관리자 권한을 확인하세요.

## 4. 로그온 시 자동 실행

PawnIO 접근에는 관리자 권한이 필요하므로 "가장 높은 권한"으로 작업 스케줄러에 등록합니다. 창은 뜨지 않습니다.

```powershell
$exe = "C:\Tools\th240-lcd\th240-lcd.exe"   # 원하는 위치로 복사 후 경로 지정
schtasks /Create /TN "th240-lcd" /TR "`"$exe`"" /SC ONLOGON /RL HIGHEST /F
schtasks /Run /TN "th240-lcd"
```

해제: `schtasks /Delete /TN "th240-lcd" /F`
종료: `taskkill /IM th240-lcd.exe /F`

## 옵션

| 옵션 | 설명 |
|---|---|
| `--dump` | 진단 정보와 5초간 측정값 출력 후 종료 |
| `--fahrenheit` | 화씨로 시작 (트레이 설정에도 저장됨) |
| `--frame-ms N` | 패널 전송 주기 (기본 200) |
| `--sensor-ms N` | 센서 갱신 주기 (기본 1000) |
| `--display-mode 0/1` | Ocypus/Ruituo 패널용 표시 모드 바이트 |

## 시스템 트레이

실행하면 작업 표시줄 트레이에 아이콘이 생깁니다.

- **왼쪽 클릭**: 설정 창 (언어 한국어/English, 온도 단위 섭씨/화씨, CPU 표시 항목 온도/사용률)
- **오른쪽 클릭**: 메뉴 (설정, 종료)
- 패널이 연결되지 않으면 아이콘 툴팁에 표시됩니다.
- 설정은 바로 패널에 반영되고 `%LOCALAPPDATA%\th240-lcd\config.txt`에 저장됩니다.

CPU 표시 항목을 "사용률"로 고르면 CPU 온도 자리(오프셋 3, 4)에 사용률 값을 넣어 보냅니다. 패널 펌웨어에 의존하지 않는 방식이라 지원하는 모든 PID(2007, 2009, 200A)에서 같게 동작합니다.

## 중복 실행 방지

이름 있는 뮤텍스(`Global\th240-lcd-single-instance`)로 한 번에 하나만 실행됩니다. 이미 실행 중이면 새로 띄운 프로세스는 바로 종료됩니다. `--dump`는 패널에 쓰지 않으므로 실행 중에도 함께 쓸 수 있습니다.

## 알려진 제한

- **팬/펌프 RPM은 0으로 표시됩니다.** 메인보드 Super I/O(Nuvoton/ITE) 칩을 읽어야 하는데, 보드마다 칩과 레지스터가 달라 1차 버전에서는 뺐습니다. PawnIO의 LpcIO 모듈로 추가할 수 있습니다.
- Intel CPU 전용입니다 (IA32_PACKAGE_THERM_STATUS, RAPL, IA32_PERF_STATUS). AMD는 AMDFamily17 모듈로 별도 구현이 필요합니다.
- CPU 클럭은 전체 논리 코어의 현재 배수 중 최댓값 × 100MHz, VID는 그 코어의 값입니다.
- GPU는 NVIDIA 첫 번째 장치만 읽습니다.

## 라이선스

- 이 프로젝트 코드: MIT
- `assets/IntelMSR.bin`: PawnIO.Modules 0.2.11 서명 모듈, LGPL-2.1 (`assets/COPYING`)
