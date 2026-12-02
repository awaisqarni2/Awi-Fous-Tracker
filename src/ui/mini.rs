//! The compact taskbar-docked capsule widget.
//!
//! A small, resizable, non-activating always-on-top capsule designed to fit
//! directly into the Windows taskbar without stealing focus or popping up
//! separate windows. Supports Large and Small sizes, taskbar fitting, position
//! locking, Focus sessions, and a live Stopwatch Timer.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{Display, PillSize, TaskbarDock};
use crate::timer::{Mode, Phase, State};
use crate::ui::app::App;
use crate::ui::wide;

const CLASS: &str = "TaskbarFocusMini";

const MIN_W: i32 = 96;
const MIN_H: i32 = 28;
const LARGE_W: i32 = 178;
const SMALL_W: i32 = 122;
const LABEL_MIN_H: i32 = 58;
const DRAG_SLOP: i32 = 4;
const RESIZE_MARGIN: i32 = 6;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((b as u32) << 16 | (g as u32) << 8 | r as u32)
}

const BG: COLORREF = rgb(0x18, 0x18, 0x1C);
const BG_IDLE: COLORREF = rgb(0x1E, 0x1E, 0x23);
const BORDER: COLORREF = rgb(0x34, 0x34, 0x3C);
const TRACK: COLORREF = rgb(0x2C, 0x2C, 0x34);
const PILL_BG: COLORREF = rgb(0x26, 0x26, 0x2D);
const PILL_HOVER: COLORREF = rgb(0x35, 0x35, 0x40);
const RESET_HOVER: COLORREF = rgb(0x2E, 0x2E, 0x38);
const TEXT_RUNNING: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const TEXT_PAUSED: COLORREF = rgb(0x94, 0x94, 0x9C);
const LABEL_ACTIVE: COLORREF = rgb(0xE8, 0xE8, 0xEE);
const LABEL_DIM: COLORREF = rgb(0x9A, 0x9A, 0xA4);
const MUTED_ACCENT: COLORREF = rgb(0x78, 0x78, 0x82);

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitZone {
    None,
    ModePill,
    Clock,
    ResetBtn,
}

#[derive(Clone, Copy)]
struct Zones {
    pill: Option<RECT>,
    clock: RECT,
    reset: Option<RECT>,
}

fn zones(w: i32, h: i32, active: bool, stacked: bool, small: bool) -> Zones {
    let bar_h = if stacked {
        (h / 12).clamp(3, 6)
    } else if small {
        2
    } else {
        3
    };
    let body_h = (h - bar_h).max(16);
    if stacked {
        let pad_x = (w / 14).clamp(8, 16);
        let pill_w = 82.min((w - pad_x * 2).max(0));
        let pill = if pill_w >= 56 {
            let left = (w - pill_w) / 2;
            Some(RECT {
                left,
                top: 6,
                right: left + pill_w,
                bottom: 26,
            })
        } else {
            None
        };
        let reset = if active && w >= 120 {
            Some(RECT {
                left: w - pad_x - 24,
                top: 5,
                right: w - pad_x,
                bottom: 27,
            })
        } else {
            None
        };
        let clock = RECT {
            left: pad_x,
            top: 28,
            right: w - pad_x,
            bottom: body_h,
        };
        return Zones { pill, clock, reset };
    }

    let pad_x = if small { 4 } else { 5 };
    let pill = if small && w >= 104 {
        let pill_h = (body_h - 6).clamp(18, 24);
        let top = (body_h - pill_h) / 2;
        Some(RECT {
            left: pad_x,
            top,
            right: pad_x + 32,
            bottom: top + pill_h,
        })
    } else if !small && w >= 148 {
        let pill_h = (body_h - 8).clamp(20, 26);
        let top = (body_h - pill_h) / 2;
        Some(RECT {
            left: pad_x,
            top,
            right: pad_x + 60,
            bottom: top + pill_h,
        })
    } else {
        None
    };

    let reset = if small && active && w >= 114 {
        let btn_s = (body_h - 8).clamp(16, 18);
        let top = (body_h - btn_s) / 2;
        Some(RECT {
            left: w - pad_x - btn_s,
            top,
            right: w - pad_x,
            bottom: top + btn_s,
        })
    } else if !small && active && w >= 162 {
        let btn_s = (body_h - 10).clamp(18, 22);
        let top = (body_h - btn_s) / 2;
        Some(RECT {
            left: w - pad_x - btn_s,
            top,
            right: w - pad_x,
            bottom: top + btn_s,
        })
    } else {
        None
    };

    let clock_left = pill.map_or(pad_x, |r| r.right + if small { 4 } else { 5 });
    let clock_right = reset.map_or(w - pad_x, |r| r.left - 2);
    let clock = RECT {
        left: clock_left,
        top: 0,
        right: clock_right.max(clock_left + 20),
        bottom: body_h,
    };
    Zones { pill, clock, reset }
}

fn rect_contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn hit_test(z: Zones, x: i32, y: i32) -> HitZone {
    if let Some(r) = z.pill {
        if rect_contains(r, x, y) {
            return HitZone::ModePill;
        }
    }
    if let Some(r) = z.reset {
        if rect_contains(r, x, y) {
            return HitZone::ResetBtn;
        }
    }
    if rect_contains(z.clock, x, y) {
        return HitZone::Clock;
    }
    HitZone::None
}

fn state_accent(mode: Mode, state: &State) -> COLORREF {
    match state {
        State::Idle => MUTED_ACCENT,
        State::Paused { .. } | State::StopwatchPaused { .. } => MUTED_ACCENT,
        State::Running { phase, .. } => match phase {
            Phase::Focus => rgb(0xE8, 0x56, 0x3F),
            Phase::ShortBreak | Phase::LongBreak => rgb(0x35, 0xC4, 0x6A),
        },
        State::StopwatchRunning { .. } => match mode {
            Mode::Timer | Mode::Focus => TEXT_RUNNING,
        },
    }
}

fn pill_label(mode: Mode, state: &State, small: bool) -> &'static str {
    if small {
        return match state.phase() {
            Some(Phase::Focus) => "F",
            Some(Phase::ShortBreak | Phase::LongBreak) => "B",
            None => match mode {
                Mode::Focus => "F",
                Mode::Timer => "T",
            },
        };
    }
    match state.phase() {
        Some(Phase::Focus) => "Focus",
        Some(Phase::ShortBreak | Phase::LongBreak) => "Break",
        None => mode.label(),
    }
}

struct State_ {
    app: *mut App,
    font: HFONT,
    font_small: HFONT,
    icon_font: HFONT,
    fitted_for: (i32, i32, bool, bool, i32),
    hover: HitZone,
    tracking_leave: bool,
}

fn size_dims(size: PillSize, tb_h: i32) -> (i32, i32) {
    match size {
        PillSize::Large => (LARGE_W, (tb_h - 8).clamp(32, 42)),
        PillSize::Small => (SMALL_W, (tb_h - 12).clamp(28, 34)),
    }
}

/// Compute a taskbar-aligned `(x, y, w, h)` for the chosen size and dock side.
unsafe fn taskbar_fitted_rect(
    size: PillSize,
    dock: TaskbarDock,
    preferred_x: Option<i32>,
) -> (i32, i32, i32, i32) {
    let tray_class = wide("Shell_TrayWnd");
    if let Ok(taskbar) = FindWindowW(tray_class.as_pcwstr(), PCWSTR::null()) {
        if !taskbar.is_invalid() {
            let mut tb = RECT::default();
            if GetWindowRect(taskbar, &mut tb).is_ok() && tb.right > tb.left {
                let tb_h = tb.bottom - tb.top;
                let (w, h) = size_dims(size, tb_h);
                let y = tb.top + (tb_h - h) / 2;
                let min_x = tb.left + 4;
                let max_x = (tb.right - w - 4).max(min_x);
                let x = match preferred_x {
                    Some(px) => px.clamp(min_x, max_x),
                    None => match dock {
                        TaskbarDock::Left => (tb.left + 12).clamp(min_x, max_x),
                        TaskbarDock::Right => {
                            let notify_class = wide("TrayNotifyWnd");
                            if let Ok(notify) = FindWindowExW(
                                Some(taskbar),
                                None,
                                notify_class.as_pcwstr(),
                                PCWSTR::null(),
                            ) {
                                let mut nr = RECT::default();
                                if !notify.is_invalid() && GetWindowRect(notify, &mut nr).is_ok() {
                                    (nr.left - w - 10).clamp(min_x, max_x)
                                } else {
                                    (tb.right - w - 160).clamp(min_x, max_x)
                                }
                            } else {
                                (tb.right - w - 160).clamp(min_x, max_x)
                            }
                        }
                    },
                };
                return (x, y, w, h);
            }
        }
    }

    let (w, h) = size_dims(size, 48);
    let mut work = RECT::default();
    let _ = SystemParametersInfoW(
        SPI_GETWORKAREA,
        0,
        Some(&mut work as *mut _ as *mut _),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    );
    if work.right > work.left {
        (work.left + 12, (work.bottom - h - 16).max(0), w, h)
    } else {
        (100, 100, w, h)
    }
}

/// Create the compact taskbar capsule window. Returns `None` if creation fails.
pub fn open(app: *mut App, display: &Display) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class.as_pcwstr(),
            hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
            hIcon: crate::ui::app::shared_icon(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let (x, y, w, h) = if display.fit_to_taskbar {
            taskbar_fitted_rect(
                display.pill_size,
                display.taskbar_dock,
                display.mini_geometry.map(|g| g[0]),
            )
        } else {
            match display.mini_geometry {
                Some([gx, gy, gw, gh]) => (gx, gy, gw.max(MIN_W), gh.max(MIN_H)),
                None => taskbar_fitted_rect(display.pill_size, display.taskbar_dock, None),
            }
        };

        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if display.always_on_top {
            ex |= WS_EX_TOPMOST;
        }
        let title = wide("Focus");
        let hwnd = CreateWindowExW(
            ex,
            class.as_pcwstr(),
            title.as_pcwstr(),
            WS_POPUP | WS_THICKFRAME | WS_VISIBLE,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;

        let st = Box::new(State_ {
            app,
            font: HFONT::default(),
            font_small: HFONT::default(),
            icon_font: HFONT::default(),
            fitted_for: (0, 0, false, false, 0),
            hover: HitZone::None,
            tracking_leave: false,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);

        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );

        Some(hwnd)
    }
}

/// Apply the always-on-top setting to an existing window.
pub fn set_topmost(hwnd: HWND, topmost: bool) {
    unsafe {
        let after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(
            hwnd,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Apply size, fit-to-taskbar, and z-order settings to an existing capsule.
pub fn sync_layout(hwnd: HWND, display: &Display) {
    set_topmost(hwnd, display.always_on_top);
    unsafe {
        let (x, y, w, h) = if display.fit_to_taskbar {
            let cur_x = geometry(hwnd)
                .map(|g| g[0])
                .or_else(|| display.mini_geometry.map(|g| g[0]));
            taskbar_fitted_rect(display.pill_size, display.taskbar_dock, cur_x)
        } else {
            let cur = geometry(hwnd);
            let (_, target_h) = size_dims(display.pill_size, 48);
            let target_w = match display.pill_size {
                PillSize::Large => LARGE_W,
                PillSize::Small => SMALL_W,
            };
            match cur {
                Some([cx, cy, _, _]) => (cx, cy, target_w, target_h),
                None => taskbar_fitted_rect(display.pill_size, display.taskbar_dock, None),
            }
        };
        let after = if display.always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(
            hwnd,
            Some(after),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Snap the capsule cleanly to the configured taskbar dock side and size.
pub fn snap_to_dock(hwnd: HWND, display: &Display) {
    set_topmost(hwnd, display.always_on_top);
    unsafe {
        let (x, y, w, h) = taskbar_fitted_rect(display.pill_size, display.taskbar_dock, None);
        let after = if display.always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(hwnd, Some(after), x, y, w, h, SWP_NOACTIVATE);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Ask the window to repaint and keep it above the taskbar without stealing focus.
pub fn refresh(hwnd: HWND, topmost: bool) {
    unsafe {
        if topmost {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Current position and size, for persisting to the config.
pub fn geometry(hwnd: HWND) -> Option<[i32; 4]> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
    }
}

unsafe fn make_font_face(face_name: &str, height: i32, weight: i32) -> HFONT {
    let face = wide(face_name);
    let mut lf = LOGFONTW {
        lfHeight: -height,
        lfWeight: weight,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    let name: Vec<u16> = face.as_pcwstr().as_wide().to_vec();
    for (i, c) in name.iter().take(31).enumerate() {
        lf.lfFaceName[i] = *c;
    }
    CreateFontIndirectW(&lf)
}

unsafe fn make_font(height: i32, weight: i32) -> HFONT {
    make_font_face("Segoe UI", height, weight)
}

unsafe fn make_icon_font(height: i32) -> HFONT {
    for face in ["Segoe Fluent Icons", "Segoe MDL2 Assets", "Segoe UI Symbol"] {
        let font = make_font_face(face, height, 400);
        let hdc = GetDC(None);
        if !hdc.is_invalid() {
            let old = SelectObject(hdc, font.into());
            let mut actual = [0u16; 32];
            let n = GetTextFaceW(hdc, Some(&mut actual));
            SelectObject(hdc, old);
            ReleaseDC(None, hdc);
            if n > 1 && String::from_utf16_lossy(&actual[..n as usize - 1]) == face {
                return font;
            }
        }
        let _ = DeleteObject(font.into());
    }
    make_font(height, 400)
}

unsafe fn fit_font(dc: HDC, text: &str, max_h: i32, max_w: i32, weight: i32) -> HFONT {
    let wide_text: Vec<u16> = text.encode_utf16().collect();
    let mut size = max_h.clamp(8, 200);
    let mut font = make_font(size, weight);

    for _ in 0..2 {
        let old = SelectObject(dc, font.into());
        let mut ext = SIZE::default();
        let ok = GetTextExtentPoint32W(dc, &wide_text, &mut ext).as_bool();
        SelectObject(dc, old);
        if !ok || ext.cx <= max_w || ext.cx == 0 {
            break;
        }
        let scaled = (size as i64 * max_w as i64 / ext.cx as i64) as i32;
        let next = scaled.clamp(8, 200);
        if next >= size {
            break;
        }
        let _ = DeleteObject(font.into());
        size = next;
        font = make_font(size, weight);
    }
    font
}

unsafe fn text_width(dc: HDC, font: HFONT, text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let old = SelectObject(dc, font.into());
    let mut ext = SIZE::default();
    let ok = GetTextExtentPoint32W(dc, &units, &mut ext).as_bool();
    SelectObject(dc, old);
    if ok {
        ext.cx
    } else {
        0
    }
}

unsafe fn pause_glyph(dc: HDC, x: i32, cy: i32, size: i32, colour: COLORREF) {
    let bar = (size as f32 * 0.28).round().max(2.0) as i32;
    let gap = (size as f32 * 0.24).round().max(2.0) as i32;
    let top = cy - size / 2;
    let brush = CreateSolidBrush(colour);
    for i in 0..2 {
        let left = x + i * (bar + gap);
        let r = RECT {
            left,
            top,
            right: left + bar,
            bottom: top + size,
        };
        FillRect(dc, &r, brush);
    }
    let _ = DeleteObject(brush.into());
}

fn glyph_advance(size: i32) -> i32 {
    let bar = (size as f32 * 0.28).round().max(2.0) as i32;
    let gap = (size as f32 * 0.24).round().max(2.0) as i32;
    bar * 2 + gap + (size as f32 * 0.42).round() as i32
}

unsafe fn mute_glyph(dc: HDC, x: i32, cy: i32, size: i32, colour: COLORREF) {
    let rgb_tuple = (
        (colour.0 & 0xFF) as u8,
        ((colour.0 >> 8) & 0xFF) as u8,
        ((colour.0 >> 16) & 0xFF) as u8,
    );
    let pixels = crate::ui::icon::mute_mark_pixels(size, rgb_tuple);

    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        return;
    };
    if bits.is_null() {
        let _ = DeleteObject(bmp.into());
        return;
    }

    std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
    let src = CreateCompatibleDC(Some(dc));
    let old = SelectObject(src, bmp.into());
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = AlphaBlend(
        dc,
        x,
        cy - size / 2,
        size,
        size,
        src,
        0,
        0,
        size,
        size,
        blend,
    );
    SelectObject(src, old);
    let _ = DeleteDC(src);
    let _ = DeleteObject(bmp.into());
}

fn mute_advance(size: i32) -> i32 {
    size + (size as f32 * 0.35).round() as i32
}

#[derive(Clone, Copy)]
struct Marks {
    muted: bool,
    paused: bool,
}

impl Marks {
    fn advance(self, glyph_size: i32) -> i32 {
        let muted = if self.muted {
            mute_advance(glyph_size)
        } else {
            0
        };
        let paused = if self.paused {
            glyph_advance(glyph_size)
        } else {
            0
        };
        muted + paused
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_clock_group(
    dc: HDC,
    font: HFONT,
    time: &str,
    marks: Marks,
    text_colour: COLORREF,
    accent: COLORREF,
    area: RECT,
) {
    let clock_w = text_width(dc, font, time);
    let cy = (area.top + area.bottom) / 2;
    let glyph_size = ((area.bottom - area.top) as f32 * 0.38).round() as i32;
    let glyph_size = glyph_size.clamp(6, 36);
    let advance = marks.advance(glyph_size);
    let total = advance + clock_w;
    let x = (area.left + ((area.right - area.left) - total) / 2).max(area.left);

    if marks.muted {
        mute_glyph(dc, x, cy, glyph_size, text_colour);
    }
    if marks.paused {
        let after_mark = if marks.muted {
            mute_advance(glyph_size)
        } else {
            0
        };
        pause_glyph(dc, x + after_mark, cy, glyph_size, accent);
    }

    let old = SelectObject(dc, font.into());
    SetTextColor(dc, text_colour);
    let mut tr = RECT {
        left: x + advance,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };
    let tw = wide(time);
    DrawTextW(
        dc,
        &mut tw.as_pcwstr().as_wide().to_vec(),
        &mut tr,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(dc, old);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_mode_pill(
    dc: HDC,
    font: HFONT,
    r: RECT,
    label: &str,
    dot_colour: COLORREF,
    text_colour: COLORREF,
    hovered: bool,
    small: bool,
) {
    let fill = CreateSolidBrush(if hovered { PILL_HOVER } else { PILL_BG });
    let pen = CreatePen(PS_SOLID, 1, if hovered { BORDER } else { PILL_BG });
    let old_brush = SelectObject(dc, fill.into());
    let old_pen = SelectObject(dc, pen.into());
    let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, 8, 8);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    let _ = DeleteObject(fill.into());
    let _ = DeleteObject(pen.into());

    let dot_r = if small { 2 } else { 3 };
    let dot_cx = r.left + if small { 7 } else { 9 };
    let dot_cy = (r.top + r.bottom) / 2;
    let dot_brush = CreateSolidBrush(dot_colour);
    let dot_pen = CreatePen(PS_SOLID, 1, dot_colour);
    let ob = SelectObject(dc, dot_brush.into());
    let op = SelectObject(dc, dot_pen.into());
    let _ = Ellipse(
        dc,
        dot_cx - dot_r,
        dot_cy - dot_r,
        dot_cx + dot_r + 1,
        dot_cy + dot_r + 1,
    );
    SelectObject(dc, ob);
    SelectObject(dc, op);
    let _ = DeleteObject(dot_brush.into());
    let _ = DeleteObject(dot_pen.into());

    let old_font = SelectObject(dc, font.into());
    SetTextColor(dc, text_colour);
    let mut tr = RECT {
        left: dot_cx + dot_r + if small { 4 } else { 5 },
        top: r.top,
        right: r.right - 3,
        bottom: r.bottom,
    };
    let lw = wide(label);
    DrawTextW(
        dc,
        &mut lw.as_pcwstr().as_wide().to_vec(),
        &mut tr,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(dc, old_font);
}

unsafe fn draw_reset_btn(
    dc: HDC,
    icon_font: HFONT,
    r: RECT,
    icon_colour: COLORREF,
    hovered: bool,
) {
    if hovered {
        let fill = CreateSolidBrush(RESET_HOVER);
        let pen = CreatePen(PS_SOLID, 1, BORDER);
        let old_brush = SelectObject(dc, fill.into());
        let old_pen = SelectObject(dc, pen.into());
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, 8, 8);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(fill.into());
        let _ = DeleteObject(pen.into());
    }

    let old_font = SelectObject(dc, icon_font.into());
    SetTextColor(dc, icon_colour);
    let mut tr = r;
    let mut glyph: Vec<u16> = "\u{E72C}".encode_utf16().collect();
    DrawTextW(
        dc,
        &mut glyph,
        &mut tr,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(dc, old_font);
}

unsafe fn paint(hwnd: HWND, st: &mut State_) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);

    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let (w, h) = (rc.right, rc.bottom);
    if w <= 0 || h <= 0 {
        let _ = EndPaint(hwnd, &ps);
        return;
    }

    let mem = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old = SelectObject(mem, bmp.into());

    let app = &*st.app;
    let mode = app.orch.timer.mode();
    let state = app.orch.timer.state();
    let running = state.is_running();
    let paused = state.is_paused();
    let active = state.is_active();
    let small = app.config().display.pill_size == PillSize::Small || w < 148;
    let accent = state_accent(mode, state);

    let bg = CreateSolidBrush(if active { BG } else { BG_IDLE });
    FillRect(mem, &rc, bg);
    let _ = DeleteObject(bg.into());

    let stacked = h >= LABEL_MIN_H;
    let bar_h = if stacked {
        (h / 12).clamp(3, 6)
    } else if small {
        2
    } else {
        3
    };
    let z = zones(w, h, active, stacked, small);

    let time = match state.display_duration() {
        Some(d) => crate::orchestrator::mmss(d),
        None => match mode {
            Mode::Timer => "00:00".into(),
            Mode::Focus => crate::orchestrator::mmss(app.config().preset().duration_of(Phase::Focus)),
        },
    };
    let pill = pill_label(mode, state, small && !stacked);

    let key = (w, h, stacked, small, time.len() as i32);
    if st.fitted_for != key {
        if !st.font.is_invalid() {
            let _ = DeleteObject(st.font.into());
            let _ = DeleteObject(st.font_small.into());
            let _ = DeleteObject(st.icon_font.into());
        }
        let clock_w = (z.clock.right - z.clock.left).max(16);
        let clock_h = (z.clock.bottom - z.clock.top).max(12);
        let avail_h = if stacked {
            (clock_h as f32 * 0.82) as i32
        } else if small {
            (clock_h - 4).clamp(10, 18)
        } else {
            (clock_h - 4).max(10)
        };
        st.font = fit_font(mem, &time, avail_h, clock_w, 600);
        st.font_small = make_font(if stacked { 12 } else if small { 11 } else { 13 }, 500);
        st.icon_font = make_icon_font(if stacked { 12 } else if small { 11 } else { 13 });
        st.fitted_for = key;
    }

    SetBkMode(mem, TRANSPARENT);
    let time_colour = if running { TEXT_RUNNING } else { TEXT_PAUSED };
    let label_colour = if running { LABEL_ACTIVE } else { LABEL_DIM };

    if let Some(pr) = z.pill {
        draw_mode_pill(
            mem,
            st.font_small,
            pr,
            pill,
            accent,
            label_colour,
            st.hover == HitZone::ModePill,
            small && !stacked,
        );
    }

    let marks = Marks {
        muted: app.orch.dnd_active() && app.config().dnd.mute_window,
        paused,
    };
    draw_clock_group(mem, st.font, &time, marks, time_colour, accent, z.clock);

    if let Some(rr) = z.reset {
        let icon_colour = if st.hover == HitZone::ResetBtn {
            TEXT_RUNNING
        } else {
            LABEL_DIM
        };
        draw_reset_btn(
            mem,
            st.icon_font,
            rr,
            icon_colour,
            st.hover == HitZone::ResetBtn,
        );
    }

    let bar_top = h - bar_h;
    let track_rect = RECT {
        left: 0,
        top: bar_top,
        right: w,
        bottom: h,
    };
    let tb = CreateSolidBrush(TRACK);
    FillRect(mem, &track_rect, tb);
    let _ = DeleteObject(tb.into());

    if active {
        let filled = (w as f32 * state.progress()).round() as i32;
        if filled > 0 {
            let fr = RECT {
                left: 0,
                top: bar_top,
                right: filled.min(w),
                bottom: h,
            };
            let fb = CreateSolidBrush(accent);
            FillRect(mem, &fr, fb);
            let _ = DeleteObject(fb.into());
        }
    }

    let border = CreateSolidBrush(BORDER);
    FrameRect(mem, &rc, border);
    let _ = DeleteObject(border.into());

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn current_zones(hwnd: HWND, st: &State_) -> Zones {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let app = &*st.app;
    let active = app.orch.timer.state().is_active();
    let stacked = rc.bottom >= LABEL_MIN_H;
    let small = app.config().display.pill_size == PillSize::Small || rc.right < 148;
    zones(rc.right, rc.bottom, active, stacked, small)
}

unsafe fn dispatch_zone_click(app: &mut App, zone: HitZone) {
    match zone {
        HitZone::ModePill => app.mini_switch_mode(),
        HitZone::ResetBtn => app.mini_reset(),
        HitZone::Clock | HitZone::None => app.mini_clicked(),
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State_;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),

        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),

        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_NCHITTEST => {
            let display = &(*st.app).config().display;
            if display.lock_position || display.fit_to_taskbar {
                return LRESULT(HTCLIENT as isize);
            }
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);

            let left = sx < r.left + RESIZE_MARGIN;
            let right = sx >= r.right - RESIZE_MARGIN;
            let top = sy < r.top + RESIZE_MARGIN;
            let bottom = sy >= r.bottom - RESIZE_MARGIN;

            let ht = match (left, right, top, bottom) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => HTCLIENT,
            };
            LRESULT(ht as isize)
        }

        WM_MOUSEMOVE => {
            if !st.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    st.tracking_leave = true;
                }
            }
            let cx = (lparam.0 & 0xFFFF) as i16 as i32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let next = hit_test(current_zones(hwnd, st), cx, cy);
            if next != st.hover {
                st.hover = next;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            st.tracking_leave = false;
            if st.hover != HitZone::None {
                st.hover = HitZone::None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }

        WM_PAINT => {
            paint(hwnd, st);
            LRESULT(0)
        }

        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                (*mmi).ptMinTrackSize = POINT { x: MIN_W, y: MIN_H };
            }
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let cx = (lparam.0 & 0xFFFF) as i16 as i32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let zone = hit_test(current_zones(hwnd, st), cx, cy);
            if (*st.app).config().display.lock_position {
                dispatch_zone_click(&mut *st.app, zone);
                return LRESULT(0);
            }

            let mut before = POINT::default();
            let _ = GetCursorPos(&mut before);
            let packed = LPARAM(((before.y as isize) << 16) | (before.x as isize & 0xFFFF));
            let _ = ReleaseCapture();
            SendMessageW(
                hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(packed),
            );

            let mut after = POINT::default();
            let _ = GetCursorPos(&mut after);
            if (after.x - before.x).abs() <= DRAG_SLOP && (after.y - before.y).abs() <= DRAG_SLOP {
                dispatch_zone_click(&mut *st.app, zone);
            } else {
                let display = (*st.app).config().display.clone();
                if display.fit_to_taskbar {
                    sync_layout(hwnd, &display);
                }
                (*st.app).mini_geometry_changed();
            }
            LRESULT(0)
        }

        WM_RBUTTONUP | WM_CONTEXTMENU => {
            (*st.app).show_menu();
            LRESULT(0)
        }

        WM_EXITSIZEMOVE => {
            let display = (*st.app).config().display.clone();
            if display.fit_to_taskbar {
                sync_layout(hwnd, &display);
            }
            (*st.app).mini_geometry_changed();
            LRESULT(0)
        }

        WM_SIZE => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }

        WM_CLOSE => {
            (*st.app).mini_closed_by_user();
            LRESULT(0)
        }

        WM_DESTROY => {
            let st = Box::from_raw(ptr);
            if !st.font.is_invalid() {
                let _ = DeleteObject(st.font.into());
                let _ = DeleteObject(st.font_small.into());
                let _ = DeleteObject(st.icon_font.into());
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
