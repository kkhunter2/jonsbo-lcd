# jonsbo-lcd (JONSBO TH LCD)

**English** | [한국어](README.ko.md)

An unofficial, lightweight driver for the LCD on JONSBO TH-240 / TH-360 liquid coolers (HID `5131:2007`). It is written in Rust and runs as a single executable.

## Why

The official JONSBO monitoring software is heavy and slow to start. This driver does only one job (send sensor values to the LCD) and stays out of the way:

| | GPU reading off (default) | GPU reading on (NVML) |
|---|---|---|
| CPU | **~0.4% of one core** (0.01% of the whole CPU) | ~0.8% of one core (0.03% of the whole CPU) |
| Memory (private) | **~2.5 MB** | ~28 MB (mostly nvml.dll) |
| Memory (working set) | ~15 MB | ~35 MB |
| Startup to tray ready | **~0.2–0.3 s** | |
| Executable | one ~550 KB exe; no installer, runtime or service of its own (only the PawnIO driver is needed) | |

Measured on an i9-14900KF (32 threads), Windows 11, panel connected, monitor window closed, averaged over 60 seconds. The panel is updated every 200 ms and sensors every 1 s (`--frame-ms`, `--sensor-ms`).

- **Supported models**: the panel is found by USB ID (VID `5131`, PID `2007`/`2009`/`200A`), not by model name. The TH-240 (`2007`) is verified on hardware. The TH-360 appears to share the same manual and panel family but has not been tested. No JONSBO TH-280 model could be found (the Thermaltake TH280 is a different company's product and is not compatible).

- Panel protocol: based on `reverse-engineering/PROTOCOL.md` from danieyal/jonsbolite (64-byte HID output report, sent every 200 ms)
- CPU temperature/power/clock/VID: read straight from MSR/SMN through the **PawnIO** driver and its signed modules (no WinRing0)
  - Intel: IntelMSR module
  - AMD Ryzen/EPYC (Zen, family 17h–1Ah): AMDFamily17 module, **not tested on hardware** (see below)
- Fan/pump RPM: read straight from the motherboard Super I/O chip with the PawnIO LpcIO module (Nuvoton/ITE)
- CPU load/memory: Win32 API
- GPU (shown in the monitor window only; **off by default because the TH-240/360 screen does not display GPU values**, turn it on in settings)
  - NVIDIA: NVML (nvml.dll), verified on hardware
  - AMD / Intel and others: generic WDDM path (D3DKMT temperature and clock, PDH load; the same sources Task Manager uses), **not tested on AMD/Intel hardware**. Checked against NVML on an NVIDIA RTX 3050: 35.8°C vs 36°C, 210 vs 210 MHz. The generic path has no power reading, so power shows as "—". Integrated GPUs often do not report a temperature.
- No external crate dependencies. hid.dll, setupapi.dll, nvml.dll, user32.dll and others are loaded at runtime.

## 1. Prerequisites

1. **Install PawnIO**: download and run the installer from https://pawnio.eu. (It is a signed driver, so Defender's WinRing0 block does not apply.)
2. **The executable**: download `jonsbo-lcd.exe` from [Releases](https://github.com/kkhunter2/jonsbo-lcd/releases), or build it yourself (Rust: https://rustup.rs, either the MSVC or the GNU toolchain)

## 2. Build

```powershell
cd jonsbo-lcd
cargo build --release                                  # MSVC (needs the VS C++ build tools)
cargo +stable-x86_64-pc-windows-gnu build --release    # GNU (no VS needed)
# Output: target\release\jonsbo-lcd.exe (build.rs embeds assets/app.ico as the exe icon)
```

## 3. Diagnostic run (administrator PowerShell)

```powershell
.\target\release\jonsbo-lcd.exe --dump
```

A healthy run looks like this (measured on an i9-14900KF + MSI PRO B760M-A DDR4 II). The diagnostic output is in Korean.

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

- `로드됨` = loaded, `GPU 읽기 꺼짐` = GPU reading off, `패널 발견` = panel found, `팬 채널` = fan channels (the numbers used by `fan=`/`pump=` in the config).
- `[!!] PawnIO 장치를 열 수 없음` (cannot open the PawnIO device): check that PawnIO is installed and that you are running as administrator.
- `[!!] Super I/O: ...`: the detection steps (chip ID per port) are printed along with it. Please attach this output when asking for a new chip to be supported.

## 4. Start automatically at logon

PawnIO access needs administrator rights, so register the program in Task Scheduler with "highest privileges". No console window appears, only the tray icon.

A task created with `schtasks /Create` has **"stop if it runs longer than 72 hours"** and "stop on battery" turned on by default. This program stays resident, so register it like this instead:

```powershell
$exe = "$env:LOCALAPPDATA\jonsbo-lcd\jonsbo-lcd.exe"   # copy the exe where you want it and point to that path
$action   = New-ScheduledTaskAction -Execute $exe
$trigger  = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Highest
Register-ScheduledTask -TaskName "jonsbo-lcd" -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force
Start-ScheduledTask -TaskName "jonsbo-lcd"
```

If you already registered it with `schtasks`, you can fix just the settings:

```powershell
Set-ScheduledTask -TaskName "jonsbo-lcd" -Settings (New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew)
```

Update: tray menu "Exit" → overwrite the exe → `Start-ScheduledTask -TaskName "jonsbo-lcd"`
Uninstall: `Unregister-ScheduledTask -TaskName "jonsbo-lcd" -Confirm:$false`

If you registered it under the old name (`th240-lcd`): exit from the tray → `Unregister-ScheduledTask -TaskName "th240-lcd" -Confirm:$false` → register `jonsbo-lcd` as above. Your settings (`%LOCALAPPDATA%\th240-lcd\config.txt`) are copied to the new folder automatically on first run.

## Options

| Option | Description |
|---|---|
| `--dump` | Print diagnostics, 5 seconds of readings and the fan channel list, then exit |
| `--fahrenheit` | Show Fahrenheit in the monitor window (also saved to settings; the LCD always uses Celsius) |
| `--frame-ms N` | Panel send interval (default 200) |
| `--sensor-ms N` | Sensor refresh interval (default 1000) |
| `--display-mode 0/1` | Display mode byte for Ocypus/Ruituo panels |

## System tray

When running, a round gauge icon appears in the taskbar tray. The number in the middle is the current CPU temperature, and the gauge is blue below 60°C, orange below 80°C and red above that.

- **Left click**: the monitor window. It always stays on top and does not close until you press the close (✕) button in the top-right corner. Drag the header to move it; the position is kept the next time you open it (while the program is running). If it is already open, it is brought to the front.
  - CPU / GPU: temperature gauge, load, power, clock
  - Fan / pump: RPM of the motherboard header chosen in settings
  - Memory load
  - Panel connection status
  - Gear in the top-right corner: settings window
- **Settings window**
  - Language: 한국어 / English
  - Temperature unit: Celsius / Fahrenheit. **Applies to the monitor window and tray only**; the LCD always shows Celsius (the LCD temperature field has 2 digits and a fixed Celsius symbol, so Fahrenheit values look wrong; values above 99 are shown as 99)
  - CPU field: temperature / load
  - Fan / pump RPM: which motherboard header to send to the panel's FAN and PUMP fields (the current RPM is shown alongside; "not shown" is also an option)
  - Read GPU (NVIDIA / AMD / Intel): off by default. The packet has GPU fields, so this is kept for other panels in the same family. When off, no GPU library is loaded and zeros are sent.
- **Right click**: menu (Open monitor, Settings, Exit)
- If the panel is not connected, the icon tooltip and the monitor window say so.
- Settings take effect on the panel immediately and are saved to `%LOCALAPPDATA%\jonsbo-lcd\config.txt`.
- The windows follow the Windows light/dark theme and are drawn sharply at each monitor's DPI (GDI+, loaded at runtime). Rounded corners apply on Windows 11 only.
- Because the program runs as administrator, the Explorer restart notification (`TaskbarCreated`) is allowed through the UIPI filter, and if the tray is not ready right after logon, registration is retried every second.

If you set the CPU field to "load", the load value is sent in the CPU temperature slot (offsets 3, 4). This does not depend on the panel firmware, so it works the same on every supported PID (2007, 2009, 200A).

`config.txt` format:

```
lang=ko        # ko | en
unit=c         # c | f (monitor window only; the LCD always uses Celsius)
cpu=temp       # temp | load
gpu=off        # off | on (read GPU)
fan=0          # fan channel number (from the --dump list) | none
pump=1         # pump channel number | none
```

The defaults are `fan=0` (first channel, usually CPU_FAN) and `pump=1` (second channel, PUMP_FAN on the MSI NCT6687D). Header order differs from board to board, so pick the header you actually plugged into from the `--dump` list or the settings window.

## Fan/pump RPM (Super I/O)

Both configuration ports, 0x2E and 0x4E, are probed, and a separate LpcIO module instance is opened for each chip found. The register layout follows the LibreHardwareMonitor implementation.
While reading, the program holds the named mutex `Global\Access_ISABUS.HTP.Method`, the same one other monitoring tools (LibreHardwareMonitor, HWiNFO, FanControl and others) use, so running them together does not interleave register access.

| Chip | Typical boards | Method | Status |
|---|---|---|---|
| Nuvoton NCT6687D | MSI 600/700 series | EC page, RPM registers from 0x140 (8 channels) | **Verified on hardware** (MSI PRO B760M-A DDR4 II) |
| Nuvoton NCT6779D, NCT6791D–NCT6799D | ASUS, ASRock, some MSI | Bank 4, RPM registers from 0x4C0 (5–7 channels) | Not tested on hardware |
| ITE IT86xx / IT87xx (16-bit counters) | Gigabyte | 1,350,000 / (count × 2) | Not tested on hardware |

- Untested chips use a predicted implementation that reads the same registers as the public implementation (LHM). If the values look wrong, check the `--dump` output.
- On NCT6791D and later chips, the HWM I/O space lock bit (configuration register 0x28, bit 4) is cleared, as LHM does. This is the only configuration change written to the Super I/O (apart from the enter/exit keys).
- IT8705F/IT8712F (8-bit counters), Fintek and ASUS EC (0x25C) sensors are not supported.
- RPM is per motherboard header. If the TH-240's pump or fans are connected to SATA power or a hub instead of a motherboard header, they cannot be read.

## AMD CPU support (not tested on hardware)

> **This feature has not been tested on real AMD hardware.** The development PC is Intel (i9-14900KF), so the AMD path is a predicted implementation that follows public documentation and other implementations. If the values look wrong, please share your `--dump` output and CPU model.

When CPUID reports a Zen-family CPU (family 17h–1Ah: Ryzen 1000–9000, Threadripper, EPYC), the `AMDFamily17` module is used instead of IntelMSR. Older AMD CPUs (Bulldozer and so on) are not supported.

| Item | Source | Calculation | Notes |
|---|---|---|---|
| Temperature | SMN `0x59800` (THM_TCON_CUR_TMP) | bits 31:21 × 0.125°C, −49°C when the range-select bit (19) is set or TJ_SEL (17:16) = 3 | Same as Linux k10temp. This is Tctl; the 1600X/1700X/1800X (−20), 2700X (−10) and Threadripper 19xx/29xx (−27) are corrected to Tdie |
| Power | MSR `0xC0010299` / `0xC001029B` | RAPL package energy counter delta ÷ time | Same method as Intel |
| Clock | APERF/MPERF (`0xC00000E8`/`0xC00000E7`), P0 definition `0xC0010064` | P0 frequency × ΔAPERF/ΔMPERF, maximum across all logical cores | Effective clock. Falls back to FID/DID from HW_PSTATE_STATUS on failure. P0 = FID/DID × 200 MHz (17h–19h), FID × 5 MHz (1Ah) |
| VID | HW_PSTATE_STATUS `0xC0010293` | SVI2: 1.55 − 0.00625 × VID, SVI3 (Zen 4 and later): 0.245 + 0.005 × VID | Requested voltage, which can differ from the actual core voltage. The SVI3 detection (19h 10h–1Fh, 60h–7Fh, A0h–AFh, all of 1Ah) and the position of the 9th VID bit are especially uncertain |

- SMN reads are done while holding the mutex `Global\Access_PCI`, the same one other monitoring tools use.
- Per-CCD temperatures, SoC power and Ryzen SMU values are not read.

## Single instance

A named mutex (`Global\jonsbo-lcd-single-instance`) allows only one instance at a time. If one is already running, a newly started process exits right away, before opening PawnIO/NVML. `--dump` does not write to the panel, so it can run alongside the resident instance.

## Known limitations

- Intel CPU clock is the highest current multiplier across all logical cores × 100 MHz, and VID is that core's value.
- With more than 64 logical CPUs (two or more processor groups), only the first 64 are read.
- Only one GPU is read (a discrete GPU that reports temperature is preferred, otherwise the integrated GPU). If you turn GPU reading off while running, the GPU library that was already loaded stays in memory until the next run.

## License

- This project's code: MIT
- `assets/IntelMSR.bin`, `assets/AMDFamily17.bin`, `assets/LpcIO.bin`: signed PawnIO.Modules 0.2.11 modules, LGPL-2.1 (`assets/COPYING`)
