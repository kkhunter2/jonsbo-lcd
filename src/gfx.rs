//! 그리기 도우미: GDI+ flat API(gdiplus.dll 런타임 로드), 테마(라이트/다크), DWM 창 스타일, 트레이 아이콘 생성.
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

type P = *mut c_void;
type St = i32;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> RectF {
        RectF::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

#[repr(C)]
struct StartupInput {
    version: u32,
    callback: P,
    suppress_bg: BOOL,
    suppress_codecs: BOOL,
}

#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    scan0: *mut u8,
    reserved: usize,
}

struct Api {
    CreateFromHDC: unsafe extern "system" fn(HANDLE, *mut P) -> St,
    DeleteGraphics: unsafe extern "system" fn(P) -> St,
    SetSmoothingMode: unsafe extern "system" fn(P, i32) -> St,
    SetTextRenderingHint: unsafe extern "system" fn(P, i32) -> St,
    SetPixelOffsetMode: unsafe extern "system" fn(P, i32) -> St,
    ScaleWorldTransform: unsafe extern "system" fn(P, f32, f32, i32) -> St,
    GraphicsClear: unsafe extern "system" fn(P, u32) -> St,
    CreateSolidFill: unsafe extern "system" fn(u32, *mut P) -> St,
    DeleteBrush: unsafe extern "system" fn(P) -> St,
    CreatePen1: unsafe extern "system" fn(u32, f32, i32, *mut P) -> St,
    DeletePen: unsafe extern "system" fn(P) -> St,
    SetPenStartCap: unsafe extern "system" fn(P, i32) -> St,
    SetPenEndCap: unsafe extern "system" fn(P, i32) -> St,
    CreatePath: unsafe extern "system" fn(i32, *mut P) -> St,
    DeletePath: unsafe extern "system" fn(P) -> St,
    AddPathArc: unsafe extern "system" fn(P, f32, f32, f32, f32, f32, f32) -> St,
    ClosePathFigure: unsafe extern "system" fn(P) -> St,
    FillPath: unsafe extern "system" fn(P, P, P) -> St,
    DrawPath: unsafe extern "system" fn(P, P, P) -> St,
    DrawArc: unsafe extern "system" fn(P, P, f32, f32, f32, f32, f32, f32) -> St,
    FillEllipse: unsafe extern "system" fn(P, P, f32, f32, f32, f32) -> St,
    CreateFontFamilyFromName: unsafe extern "system" fn(*const u16, P, *mut P) -> St,
    CreateFont: unsafe extern "system" fn(P, f32, i32, i32, *mut P) -> St,
    DeleteFont: unsafe extern "system" fn(P) -> St,
    StringFormatGetGenericTypographic: unsafe extern "system" fn(*mut P) -> St,
    CloneStringFormat: unsafe extern "system" fn(P, *mut P) -> St,
    DeleteStringFormat: unsafe extern "system" fn(P) -> St,
    SetStringFormatFlags: unsafe extern "system" fn(P, i32) -> St,
    SetStringFormatAlign: unsafe extern "system" fn(P, i32) -> St,
    SetStringFormatLineAlign: unsafe extern "system" fn(P, i32) -> St,
    SetStringFormatTrimming: unsafe extern "system" fn(P, i32) -> St,
    DrawString: unsafe extern "system" fn(P, *const u16, i32, P, *const RectF, P, P) -> St,
    MeasureString: unsafe extern "system" fn(P, *const u16, i32, P, *const RectF, P, *mut RectF, *mut i32, *mut i32) -> St,
    CreateBitmapFromScan0: unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut P) -> St,
    GetImageGraphicsContext: unsafe extern "system" fn(P, *mut P) -> St,
    BitmapLockBits: unsafe extern "system" fn(P, *const [i32; 4], u32, i32, *mut BitmapData) -> St,
    BitmapUnlockBits: unsafe extern "system" fn(P, *mut BitmapData) -> St,
    DisposeImage: unsafe extern "system" fn(P) -> St,
    _dll: Dll,
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let d = Dll::load("gdiplus.dll")?;
        let startup: unsafe extern "system" fn(*mut usize, *const StartupInput, P) -> St = d.sym("GdiplusStartup")?;
        let mut token = 0usize;
        let input = StartupInput { version: 1, callback: std::ptr::null_mut(), suppress_bg: 0, suppress_codecs: 1 };
        if startup(&mut token, &input, std::ptr::null_mut()) != 0 {
            return None;
        }
        Some(Api {
            CreateFromHDC: d.sym("GdipCreateFromHDC")?,
            DeleteGraphics: d.sym("GdipDeleteGraphics")?,
            SetSmoothingMode: d.sym("GdipSetSmoothingMode")?,
            SetTextRenderingHint: d.sym("GdipSetTextRenderingHint")?,
            SetPixelOffsetMode: d.sym("GdipSetPixelOffsetMode")?,
            ScaleWorldTransform: d.sym("GdipScaleWorldTransform")?,
            GraphicsClear: d.sym("GdipGraphicsClear")?,
            CreateSolidFill: d.sym("GdipCreateSolidFill")?,
            DeleteBrush: d.sym("GdipDeleteBrush")?,
            CreatePen1: d.sym("GdipCreatePen1")?,
            DeletePen: d.sym("GdipDeletePen")?,
            SetPenStartCap: d.sym("GdipSetPenStartCap")?,
            SetPenEndCap: d.sym("GdipSetPenEndCap")?,
            CreatePath: d.sym("GdipCreatePath")?,
            DeletePath: d.sym("GdipDeletePath")?,
            AddPathArc: d.sym("GdipAddPathArc")?,
            ClosePathFigure: d.sym("GdipClosePathFigure")?,
            FillPath: d.sym("GdipFillPath")?,
            DrawPath: d.sym("GdipDrawPath")?,
            DrawArc: d.sym("GdipDrawArc")?,
            FillEllipse: d.sym("GdipFillEllipse")?,
            CreateFontFamilyFromName: d.sym("GdipCreateFontFamilyFromName")?,
            CreateFont: d.sym("GdipCreateFont")?,
            DeleteFont: d.sym("GdipDeleteFont")?,
            StringFormatGetGenericTypographic: d.sym("GdipStringFormatGetGenericTypographic")?,
            CloneStringFormat: d.sym("GdipCloneStringFormat")?,
            DeleteStringFormat: d.sym("GdipDeleteStringFormat")?,
            SetStringFormatFlags: d.sym("GdipSetStringFormatFlags")?,
            SetStringFormatAlign: d.sym("GdipSetStringFormatAlign")?,
            SetStringFormatLineAlign: d.sym("GdipSetStringFormatLineAlign")?,
            SetStringFormatTrimming: d.sym("GdipSetStringFormatTrimming")?,
            DrawString: d.sym("GdipDrawString")?,
            MeasureString: d.sym("GdipMeasureString")?,
            CreateBitmapFromScan0: d.sym("GdipCreateBitmapFromScan0")?,
            GetImageGraphicsContext: d.sym("GdipGetImageGraphicsContext")?,
            BitmapLockBits: d.sym("GdipBitmapLockBits")?,
            BitmapUnlockBits: d.sym("GdipBitmapUnlockBits")?,
            DisposeImage: d.sym("GdipDisposeImage")?,
            _dll: d,
        })
    })
    .as_ref()
}

// ---------------------------------------------------------------- 글꼴

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// 본문 (한국어면 맑은 고딕)
    Text,
    /// 제목/강조 (Segoe UI Semibold, 한국어면 맑은 고딕 굵게)
    Strong,
    /// 숫자 (Segoe UI Semibold)
    Num,
    /// 아이콘 글꼴 (Segoe Fluent Icons / Segoe MDL2 Assets)
    Icon,
}

#[derive(Clone, Copy)]
pub struct Font {
    pub face: Face,
    pub size: f32,
}

pub const fn font(face: Face, size: f32) -> Font {
    Font { face, size }
}

const FAMILY_NAMES: [&[&str]; 5] = [
    &["Segoe UI"],
    &["Segoe UI Semibold", "Segoe UI"],
    &["Malgun Gothic", "Segoe UI"],
    &["Segoe Fluent Icons", "Segoe MDL2 Assets"],
    &["Segoe UI Semibold", "Segoe UI"],
];

thread_local! {
    /// 글꼴 패밀리 캐시 (UI 스레드 전용). 0 = 아직 안 만듦, usize::MAX = 없음.
    static FAMILIES: RefCell<[usize; 5]> = const { RefCell::new([0; 5]) };
}

/// (패밀리, 굵게 여부)
fn family(api: &Api, face: Face) -> Option<(P, bool)> {
    let ko = crate::settings::lang() == crate::settings::Lang::Ko;
    let (idx, bold) = match face {
        Face::Text if ko => (2, false),
        Face::Strong if ko => (2, true),
        Face::Text => (0, false),
        Face::Strong => (1, false),
        Face::Icon => (3, false),
        Face::Num => (4, false),
    };
    FAMILIES.with(|f| {
        let mut f = f.borrow_mut();
        if f[idx] == 0 {
            f[idx] = usize::MAX;
            for name in FAMILY_NAMES[idx] {
                let mut fam = std::ptr::null_mut();
                if unsafe { (api.CreateFontFamilyFromName)(wide(name).as_ptr(), std::ptr::null_mut(), &mut fam) } == 0 {
                    f[idx] = fam as usize;
                    break;
                }
            }
        }
        (f[idx] != usize::MAX).then(|| (f[idx] as P, bold))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left = 0,
    Center = 1,
    Right = 2,
}

// ---------------------------------------------------------------- 캔버스

/// GDI+ Graphics 래퍼. 좌표는 논리 픽셀(96 DPI 기준)이며 생성 시 배율을 적용한다.
pub struct Canvas {
    api: &'static Api,
    g: P,
    fmt: P,
}

const UNIT_PIXEL: i32 = 2;

impl Canvas {
    /// # Safety
    /// hdc는 유효한 DC여야 한다.
    pub unsafe fn from_hdc(hdc: HANDLE, scale: f32) -> Option<Canvas> {
        let api = api()?;
        let mut g = std::ptr::null_mut();
        if (api.CreateFromHDC)(hdc, &mut g) != 0 {
            return None;
        }
        Canvas::init(api, g, scale, 5 /* ClearTypeGridFit: 불투명 배경 */)
    }

    /// g의 소유권을 가져간다 (실패해도 지운다).
    unsafe fn init(api: &'static Api, g: P, scale: f32, text_hint: i32) -> Option<Canvas> {
        (api.SetSmoothingMode)(g, 4 /* AntiAlias */);
        (api.SetPixelOffsetMode)(g, 4 /* Half */);
        (api.SetTextRenderingHint)(g, text_hint);
        (api.ScaleWorldTransform)(g, scale, scale, 0);
        let mut generic = std::ptr::null_mut();
        let mut fmt = std::ptr::null_mut();
        if (api.StringFormatGetGenericTypographic)(&mut generic) != 0 || (api.CloneStringFormat)(generic, &mut fmt) != 0 {
            (api.DeleteGraphics)(g);
            return None;
        }
        // NoWrap | LineLimit | NoClip | NoFitBlackBox
        (api.SetStringFormatFlags)(fmt, 0x1000 | 0x2000 | 0x4000 | 0x0004);
        (api.SetStringFormatTrimming)(fmt, 3 /* EllipsisCharacter */);
        (api.SetStringFormatLineAlign)(fmt, 1 /* Center */);
        Some(Canvas { api, g, fmt })
    }

    pub fn clear(&self, argb: u32) {
        unsafe { (self.api.GraphicsClear)(self.g, argb) };
    }

    fn with_brush(&self, argb: u32, f: impl FnOnce(P)) {
        let mut b = std::ptr::null_mut();
        unsafe {
            if (self.api.CreateSolidFill)(argb, &mut b) == 0 {
                f(b);
                (self.api.DeleteBrush)(b);
            }
        }
    }

    fn with_pen(&self, argb: u32, width: f32, round: bool, f: impl FnOnce(P)) {
        let mut p = std::ptr::null_mut();
        unsafe {
            if (self.api.CreatePen1)(argb, width, UNIT_PIXEL, &mut p) == 0 {
                if round {
                    (self.api.SetPenStartCap)(p, 2);
                    (self.api.SetPenEndCap)(p, 2);
                }
                f(p);
                (self.api.DeletePen)(p);
            }
        }
    }

    fn with_round_path(&self, r: RectF, rad: f32, f: impl FnOnce(P)) {
        let a = self.api;
        let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.01);
        let d = rad * 2.0;
        let mut p = std::ptr::null_mut();
        unsafe {
            if (a.CreatePath)(0, &mut p) != 0 {
                return;
            }
            (a.AddPathArc)(p, r.x, r.y, d, d, 180.0, 90.0);
            (a.AddPathArc)(p, r.right() - d, r.y, d, d, 270.0, 90.0);
            (a.AddPathArc)(p, r.right() - d, r.bottom() - d, d, d, 0.0, 90.0);
            (a.AddPathArc)(p, r.x, r.bottom() - d, d, d, 90.0, 90.0);
            (a.ClosePathFigure)(p);
            f(p);
            (a.DeletePath)(p);
        }
    }

    pub fn fill_round(&self, r: RectF, rad: f32, argb: u32) {
        self.with_round_path(r, rad, |path| self.with_brush(argb, |b| unsafe { (self.api.FillPath)(self.g, b, path); }));
    }

    /// 채우고 안쪽 0.5px에 테두리.
    pub fn card(&self, r: RectF, rad: f32, fill: u32, stroke: u32) {
        self.fill_round(r, rad, fill);
        self.stroke_round(r.inset(0.5), rad, stroke, 1.0);
    }

    pub fn stroke_round(&self, r: RectF, rad: f32, argb: u32, width: f32) {
        self.with_round_path(r, rad, |path| self.with_pen(argb, width, false, |p| unsafe { (self.api.DrawPath)(self.g, p, path); }));
    }

    pub fn ellipse(&self, r: RectF, argb: u32) {
        self.with_brush(argb, |b| unsafe { (self.api.FillEllipse)(self.g, b, r.x, r.y, r.w, r.h); });
    }

    /// 원호. 각도는 도 단위, 0 = 3시 방향, 시계 방향.
    pub fn arc(&self, r: RectF, start: f32, sweep: f32, argb: u32, width: f32) {
        if sweep.abs() < 0.1 {
            return;
        }
        self.with_pen(argb, width, true, |p| unsafe { (self.api.DrawArc)(self.g, p, r.x, r.y, r.w, r.h, start, sweep); });
    }

    fn with_font(&self, f: Font, cb: impl FnOnce(P)) {
        let Some((fam, bold)) = family(self.api, f.face) else { return };
        let mut font = std::ptr::null_mut();
        unsafe {
            if (self.api.CreateFont)(fam, f.size, bold as i32, UNIT_PIXEL, &mut font) == 0 {
                cb(font);
                (self.api.DeleteFont)(font);
            }
        }
    }

    /// 사각형 안에 한 줄 텍스트 (세로 가운데, 넘치면 말줄임).
    pub fn text(&self, s: &str, r: RectF, f: Font, argb: u32, align: Align) {
        let w: Vec<u16> = s.encode_utf16().collect();
        self.with_font(f, |font| {
            self.with_brush(argb, |b| unsafe {
                (self.api.SetStringFormatAlign)(self.fmt, align as i32);
                (self.api.DrawString)(self.g, w.as_ptr(), w.len() as i32, font, &r, self.fmt, b);
            })
        });
    }

    /// 한 줄 텍스트의 폭 (논리 픽셀).
    pub fn measure(&self, s: &str, f: Font) -> f32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut out = RectF::default();
        self.with_font(f, |font| unsafe {
            (self.api.SetStringFormatAlign)(self.fmt, 0);
            let layout = RectF::new(0.0, 0.0, 10000.0, 1000.0);
            (self.api.MeasureString)(self.g, w.as_ptr(), w.len() as i32, font, &layout, self.fmt, &mut out, std::ptr::null_mut(), std::ptr::null_mut());
        });
        out.w
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            (self.api.DeleteStringFormat)(self.fmt);
            (self.api.DeleteGraphics)(self.g);
        }
    }
}

// ---------------------------------------------------------------- 테마

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: u32,
    pub card: u32,
    pub stroke: u32,
    pub text: u32,
    pub text2: u32,
    pub text3: u32,
    pub control: u32,
    pub control_hover: u32,
    pub track: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub ok: u32,
    pub warm: u32,
    pub hot: u32,
}

pub const DARK: Theme = Theme {
    dark: true,
    bg: 0xFF20_2020,
    card: 0xFF2B_2B2B,
    stroke: 0xFF35_3535,
    text: 0xFFFF_FFFF,
    text2: 0xFFC5_C5C5,
    text3: 0xFF8A_8A8A,
    control: 0xFF37_3737,
    control_hover: 0xFF42_4242,
    track: 0xFF3A_3A3A,
    accent: 0xFF60_CDFF,
    on_accent: 0xFF00_0000,
    ok: 0xFF6C_CB5F,
    warm: 0xFFFF_B547,
    hot: 0xFFFF_6B6B,
};

const LIGHT: Theme = Theme {
    dark: false,
    bg: 0xFFF3_F3F3,
    card: 0xFFFF_FFFF,
    stroke: 0xFFE3_E3E3,
    text: 0xFF1B_1B1B,
    text2: 0xFF5D_5D5D,
    text3: 0xFF8A_8A8A,
    control: 0xFFF4_F4F4,
    control_hover: 0xFFEA_EAEA,
    track: 0xFFE6_E6E6,
    accent: 0xFF00_5FB8,
    on_accent: 0xFFFF_FFFF,
    ok: 0xFF0F_7B0F,
    warm: 0xFFD9_7800,
    hot: 0xFFC4_2B1C,
};

/// 시스템 앱 테마(설정 > 개인 설정 > 색)를 따른다.
pub fn theme() -> Theme {
    if system_dark() { DARK } else { LIGHT }
}

fn system_dark() -> bool {
    type RegGetValueW = unsafe extern "system" fn(isize, *const u16, *const u16, u32, *mut u32, *mut c_void, *mut u32) -> i32;
    static F: OnceLock<Option<(RegGetValueW, Dll)>> = OnceLock::new();
    let Some((f, _)) = F.get_or_init(|| unsafe {
        let d = Dll::load("advapi32.dll")?;
        Some((d.sym("RegGetValueW")?, d))
    }) else {
        return true;
    };
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val = wide("AppsUseLightTheme");
    let mut data = 1u32;
    let mut size = 4u32;
    let rc = unsafe {
        f(0x8000_0001u32 as i32 as isize, key.as_ptr(), val.as_ptr(), 0x10 /* RRF_RT_REG_DWORD */, std::ptr::null_mut(), &mut data as *mut u32 as *mut c_void, &mut size)
    };
    rc == 0 && data == 0
}

/// 온도(°C)에 따른 색: 60 미만 / 80 미만 / 그 이상.
pub fn temp_color(t: &Theme, celsius: f64) -> u32 {
    if celsius >= 80.0 {
        t.hot
    } else if celsius >= 60.0 {
        t.warm
    } else {
        t.accent
    }
}

fn colorref(argb: u32) -> u32 {
    ((argb & 0xFF) << 16) | (argb & 0xFF00) | ((argb >> 16) & 0xFF)
}

// ---------------------------------------------------------------- DWM / 메뉴 테마

type DwmSet = unsafe extern "system" fn(HANDLE, u32, *const c_void, u32) -> i32;

fn dwm_set() -> Option<DwmSet> {
    static F: OnceLock<Option<(DwmSet, Dll)>> = OnceLock::new();
    F.get_or_init(|| unsafe {
        let d = Dll::load("dwmapi.dll")?;
        Some((d.sym("DwmSetWindowAttribute")?, d))
    })
    .as_ref()
    .map(|f| f.0)
}

/// 다크 제목 표시줄, 둥근 모서리(Windows 11), 제목 표시줄/테두리 색. 지원하지 않는 OS에서는 무시된다.
///
/// # Safety
/// hwnd는 유효한 창이어야 한다.
pub unsafe fn style_window(hwnd: HANDLE, t: &Theme, caption: bool) {
    let Some(set) = dwm_set() else { return };
    let dark: u32 = t.dark as u32;
    set(hwnd, 20 /* USE_IMMERSIVE_DARK_MODE */, &dark as *const u32 as *const c_void, 4);
    let round: u32 = 2; // DWMWCP_ROUND
    set(hwnd, 33 /* WINDOW_CORNER_PREFERENCE */, &round as *const u32 as *const c_void, 4);
    let border = colorref(if t.dark { 0xFF40_4040 } else { 0xFFD0_D0D0 });
    set(hwnd, 34 /* BORDER_COLOR */, &border as *const u32 as *const c_void, 4);
    if caption {
        let c = colorref(t.bg);
        set(hwnd, 35 /* CAPTION_COLOR */, &c as *const u32 as *const c_void, 4);
    }
}

/// 팝업 메뉴(트레이 메뉴, 드롭다운)를 시스템 테마에 맞춘다. uxtheme 비공개 서수 135/136 (Windows 10 1903+).
pub fn menu_theme(dark: bool) {
    type SetMode = unsafe extern "system" fn(i32) -> i32;
    type Flush = unsafe extern "system" fn();
    static F: OnceLock<Option<(SetMode, Flush, Dll)>> = OnceLock::new();
    if let Some((set, flush, _)) = F.get_or_init(|| unsafe {
        let d = Dll::load("uxtheme.dll")?;
        Some((d.ord(135)?, d.ord(136)?, d))
    }) {
        unsafe {
            set(if dark { 2 /* ForceDark */ } else { 3 /* ForceLight */ });
            flush();
        }
    }
}

// ---------------------------------------------------------------- 아이콘

/// 원형 게이지 아이콘의 픽셀 (ARGB, 알파 미리곱 안 함, 위에서 아래로). frac = 0..1 채움 비율, label = 가운데 숫자.
pub fn icon_pixels(size: i32, frac: f32, color: u32, label: Option<&str>) -> Option<Vec<u32>> {
    let a = api()?;
    unsafe {
        let mut bmp = std::ptr::null_mut();
        if (a.CreateBitmapFromScan0)(size, size, 0, PIXEL_ARGB, std::ptr::null_mut(), &mut bmp) != 0 {
            return None;
        }
        let mut g = std::ptr::null_mut();
        if (a.GetImageGraphicsContext)(bmp, &mut g) == 0 {
            if let Some(c) = Canvas::init(a, g, 1.0, 4 /* AntiAlias: 투명 배경 */) {
                let s = size as f32;
                let stroke = (s * 0.125).max(2.0);
                c.clear(0);
                // 안쪽 원판: 밝은/어두운 작업 표시줄 모두에서 숫자가 보이도록
                c.ellipse(RectF::new(stroke * 0.5, stroke * 0.5, s - stroke, s - stroke), 0xF016_1A20);
                let ring = RectF::new(stroke / 2.0, stroke / 2.0, s - stroke, s - stroke);
                c.arc(ring, 135.0, 270.0, 0x55FF_FFFF, stroke);
                c.arc(ring, 135.0, 270.0 * frac.clamp(0.02, 1.0), color, stroke);
                if let Some(l) = label {
                    let fs = if l.chars().count() >= 3 { s * 0.36 } else { s * 0.46 };
                    c.text(l, RectF::new(0.0, -s * 0.03, s, s), font(Face::Num, fs), 0xFFFF_FFFF, Align::Center);
                }
            } // Canvas가 Graphics를 지운다 (실패 시 init이 지움)
        }
        let mut data: BitmapData = std::mem::zeroed();
        let rect = [0, 0, size, size];
        let mut out = None;
        if (a.BitmapLockBits)(bmp, &rect, 1 /* Read */, PIXEL_ARGB, &mut data) == 0 {
            let mut px = Vec::with_capacity((size * size) as usize);
            for y in 0..size as isize {
                let row = data.scan0.offset(y * data.stride as isize) as *const u32;
                px.extend_from_slice(std::slice::from_raw_parts(row, size as usize));
            }
            (a.BitmapUnlockBits)(bmp, &mut data);
            out = Some(px);
        }
        (a.DisposeImage)(bmp);
        out
    }
}

const PIXEL_ARGB: i32 = 0x0026_200A; // PixelFormat32bppARGB

#[repr(C)]
struct BITMAPINFOHEADER {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct ICONINFO {
    icon: BOOL,
    x_hot: u32,
    y_hot: u32,
    mask: HANDLE,
    color: HANDLE,
}

struct IconApi {
    CreateDIBSection: unsafe extern "system" fn(HANDLE, *const BITMAPINFOHEADER, u32, *mut *mut u8, HANDLE, u32) -> HANDLE,
    CreateBitmap: unsafe extern "system" fn(i32, i32, u32, u32, *const c_void) -> HANDLE,
    DeleteObject: unsafe extern "system" fn(HANDLE) -> BOOL,
    CreateIconIndirect: unsafe extern "system" fn(*const ICONINFO) -> HANDLE,
    _dlls: [Dll; 2],
}

/// 게이지 아이콘 HICON (32비트 알파). 실패하면 null. DestroyIcon으로 지운다.
pub fn make_icon(size: i32, frac: f32, color: u32, label: Option<&str>) -> HANDLE {
    static API: OnceLock<Option<IconApi>> = OnceLock::new();
    let Some(ia) = API.get_or_init(|| unsafe {
        let g = Dll::load("gdi32.dll")?;
        let u = Dll::load("user32.dll")?;
        Some(IconApi {
            CreateDIBSection: g.sym("CreateDIBSection")?,
            CreateBitmap: g.sym("CreateBitmap")?,
            DeleteObject: g.sym("DeleteObject")?,
            CreateIconIndirect: u.sym("CreateIconIndirect")?,
            _dlls: [g, u],
        })
    }) else {
        return std::ptr::null_mut();
    };
    let Some(px) = icon_pixels(size, frac, color, label) else { return std::ptr::null_mut() };
    unsafe {
        let bih = BITMAPINFOHEADER {
            size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            width: size,
            height: -size, // 위에서 아래로
            planes: 1,
            bit_count: 32,
            compression: 0,
            size_image: 0,
            x_ppm: 0,
            y_ppm: 0,
            clr_used: 0,
            clr_important: 0,
        };
        let mut bits = std::ptr::null_mut();
        let color_bmp = (ia.CreateDIBSection)(std::ptr::null_mut(), &bih, 0, &mut bits, std::ptr::null_mut(), 0);
        if color_bmp.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        // 메모리상 BGRA = 리틀엔디언 u32 ARGB
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
        // 알파가 있는 32비트 색 비트맵이면 마스크는 무시되지만 있어야 한다 (전부 0)
        let mask_bytes = vec![0u8; (((size + 15) / 16) * 2 * size) as usize];
        let mask = (ia.CreateBitmap)(size, size, 1, 1, mask_bytes.as_ptr() as *const c_void);
        let info = ICONINFO { icon: 1, x_hot: 0, y_hot: 0, mask, color: color_bmp };
        let icon = (ia.CreateIconIndirect)(&info);
        (ia.DeleteObject)(color_bmp);
        if !mask.is_null() {
            (ia.DeleteObject)(mask);
        }
        icon
    }
}

#[cfg(test)]
mod tests {
    /// 실행 파일 아이콘(assets/app.ico)을 다시 만든다. 트레이 아이콘과 같은 게이지 모양.
    /// `cargo test --release write_app_ico -- --ignored` 로 실행, build.rs가 exe에 넣는다.
    #[test]
    #[ignore]
    fn write_app_ico() {
        let sizes = [16, 20, 24, 32, 40, 48, 64, 128];
        let mut images = Vec::new();
        for s in sizes {
            let px = super::icon_pixels(s, 0.62, super::DARK.accent, Some("°C")).expect("GDI+");
            // 32비트 BMP 아이콘: 헤더(높이 2배) + 아래에서 위로 BGRA + AND 마스크
            let mut b = Vec::new();
            for v in [40u32, s as u32, 2 * s as u32] {
                b.extend_from_slice(&v.to_le_bytes());
            }
            b.extend_from_slice(&1u16.to_le_bytes());
            b.extend_from_slice(&32u16.to_le_bytes());
            let mask_row = ((s as usize).div_ceil(32)) * 4;
            let img = (s * s * 4) as usize + mask_row * s as usize;
            for v in [0u32, img as u32, 0, 0, 0, 0] {
                b.extend_from_slice(&v.to_le_bytes());
            }
            for y in (0..s as usize).rev() {
                for x in 0..s as usize {
                    b.extend_from_slice(&px[y * s as usize + x].to_le_bytes());
                }
            }
            for y in (0..s as usize).rev() {
                let mut row = vec![0u8; mask_row];
                for x in 0..s as usize {
                    if px[y * s as usize + x] >> 24 == 0 {
                        row[x / 8] |= 0x80 >> (x % 8);
                    }
                }
                b.extend_from_slice(&row);
            }
            images.push((s, b));
        }
        let mut ico = Vec::new();
        for v in [0u16, 1, images.len() as u16] {
            ico.extend_from_slice(&v.to_le_bytes());
        }
        let mut off = 6 + 16 * images.len();
        for (s, b) in &images {
            ico.extend_from_slice(&[*s as u8, *s as u8, 0, 0]);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(b.len() as u32).to_le_bytes());
            ico.extend_from_slice(&(off as u32).to_le_bytes());
            off += b.len();
        }
        for (_, b) in &images {
            ico.extend_from_slice(b);
        }
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app.ico"), ico).unwrap();
    }

    /// ICON_OUT 폴더가 있으면 아이콘 픽셀을 원시 ARGB로 저장한다 (눈으로 확인용).
    #[test]
    fn icon_renders() {
        let px = super::icon_pixels(24, 0.45, super::DARK.accent, Some("45")).expect("GDI+");
        assert_eq!(px.len(), 24 * 24);
        assert!(px.iter().any(|p| p >> 24 == 0xFF), "불투명 픽셀 없음");
        assert_eq!(px[0] >> 24, 0, "모서리는 투명");
        assert!(!super::make_icon(24, 0.45, super::DARK.accent, Some("45")).is_null());
        if let Ok(dir) = std::env::var("ICON_OUT") {
            for (name, size, frac, c, label) in [("i16", 16, 0.45, super::DARK.accent, Some("45")), ("i24", 24, 0.45, super::DARK.accent, Some("45")), ("i24w", 24, 0.72, super::DARK.warm, Some("72")), ("i24h", 24, 0.88, super::DARK.hot, Some("88")), ("i32", 32, 0.45, super::DARK.accent, Some("113")), ("b32", 32, 0.72, super::DARK.accent, None)] {
                let px = super::icon_pixels(size, frac, c, label).unwrap();
                let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
                std::fs::write(format!("{dir}\\{name}_{size}.raw"), bytes).unwrap();
            }
        }
    }
}
