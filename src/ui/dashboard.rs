//! Standalone modeless Focus Dashboard window with multi-tab insights.
//!
//! Displays live Today focus time, 7-day rolling week insights, per-month
//! insights across stored local history, and permanent local storage usage
//! with one-click deletion of old month archives.

use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::stats::{format_bytes, format_compact_duration, format_hms, MonthInsights, WeekInsights};
use crate::timer::{Mode, Phase, State as TimerState};
use crate::ui::app::App;
use crate::ui::wide;

const CLASS: &str = "TaskbarFocusDashboard";
const CLIENT_W: i32 = 480;
const CLIENT_H: i32 = 430;
const STORAGE_VISIBLE_ROWS: usize = 4;

const TAB_TODAY: usize = 0;
const TAB_WEEK: usize = 1;
const TAB_MONTHS: usize = 2;
const TAB_STORAGE: usize = 3;
const TAB_LABELS: [&str; 4] = ["Today", "7 Days", "Months", "Storage"];

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((b as u32) << 16 | (g as u32) << 8 | r as u32)
}

const BG: COLORREF = rgb(0x12, 0x15, 0x1C);
const TRACK_BG: COLORREF = rgb(0x16, 0x1A, 0x23);
const CARD_BG: COLORREF = rgb(0x1B, 0x1F, 0x2A);
const CARD_HOVER: COLORREF = rgb(0x21, 0x26, 0x34);
const INNER_BG: COLORREF = rgb(0x14, 0x18, 0x21);
const CARD_BORDER: COLORREF = rgb(0x2B, 0x31, 0x40);
const TAB_ACTIVE_BG: COLORREF = rgb(0x26, 0x2D, 0x3E);
const PILL_BG: COLORREF = rgb(0x24, 0x29, 0x38);
const BTN_BG: COLORREF = rgb(0x23, 0x28, 0x36);
const BTN_HOVER: COLORREF = rgb(0x2E, 0x35, 0x48);
const DANGER_BG: COLORREF = rgb(0x3A, 0x1F, 0x24);
const DANGER_HOVER: COLORREF = rgb(0x52, 0x25, 0x2B);
const DANGER_BORDER: COLORREF = rgb(0x7A, 0x32, 0x3B);
const DANGER_TEXT: COLORREF = rgb(0xFF, 0x8A, 0x80);
const PRIMARY_BG: COLORREF = rgb(0xE5, 0x4D, 0x2E);
const PRIMARY_HOVER: COLORREF = rgb(0xF0, 0x60, 0x43);
const TEXT_PRIMARY: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const TEXT_PAUSED: COLORREF = rgb(0x9A, 0xA0, 0xAE);
const TEXT_SECONDARY: COLORREF = rgb(0x8E, 0x95, 0xA6);
const ACCENT_FOCUS: COLORREF = rgb(0xE8, 0x56, 0x3F);
const ACCENT_TIMER_BAR: COLORREF = rgb(0xC8, 0xD2, 0xE6);
const ACCENT_BREAK: COLORREF = rgb(0x35, 0xC4, 0x6A);
const ACCENT_MUTED: COLORREF = rgb(0x78, 0x7D, 0x8C);
const BAR_EMPTY: COLORREF = rgb(0x2A, 0x30, 0x40);

const BTN_TOGGLE: RECT = RECT {
    left: 16,
    top: 382,
    right: 244,
    bottom: 414,
};
const BTN_SETTINGS: RECT = RECT {
    left: 254,
    top: 382,
    right: 354,
    bottom: 414,
};
const BTN_RESET: RECT = RECT {
    left: 364,
    top: 382,
    right: 464,
    bottom: 414,
};
const WEEK_PREVIEW_CARD: RECT = RECT {
    left: 16,
    top: 278,
    right: 464,
    bottom: 368,
};
const MONTH_PREV_BTN: RECT = RECT {
    left: 24,
    top: 99,
    right: 54,
    bottom: 125,
};
const MONTH_NEXT_BTN: RECT = RECT {
    left: 328,
    top: 99,
    right: 358,
    bottom: 125,
};
const MONTH_DELETE_BTN: RECT = RECT {
    left: 368,
    top: 99,
    right: 454,
    bottom: 125,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    None,
    Tab(usize),
    WeekPreviewCard,
    WeekDayBar(usize),
    MonthPrev,
    MonthNext,
    MonthDelete,
    MonthDayBar(usize),
    StorageDeleteRow(usize),
    Toggle,
    Settings,
    ResetToday,
}

#[derive(Clone, PartialEq, Eq)]
struct RefreshKey {
    tab: usize,
    total_secs: u64,
    focus_secs: u64,
    timer_secs: u64,
    completed: u32,
    date: String,
    state_tag: u8,
    subtitle: String,
    toggle_label: String,
    week_total: u64,
    month_count: usize,
    storage_bytes: u64,
    selected_month: String,
    selected_week_day: usize,
    selected_month_day: Option<usize>,
    storage_scroll: usize,
}

struct DashboardState {
    app: *mut App,
    font_hero: HFONT,
    font_value: HFONT,
    font_medium: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    font_caps: HFONT,
    font_tiny: HFONT,
    tab: usize,
    selected_week_day: usize,
    month_idx: usize,
    selected_month_day: Option<usize>,
    storage_scroll: usize,
    hover: HitTarget,
    tracking_leave: bool,
    last_key: Option<RefreshKey>,
}

fn rect_contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn tab_rect(idx: usize) -> RECT {
    let left = 19 + (idx as i32) * 111;
    RECT {
        left,
        top: 55,
        right: left + 109,
        bottom: 79,
    }
}

fn week_bar_hit_rect(idx: usize) -> RECT {
    let col_w = 60;
    let left = 30 + (idx as i32) * col_w;
    RECT {
        left,
        top: 198,
        right: left + col_w,
        bottom: 328,
    }
}

fn month_bar_hit_rect(idx: usize, count: usize) -> RECT {
    let area_left = 28;
    let area_w = 424;
    let count = count.max(1) as i32;
    let left = area_left + (idx as i32) * area_w / count;
    let right = area_left + ((idx as i32 + 1) * area_w) / count;
    RECT {
        left,
        top: 294,
        right: right.max(left + 4),
        bottom: 358,
    }
}

fn storage_delete_rect(row: usize) -> RECT {
    let top = 220 + (row as i32) * 36;
    RECT {
        left: 382,
        top,
        right: 454,
        bottom: top + 26,
    }
}

unsafe fn make_font(height: i32, weight: i32) -> HFONT {
    let face = wide("Segoe UI");
    let mut lf = LOGFONTW {
        lfHeight: -height,
        lfWeight: weight,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    for (slot, ch) in lf.lfFaceName.iter_mut().zip(face.as_pcwstr().as_wide()) {
        *slot = *ch;
    }
    CreateFontIndirectW(&lf)
}

fn live_header_info(app: &App) -> (u8, String, String) {
    let orch = &app.orch;
    let state = orch.timer.state();
    let mode = orch.timer.mode();
    let state_tag = match state {
        TimerState::Running {
            phase: Phase::Focus,
            ..
        } => 1,
        TimerState::StopwatchRunning { .. } => 2,
        TimerState::Running { .. } => 3,
        TimerState::Paused { .. } | TimerState::StopwatchPaused { .. } => 4,
        TimerState::Idle => 0,
    };
    let subtitle = match state {
        TimerState::Running {
            phase: Phase::Focus,
            remaining,
            ..
        } => format!(
            "Focus running  \u{2022}  {} left",
            crate::orchestrator::mmss(*remaining)
        ),
        TimerState::StopwatchRunning { elapsed } => {
            format!("Timer running  \u{2022}  {}", crate::orchestrator::mmss(*elapsed))
        }
        TimerState::Running {
            phase, remaining, ..
        } => format!(
            "{}  \u{2022}  {} left (focus total paused)",
            phase.label(),
            crate::orchestrator::mmss(*remaining)
        ),
        TimerState::Paused {
            phase, remaining, ..
        } => format!(
            "{} paused  \u{2022}  {} left",
            phase.label(),
            crate::orchestrator::mmss(*remaining)
        ),
        TimerState::StopwatchPaused { elapsed } => {
            format!("Timer paused  \u{2022}  {}", crate::orchestrator::mmss(*elapsed))
        }
        TimerState::Idle => "Paused  \u{2022}  start Timer or Focus to add time".into(),
    };
    let toggle_label = match (state.is_active(), state.is_running(), mode) {
        (false, _, Mode::Timer) => "Start Timer",
        (false, _, Mode::Focus) => "Start Focus",
        (true, true, _) => "Pause",
        (true, false, _) => "Resume",
    }
    .to_string();
    (state_tag, subtitle, toggle_label)
}

fn selected_month_key(app: &App, st: &mut DashboardState) -> (Vec<String>, String) {
    let months = app.orch.available_months();
    if months.is_empty() {
        st.month_idx = 0;
        return (months, app.orch.stats.current_month());
    }
    if st.month_idx >= months.len() {
        st.month_idx = months.len() - 1;
    }
    let key = months[st.month_idx].clone();
    (months, key)
}

fn build_refresh_key(app: &App, st: &mut DashboardState) -> RefreshKey {
    let (state_tag, subtitle, toggle_label) = live_header_info(app);
    let week = app.orch.week_insights();
    let storage = app.orch.storage_summary();
    let (_, selected_month) = selected_month_key(app, st);
    RefreshKey {
        tab: st.tab,
        total_secs: app.orch.today_total_focus().as_secs(),
        focus_secs: app.orch.today_focus_only().as_secs(),
        timer_secs: app.orch.today_timer_only().as_secs(),
        completed: app.orch.today_completed_sessions(),
        date: app.orch.today_date_label().to_string(),
        state_tag,
        subtitle,
        toggle_label,
        week_total: week.total_secs,
        month_count: storage.month_count,
        storage_bytes: storage.total_bytes,
        selected_month,
        selected_week_day: st.selected_week_day,
        selected_month_day: st.selected_month_day,
        storage_scroll: st.storage_scroll,
    }
}

unsafe fn hit_test(st: &mut DashboardState, x: i32, y: i32) -> HitTarget {
    for i in 0..TAB_LABELS.len() {
        if rect_contains(tab_rect(i), x, y) {
            return HitTarget::Tab(i);
        }
    }
    if rect_contains(BTN_TOGGLE, x, y) {
        return HitTarget::Toggle;
    }
    if rect_contains(BTN_SETTINGS, x, y) {
        return HitTarget::Settings;
    }
    if rect_contains(BTN_RESET, x, y) {
        return HitTarget::ResetToday;
    }

    let app = &*st.app;
    match st.tab {
        TAB_TODAY => {
            if rect_contains(WEEK_PREVIEW_CARD, x, y) {
                return HitTarget::WeekPreviewCard;
            }
        }
        TAB_WEEK => {
            for i in 0..7 {
                if rect_contains(week_bar_hit_rect(i), x, y) {
                    return HitTarget::WeekDayBar(i);
                }
            }
        }
        TAB_MONTHS => {
            let (months, key) = selected_month_key(app, st);
            let mi = app.orch.month_insights(&key);
            if rect_contains(MONTH_PREV_BTN, x, y) && st.month_idx + 1 < months.len() {
                return HitTarget::MonthPrev;
            }
            if rect_contains(MONTH_NEXT_BTN, x, y) && st.month_idx > 0 {
                return HitTarget::MonthNext;
            }
            if rect_contains(MONTH_DELETE_BTN, x, y) && !mi.is_current_month {
                return HitTarget::MonthDelete;
            }
            for i in 0..mi.daily_slots.len() {
                if rect_contains(month_bar_hit_rect(i, mi.daily_slots.len()), x, y) {
                    return HitTarget::MonthDayBar(i);
                }
            }
        }
        TAB_STORAGE => {
            let storage = app.orch.storage_summary();
            let max_scroll = storage.months.len().saturating_sub(STORAGE_VISIBLE_ROWS);
            st.storage_scroll = st.storage_scroll.min(max_scroll);
            let visible = storage
                .months
                .iter()
                .skip(st.storage_scroll)
                .take(STORAGE_VISIBLE_ROWS);
            for (row, item) in visible.enumerate() {
                if !item.is_current && rect_contains(storage_delete_rect(row), x, y) {
                    return HitTarget::StorageDeleteRow(row);
                }
            }
        }
        _ => {}
    }

    HitTarget::None
}

/// Open the standalone Focus Dashboard window. Returns its handle on success.
pub fn open(owner: HWND, app: *mut App) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = wide(CLASS);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class.as_pcwstr(),
            hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
            hIcon: crate::ui::app::shared_icon(),
            ..Default::default()
        });

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: CLIENT_W,
            bottom: CLIENT_H,
        };
        let _ = AdjustWindowRect(&mut rc, style, false);

        let title = wide("Awi Focus Tracker — Focus Dashboard");
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.as_pcwstr(),
            title.as_pcwstr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rc.right - rc.left,
            rc.bottom - rc.top,
            Some(owner),
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;

        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of_val(&dark) as u32,
        );

        let st = Box::new(DashboardState {
            app,
            font_hero: make_font(44, 700),
            font_value: make_font(17, 600),
            font_medium: make_font(14, 600),
            font_body: make_font(13, 500),
            font_small: make_font(12, 400),
            font_caps: make_font(10, 600),
            font_tiny: make_font(10, 400),
            tab: TAB_TODAY,
            selected_week_day: 6,
            month_idx: 0,
            selected_month_day: None,
            storage_scroll: 0,
            hover: HitTarget::None,
            tracking_leave: false,
            last_key: None,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        Some(hwnd)
    }
}

/// Repaint the dashboard window only when tracked values or tab state changed.
pub fn refresh(hwnd: HWND) {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DashboardState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        let key = build_refresh_key(&*st.app, st);
        if st.last_key.as_ref() != Some(&key) {
            st.last_key = Some(key);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

unsafe fn draw_round_box(
    dc: HDC,
    r: RECT,
    fill_color: COLORREF,
    border_color: COLORREF,
    radius: i32,
) {
    let brush = CreateSolidBrush(fill_color);
    let pen = CreatePen(PS_SOLID, 1, border_color);
    let ob = SelectObject(dc, brush.into());
    let op = SelectObject(dc, pen.into());
    let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    let _ = DeleteObject(brush.into());
    let _ = DeleteObject(pen.into());
}

unsafe fn fill_solid(dc: HDC, r: RECT, color: COLORREF) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    let b = CreateSolidBrush(color);
    FillRect(dc, &r, b);
    let _ = DeleteObject(b.into());
}

unsafe fn draw_text(
    dc: HDC,
    font: HFONT,
    color: COLORREF,
    text: &str,
    mut rect: RECT,
    flags: DRAW_TEXT_FORMAT,
) {
    let old = SelectObject(dc, font.into());
    SetTextColor(dc, color);
    let mut units: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(dc, &mut units, &mut rect, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}

unsafe fn draw_dot(dc: HDC, cx: i32, cy: i32, r: i32, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    let pen = CreatePen(PS_SOLID, 1, color);
    let ob = SelectObject(dc, brush.into());
    let op = SelectObject(dc, pen.into());
    let _ = Ellipse(dc, cx - r, cy - r, cx + r + 1, cy + r + 1);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    let _ = DeleteObject(brush.into());
    let _ = DeleteObject(pen.into());
}

unsafe fn paint_header_and_tabs(mem: HDC, st: &DashboardState, w: i32, state_tag: u8, date: &str) {
    let live = state_tag == 1 || state_tag == 2;
    let title = match st.tab {
        TAB_TODAY => "Today's Focus Time",
        TAB_WEEK => "Last 7 Days Insights",
        TAB_MONTHS => "Monthly Focus Insights",
        _ => "Local Focus Storage",
    };

    draw_text(
        mem,
        st.font_medium,
        TEXT_PRIMARY,
        title,
        RECT {
            left: 16,
            top: 10,
            right: 290,
            bottom: 29,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_small,
        TEXT_SECONDARY,
        date,
        RECT {
            left: 16,
            top: 28,
            right: 260,
            bottom: 44,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );

    let (badge_text, badge_dot, badge_w) = match state_tag {
        1 => ("LIVE \u{2022} FOCUS", ACCENT_FOCUS, 110),
        2 => ("LIVE \u{2022} TIMER", TEXT_PRIMARY, 106),
        3 => ("BREAK \u{2022} PAUSED", ACCENT_BREAK, 124),
        _ => ("PAUSED", ACCENT_MUTED, 80),
    };
    let badge_rect = RECT {
        left: w - 16 - badge_w,
        top: 15,
        right: w - 16,
        bottom: 37,
    };
    draw_round_box(mem, badge_rect, PILL_BG, CARD_BORDER, 11);
    draw_dot(mem, badge_rect.left + 12, 26, 3, badge_dot);
    draw_text(
        mem,
        st.font_caps,
        if live { TEXT_PRIMARY } else { TEXT_PAUSED },
        badge_text,
        RECT {
            left: badge_rect.left + 21,
            top: badge_rect.top,
            right: badge_rect.right - 6,
            bottom: badge_rect.bottom,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );

    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 52,
            right: w - 16,
            bottom: 82,
        },
        TRACK_BG,
        CARD_BORDER,
        9,
    );

    for (i, label) in TAB_LABELS.iter().enumerate() {
        let tr = tab_rect(i);
        let active = st.tab == i;
        let hovered = st.hover == HitTarget::Tab(i);
        if active {
            draw_round_box(mem, tr, TAB_ACTIVE_BG, CARD_BORDER, 7);
            fill_solid(
                mem,
                RECT {
                    left: tr.left + 28,
                    top: tr.bottom - 3,
                    right: tr.right - 28,
                    bottom: tr.bottom - 1,
                },
                ACCENT_FOCUS,
            );
        } else if hovered {
            draw_round_box(mem, tr, CARD_BG, TRACK_BG, 7);
        }
        draw_text(
            mem,
            st.font_small,
            if active {
                TEXT_PRIMARY
            } else if hovered {
                TEXT_PAUSED
            } else {
                TEXT_SECONDARY
            },
            label,
            tr,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

unsafe fn paint_today_tab(
    mem: HDC,
    st: &DashboardState,
    app: &App,
    live: bool,
    subtitle: &str,
    week: &WeekInsights,
) {
    let hero_card = RECT {
        left: 16,
        top: 92,
        right: CLIENT_W - 16,
        bottom: 190,
    };
    draw_round_box(mem, hero_card, CARD_BG, CARD_BORDER, 12);

    let total_str = format_hms(app.orch.today_total_focus());
    draw_text(
        mem,
        st.font_hero,
        if live { TEXT_PRIMARY } else { TEXT_PAUSED },
        &total_str,
        RECT {
            left: hero_card.left + 12,
            top: hero_card.top + 10,
            right: hero_card.right - 12,
            bottom: hero_card.top + 62,
        },
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_small,
        if live { TEXT_PRIMARY } else { TEXT_SECONDARY },
        subtitle,
        RECT {
            left: hero_card.left + 12,
            top: hero_card.top + 66,
            right: hero_card.right - 12,
            bottom: hero_card.bottom - 8,
        },
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );

    let tiles = [
        ("FOCUS", format_hms(app.orch.today_focus_only()), ACCENT_FOCUS),
        ("TIMER", format_hms(app.orch.today_timer_only()), TEXT_PRIMARY),
        (
            "SESSIONS",
            format!("{} done", app.orch.today_completed_sessions()),
            ACCENT_BREAK,
        ),
    ];
    let tile_w = 142;
    let gap = 11;
    for (i, (label, val, color)) in tiles.iter().enumerate() {
        let left = 16 + (i as i32) * (tile_w + gap);
        let tr = RECT {
            left,
            top: 200,
            right: left + tile_w,
            bottom: 268,
        };
        draw_round_box(mem, tr, CARD_BG, CARD_BORDER, 10);
        draw_text(
            mem,
            st.font_caps,
            TEXT_SECONDARY,
            label,
            RECT {
                left: tr.left + 8,
                top: tr.top + 10,
                right: tr.right - 8,
                bottom: tr.top + 26,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
        draw_text(
            mem,
            st.font_value,
            *color,
            val,
            RECT {
                left: tr.left + 6,
                top: tr.top + 30,
                right: tr.right - 6,
                bottom: tr.bottom - 10,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }

    let preview_bg = if st.hover == HitTarget::WeekPreviewCard {
        CARD_HOVER
    } else {
        CARD_BG
    };
    draw_round_box(mem, WEEK_PREVIEW_CARD, preview_bg, CARD_BORDER, 10);
    draw_text(
        mem,
        st.font_caps,
        TEXT_SECONDARY,
        "LAST 7 DAYS SUMMARY",
        RECT {
            left: 30,
            top: 288,
            right: 225,
            bottom: 304,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_value,
        TEXT_PRIMARY,
        &format_hms(Duration::from_secs(week.total_secs)),
        RECT {
            left: 30,
            top: 306,
            right: 225,
            bottom: 332,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_small,
        TEXT_SECONDARY,
        &format!("Avg {}/day  \u{2022}  View week \u{203A}", format_compact_duration(week.avg_secs)),
        RECT {
            left: 30,
            top: 336,
            right: 235,
            bottom: 356,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );

    let max_bar = week.best_day_secs.max(1);
    let chart_bottom = 342;
    let max_h = 46;
    for (i, d) in week.days.iter().enumerate() {
        let bx = 252 + (i as i32) * 28;
        let bh = if d.total_secs == 0 {
            4
        } else {
            ((d.total_secs as f64 / max_bar as f64) * max_h as f64)
                .round()
                .clamp(6.0, max_h as f64) as i32
        };
        let color = if d.total_secs == 0 {
            BAR_EMPTY
        } else if d.is_today {
            ACCENT_FOCUS
        } else {
            ACCENT_TIMER_BAR
        };
        draw_round_box(
            mem,
            RECT {
                left: bx,
                top: chart_bottom - bh,
                right: bx + 16,
                bottom: chart_bottom,
            },
            color,
            color,
            4,
        );
        let initial = d.weekday.chars().next().unwrap_or('-').to_string();
        draw_text(
            mem,
            st.font_tiny,
            if d.is_today { TEXT_PRIMARY } else { TEXT_SECONDARY },
            &initial,
            RECT {
                left: bx - 2,
                top: 345,
                right: bx + 18,
                bottom: 360,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

unsafe fn paint_week_tab(mem: HDC, st: &DashboardState, week: &WeekInsights) {
    let tiles = [
        (
            "7-DAY TOTAL",
            format_hms(Duration::from_secs(week.total_secs)),
            TEXT_PRIMARY,
        ),
        (
            "DAILY AVG",
            format_hms(Duration::from_secs(week.avg_secs)),
            ACCENT_FOCUS,
        ),
        (
            "SESSIONS",
            format!("{} done", week.completed_sessions),
            ACCENT_BREAK,
        ),
    ];
    let tile_w = 142;
    let gap = 11;
    for (i, (label, val, color)) in tiles.iter().enumerate() {
        let left = 16 + (i as i32) * (tile_w + gap);
        let tr = RECT {
            left,
            top: 92,
            right: left + tile_w,
            bottom: 156,
        };
        draw_round_box(mem, tr, CARD_BG, CARD_BORDER, 10);
        draw_text(
            mem,
            st.font_caps,
            TEXT_SECONDARY,
            label,
            RECT {
                left: tr.left + 8,
                top: tr.top + 8,
                right: tr.right - 8,
                bottom: tr.top + 24,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
        draw_text(
            mem,
            st.font_value,
            *color,
            val,
            RECT {
                left: tr.left + 6,
                top: tr.top + 26,
                right: tr.right - 6,
                bottom: tr.bottom - 8,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }

    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 166,
            right: CLIENT_W - 16,
            bottom: 368,
        },
        CARD_BG,
        CARD_BORDER,
        12,
    );
    draw_text(
        mem,
        st.font_caps,
        TEXT_SECONDARY,
        "DAILY BREAKDOWN (LAST 7 DAYS)",
        RECT {
            left: 28,
            top: 174,
            right: 270,
            bottom: 192,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_tiny,
        TEXT_SECONDARY,
        "Click any day bar",
        RECT {
            left: 310,
            top: 174,
            right: 452,
            bottom: 192,
        },
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
    );

    let max_bar = week.best_day_secs.max(1);
    let chart_bottom = 296;
    let max_h = 78;
    let sel_idx = st.selected_week_day.min(week.days.len().saturating_sub(1));

    for (i, d) in week.days.iter().enumerate() {
        let hit = week_bar_hit_rect(i);
        let selected = i == sel_idx;
        let hovered = st.hover == HitTarget::WeekDayBar(i);
        if selected || hovered {
            draw_round_box(
                mem,
                RECT {
                    left: hit.left + 2,
                    top: hit.top,
                    right: hit.right - 2,
                    bottom: hit.bottom,
                },
                if selected { TAB_ACTIVE_BG } else { CARD_HOVER },
                if selected { CARD_BORDER } else { CARD_BG },
                8,
            );
        }

        draw_text(
            mem,
            st.font_tiny,
            if d.total_secs > 0 {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            &format_compact_duration(d.total_secs),
            RECT {
                left: hit.left,
                top: 200,
                right: hit.right,
                bottom: 214,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );

        let bar_left = hit.left + 16;
        let bar_right = hit.right - 16;
        if d.total_secs == 0 {
            draw_round_box(
                mem,
                RECT {
                    left: bar_left,
                    top: chart_bottom - 4,
                    right: bar_right,
                    bottom: chart_bottom,
                },
                BAR_EMPTY,
                BAR_EMPTY,
                3,
            );
        } else {
            let total_h = ((d.total_secs as f64 / max_bar as f64) * max_h as f64)
                .round()
                .clamp(6.0, max_h as f64) as i32;
            let focus_h = ((d.focus_secs as f64 / d.total_secs as f64) * total_h as f64).round()
                as i32;
            let timer_h = (total_h - focus_h).max(0);
            let bar_top = chart_bottom - total_h;

            if timer_h > 0 {
                fill_solid(
                    mem,
                    RECT {
                        left: bar_left,
                        top: bar_top,
                        right: bar_right,
                        bottom: bar_top + timer_h,
                    },
                    ACCENT_TIMER_BAR,
                );
            }
            if focus_h > 0 {
                fill_solid(
                    mem,
                    RECT {
                        left: bar_left,
                        top: bar_top + timer_h,
                        right: bar_right,
                        bottom: chart_bottom,
                    },
                    ACCENT_FOCUS,
                );
            }
        }

        draw_text(
            mem,
            st.font_tiny,
            if d.is_today || selected {
                TEXT_PRIMARY
            } else {
                TEXT_PAUSED
            },
            if d.is_today { "Today" } else { d.weekday },
            RECT {
                left: hit.left,
                top: 299,
                right: hit.right,
                bottom: 313,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
        draw_text(
            mem,
            st.font_tiny,
            TEXT_SECONDARY,
            &d.short_date,
            RECT {
                left: hit.left,
                top: 313,
                right: hit.right,
                bottom: 325,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }

    draw_round_box(
        mem,
        RECT {
            left: 26,
            top: 334,
            right: CLIENT_W - 26,
            bottom: 360,
        },
        INNER_BG,
        CARD_BORDER,
        7,
    );
    if let Some(day) = week.days.get(sel_idx) {
        let detail = format!(
            "{} {}  \u{2022}  Total {}  (Focus {}  \u{00B7}  Timer {}  \u{00B7}  {} sess)",
            day.weekday,
            day.date,
            format_hms(Duration::from_secs(day.total_secs)),
            format_compact_duration(day.focus_secs),
            format_compact_duration(day.timer_secs),
            day.completed_sessions
        );
        draw_text(
            mem,
            st.font_small,
            TEXT_PRIMARY,
            &detail,
            RECT {
                left: 34,
                top: 334,
                right: CLIENT_W - 34,
                bottom: 360,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
}

unsafe fn paint_months_tab(
    mem: HDC,
    st: &DashboardState,
    months: &[String],
    mi: &MonthInsights,
) {
    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 92,
            right: CLIENT_W - 16,
            bottom: 132,
        },
        CARD_BG,
        CARD_BORDER,
        10,
    );

    let can_prev = st.month_idx + 1 < months.len();
    let can_next = st.month_idx > 0;
    draw_round_box(
        mem,
        MONTH_PREV_BTN,
        if can_prev && st.hover == HitTarget::MonthPrev {
            BTN_HOVER
        } else {
            BTN_BG
        },
        CARD_BORDER,
        6,
    );
    draw_text(
        mem,
        st.font_medium,
        if can_prev { TEXT_PRIMARY } else { ACCENT_MUTED },
        "\u{2039}",
        MONTH_PREV_BTN,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );

    draw_round_box(
        mem,
        MONTH_NEXT_BTN,
        if can_next && st.hover == HitTarget::MonthNext {
            BTN_HOVER
        } else {
            BTN_BG
        },
        CARD_BORDER,
        6,
    );
    draw_text(
        mem,
        st.font_medium,
        if can_next { TEXT_PRIMARY } else { ACCENT_MUTED },
        "\u{203A}",
        MONTH_NEXT_BTN,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );

    let heading = format!(
        "{}  \u{00B7}  {} active {}",
        mi.label,
        mi.active_days,
        if mi.active_days == 1 { "day" } else { "days" }
    );
    draw_text(
        mem,
        st.font_medium,
        TEXT_PRIMARY,
        &heading,
        RECT {
            left: 62,
            top: 92,
            right: 322,
            bottom: 132,
        },
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );

    if mi.is_current_month {
        draw_round_box(mem, MONTH_DELETE_BTN, PILL_BG, CARD_BORDER, 6);
        draw_text(
            mem,
            st.font_small,
            TEXT_SECONDARY,
            "Current",
            MONTH_DELETE_BTN,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    } else {
        draw_round_box(
            mem,
            MONTH_DELETE_BTN,
            if st.hover == HitTarget::MonthDelete {
                DANGER_HOVER
            } else {
                DANGER_BG
            },
            DANGER_BORDER,
            6,
        );
        draw_text(
            mem,
            st.font_small,
            DANGER_TEXT,
            "Delete",
            MONTH_DELETE_BTN,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }

    let best_text = match &mi.best_day {
        Some((lbl, secs)) => format!("{lbl} \u{00B7} {}", format_compact_duration(*secs)),
        None => "No activity".into(),
    };
    let cards = [
        (
            "MONTH TOTAL",
            format_hms(Duration::from_secs(mi.total_secs)),
            format!("{} focus sessions done", mi.completed_sessions),
            TEXT_PRIMARY,
        ),
        (
            "AVG / ACTIVE DAY",
            format_hms(Duration::from_secs(mi.avg_active_day_secs)),
            format!("{} of {} days tracked", mi.active_days, mi.days_in_month),
            ACCENT_FOCUS,
        ),
        (
            "FOCUS / TIMER",
            format!(
                "{} / {}",
                format_compact_duration(mi.focus_secs),
                format_compact_duration(mi.timer_secs)
            ),
            "Focus sessions vs Stopwatch".into(),
            TEXT_PRIMARY,
        ),
        (
            "BEST DAY",
            best_text,
            format!("File: {}.toml ({})", mi.month, format_bytes(mi.storage_bytes)),
            ACCENT_BREAK,
        ),
    ];

    for (idx, (cap, val, sub, color)) in cards.iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let left = 16 + col * 230;
        let top = 142 + row * 60;
        let cr = RECT {
            left,
            top,
            right: left + 218,
            bottom: top + 52,
        };
        draw_round_box(mem, cr, CARD_BG, CARD_BORDER, 10);
        draw_text(
            mem,
            st.font_caps,
            TEXT_SECONDARY,
            cap,
            RECT {
                left: cr.left + 12,
                top: cr.top + 6,
                right: cr.right - 10,
                bottom: cr.top + 18,
            },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER,
        );
        draw_text(
            mem,
            st.font_medium,
            *color,
            val,
            RECT {
                left: cr.left + 12,
                top: cr.top + 18,
                right: cr.right - 10,
                bottom: cr.top + 36,
            },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        draw_text(
            mem,
            st.font_tiny,
            TEXT_SECONDARY,
            sub,
            RECT {
                left: cr.left + 12,
                top: cr.top + 36,
                right: cr.right - 10,
                bottom: cr.bottom - 3,
            },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }

    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 264,
            right: CLIENT_W - 16,
            bottom: 368,
        },
        CARD_BG,
        CARD_BORDER,
        10,
    );

    let inspected = match st.hover {
        HitTarget::MonthDayBar(i) => Some(i),
        _ => st.selected_month_day,
    };
    let chart_title = match inspected.and_then(|i| mi.daily_slots.get(i)) {
        Some(slot) => format!(
            "{}  \u{2022}  {} (Focus {} \u{00B7} Timer {} \u{00B7} {} sess)",
            slot.short_label,
            format_hms(Duration::from_secs(slot.total_secs)),
            format_compact_duration(slot.focus_secs),
            format_compact_duration(slot.timer_secs),
            slot.completed_sessions
        ),
        None => "DAILY ACTIVITY ACROSS MONTH (CLICK A BAR TO INSPECT)".into(),
    };
    draw_text(
        mem,
        st.font_tiny,
        if inspected.is_some() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
        &chart_title,
        RECT {
            left: 28,
            top: 272,
            right: 452,
            bottom: 288,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );

    let max_day = mi
        .daily_slots
        .iter()
        .map(|s| s.total_secs)
        .max()
        .unwrap_or(0)
        .max(1);
    let chart_bottom = 346;
    let max_h = 50;
    let n = mi.daily_slots.len();
    for (i, slot) in mi.daily_slots.iter().enumerate() {
        let hit = month_bar_hit_rect(i, n);
        let bl = hit.left + 2;
        let br = (hit.right - 2).max(bl + 3);
        let highlighted = inspected == Some(i);
        if slot.total_secs == 0 {
            fill_solid(
                mem,
                RECT {
                    left: bl,
                    top: chart_bottom - 3,
                    right: br,
                    bottom: chart_bottom,
                },
                if highlighted { TEXT_PAUSED } else { BAR_EMPTY },
            );
        } else {
            let bh = ((slot.total_secs as f64 / max_day as f64) * max_h as f64)
                .round()
                .clamp(5.0, max_h as f64) as i32;
            fill_solid(
                mem,
                RECT {
                    left: bl,
                    top: chart_bottom - bh,
                    right: br,
                    bottom: chart_bottom,
                },
                if highlighted {
                    TEXT_PRIMARY
                } else {
                    ACCENT_FOCUS
                },
            );
        }
    }

    for (day_num, x) in [(1, 28), (10, 154), (20, 290), (mi.days_in_month, 424)] {
        draw_text(
            mem,
            st.font_tiny,
            TEXT_SECONDARY,
            &format!("{day_num}"),
            RECT {
                left: x,
                top: 349,
                right: x + 28,
                bottom: 363,
            },
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

unsafe fn paint_storage_tab(mem: HDC, st: &mut DashboardState, app: &App) {
    let storage = app.orch.storage_summary();
    let max_scroll = storage.months.len().saturating_sub(STORAGE_VISIBLE_ROWS);
    st.storage_scroll = st.storage_scroll.min(max_scroll);

    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 92,
            right: CLIENT_W - 16,
            bottom: 172,
        },
        CARD_BG,
        CARD_BORDER,
        10,
    );
    draw_text(
        mem,
        st.font_caps,
        TEXT_SECONDARY,
        "PERMANENT LOCAL RECORDS (NOT IN TEMP)",
        RECT {
            left: 28,
            top: 100,
            right: 330,
            bottom: 116,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_value,
        ACCENT_FOCUS,
        &format_bytes(storage.total_bytes),
        RECT {
            left: 28,
            top: 118,
            right: 170,
            bottom: 142,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    let counts = format!(
        "{} {}  \u{2022}  {} recorded {}",
        storage.month_count,
        if storage.month_count == 1 {
            "month"
        } else {
            "months"
        },
        storage.recorded_days,
        if storage.recorded_days == 1 {
            "day"
        } else {
            "days"
        }
    );
    draw_text(
        mem,
        st.font_small,
        TEXT_PRIMARY,
        &counts,
        RECT {
            left: 174,
            top: 120,
            right: CLIENT_W - 28,
            bottom: 142,
        },
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
    );
    draw_text(
        mem,
        st.font_tiny,
        TEXT_SECONDARY,
        &storage.dir_display,
        RECT {
            left: 28,
            top: 148,
            right: CLIENT_W - 28,
            bottom: 164,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );

    draw_round_box(
        mem,
        RECT {
            left: 16,
            top: 182,
            right: CLIENT_W - 16,
            bottom: 368,
        },
        CARD_BG,
        CARD_BORDER,
        10,
    );
    draw_text(
        mem,
        st.font_caps,
        TEXT_SECONDARY,
        "SAVED MONTHLY ARCHIVES",
        RECT {
            left: 28,
            top: 192,
            right: 250,
            bottom: 208,
        },
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    let scroll_hint = if storage.months.len() > STORAGE_VISIBLE_ROWS {
        format!(
            "Scroll ({}-{} of {})",
            st.storage_scroll + 1,
            (st.storage_scroll + STORAGE_VISIBLE_ROWS).min(storage.months.len()),
            storage.months.len()
        )
    } else {
        "Delete any older month".into()
    };
    draw_text(
        mem,
        st.font_tiny,
        TEXT_SECONDARY,
        &scroll_hint,
        RECT {
            left: 260,
            top: 192,
            right: CLIENT_W - 28,
            bottom: 208,
        },
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
    );

    for (row, item) in storage
        .months
        .iter()
        .skip(st.storage_scroll)
        .take(STORAGE_VISIBLE_ROWS)
        .enumerate()
    {
        let top = 216 + (row as i32) * 36;
        let row_rect = RECT {
            left: 24,
            top,
            right: CLIENT_W - 24,
            bottom: top + 34,
        };
        draw_round_box(mem, row_rect, INNER_BG, CARD_BORDER, 7);

        draw_text(
            mem,
            st.font_small,
            TEXT_PRIMARY,
            &item.label,
            RECT {
                left: 34,
                top,
                right: 162,
                bottom: top + 34,
            },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        let stats_lbl = format!(
            "{}  \u{00B7}  {}d",
            format_hms(Duration::from_secs(item.total_secs)),
            item.active_days
        );
        draw_text(
            mem,
            st.font_small,
            TEXT_PAUSED,
            &stats_lbl,
            RECT {
                left: 166,
                top,
                right: 296,
                bottom: top + 34,
            },
            DT_LEFT | DT_SINGLELINE | DT_VCENTER,
        );
        draw_text(
            mem,
            st.font_small,
            TEXT_SECONDARY,
            &format_bytes(item.bytes),
            RECT {
                left: 298,
                top,
                right: 372,
                bottom: top + 34,
            },
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
        );

        let btn = storage_delete_rect(row);
        if item.is_current {
            draw_round_box(mem, btn, PILL_BG, CARD_BORDER, 6);
            draw_text(
                mem,
                st.font_tiny,
                TEXT_SECONDARY,
                "Current",
                btn,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        } else {
            let hovered = st.hover == HitTarget::StorageDeleteRow(row);
            draw_round_box(
                mem,
                btn,
                if hovered { DANGER_HOVER } else { DANGER_BG },
                DANGER_BORDER,
                6,
            );
            draw_text(
                mem,
                st.font_small,
                DANGER_TEXT,
                "Delete",
                btn,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }
}

unsafe fn paint_footer_buttons(mem: HDC, st: &DashboardState, toggle_label: &str) {
    let toggle_bg = if st.hover == HitTarget::Toggle {
        PRIMARY_HOVER
    } else {
        PRIMARY_BG
    };
    draw_round_box(mem, BTN_TOGGLE, toggle_bg, toggle_bg, 8);
    draw_text(
        mem,
        st.font_body,
        TEXT_PRIMARY,
        toggle_label,
        BTN_TOGGLE,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );

    let settings_bg = if st.hover == HitTarget::Settings {
        BTN_HOVER
    } else {
        BTN_BG
    };
    draw_round_box(mem, BTN_SETTINGS, settings_bg, CARD_BORDER, 8);
    draw_text(
        mem,
        st.font_body,
        TEXT_PRIMARY,
        "Settings",
        BTN_SETTINGS,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );

    let reset_bg = if st.hover == HitTarget::ResetToday {
        BTN_HOVER
    } else {
        BTN_BG
    };
    draw_round_box(mem, BTN_RESET, reset_bg, CARD_BORDER, 8);
    draw_text(
        mem,
        st.font_body,
        TEXT_PAUSED,
        "Reset Today",
        BTN_RESET,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    );
}

unsafe fn paint(hwnd: HWND, st: &mut DashboardState) {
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
    let old_bmp = SelectObject(mem, bmp.into());

    fill_solid(mem, rc, BG);
    SetBkMode(mem, TRANSPARENT);

    let app = &*st.app;
    let key = build_refresh_key(app, st);
    st.last_key = Some(key.clone());
    let live = key.state_tag == 1 || key.state_tag == 2;

    paint_header_and_tabs(mem, st, w, key.state_tag, &key.date);

    match st.tab {
        TAB_TODAY => {
            let week = app.orch.week_insights();
            paint_today_tab(mem, st, app, live, &key.subtitle, &week);
        }
        TAB_WEEK => {
            let week = app.orch.week_insights();
            paint_week_tab(mem, st, &week);
        }
        TAB_MONTHS => {
            let (months, mkey) = selected_month_key(app, st);
            let mi = app.orch.month_insights(&mkey);
            paint_months_tab(mem, st, &months, &mi);
        }
        _ => {
            paint_storage_tab(mem, st, app);
        }
    }

    paint_footer_buttons(mem, st, &key.toggle_label);

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
    SelectObject(mem, old_bmp);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(mem);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn confirm_reset_today(hwnd: HWND, app: *mut App) {
    let msg = wide("Reset today's total focus time back to 00:00:00?\n\nPast days and monthly records will stay saved.");
    let cap = wide("Reset Today's Focus Time");
    if MessageBoxW(
        Some(hwnd),
        msg.as_pcwstr(),
        cap.as_pcwstr(),
        MB_YESNO | MB_ICONQUESTION,
    ) == IDYES
    {
        (*app).reset_today_stats();
    }
}

unsafe fn confirm_delete_month(
    hwnd: HWND,
    st: &mut DashboardState,
    month_key: &str,
    label: &str,
    total_secs: u64,
    bytes: u64,
) {
    let msg = wide(&format!(
        "Permanently delete all saved focus records for {label} ({}, {})?\n\nThis removes {month_key}.toml from disk and cannot be undone.",
        format_hms(Duration::from_secs(total_secs)),
        format_bytes(bytes)
    ));
    let cap = wide("Delete Monthly Focus Records");
    if MessageBoxW(
        Some(hwnd),
        msg.as_pcwstr(),
        cap.as_pcwstr(),
        MB_YESNO | MB_ICONWARNING,
    ) == IDYES
    {
        if (*st.app).delete_month_stats(month_key) {
            st.selected_month_day = None;
            st.last_key = None;
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DashboardState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),

        WM_PAINT => {
            paint(hwnd, st);
            LRESULT(0)
        }

        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT && st.hover != HitTarget::None {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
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
            let next = hit_test(st, cx, cy);
            if next != st.hover {
                st.hover = next;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            st.tracking_leave = false;
            if st.hover != HitTarget::None {
                st.hover = HitTarget::None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            if st.tab == TAB_STORAGE {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                let storage = (*st.app).orch.storage_summary();
                let max_scroll = storage.months.len().saturating_sub(STORAGE_VISIBLE_ROWS);
                if delta < 0 && st.storage_scroll < max_scroll {
                    st.storage_scroll += 1;
                    st.last_key = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                } else if delta > 0 && st.storage_scroll > 0 {
                    st.storage_scroll -= 1;
                    st.last_key = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            let cx = (lparam.0 & 0xFFFF) as i16 as i32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            match hit_test(st, cx, cy) {
                HitTarget::Tab(t) => {
                    if st.tab != t {
                        st.tab = t;
                        st.hover = HitTarget::None;
                        st.last_key = None;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                HitTarget::WeekPreviewCard => {
                    st.tab = TAB_WEEK;
                    st.hover = HitTarget::None;
                    st.last_key = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                HitTarget::WeekDayBar(idx) => {
                    st.selected_week_day = idx.min(6);
                    st.last_key = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                HitTarget::MonthPrev => {
                    let months = (*st.app).orch.available_months();
                    if st.month_idx + 1 < months.len() {
                        st.month_idx += 1;
                        st.selected_month_day = None;
                        st.last_key = None;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                HitTarget::MonthNext => {
                    if st.month_idx > 0 {
                        st.month_idx -= 1;
                        st.selected_month_day = None;
                        st.last_key = None;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                HitTarget::MonthDayBar(idx) => {
                    st.selected_month_day = Some(idx);
                    st.last_key = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                HitTarget::MonthDelete => {
                    let (_, mkey) = selected_month_key(&*st.app, st);
                    let mi = (*st.app).orch.month_insights(&mkey);
                    if !mi.is_current_month {
                        confirm_delete_month(
                            hwnd,
                            st,
                            &mi.month,
                            &mi.label,
                            mi.total_secs,
                            mi.storage_bytes,
                        );
                    }
                }
                HitTarget::StorageDeleteRow(row) => {
                    let storage = (*st.app).orch.storage_summary();
                    if let Some(item) = storage.months.get(st.storage_scroll + row) {
                        if !item.is_current {
                            confirm_delete_month(
                                hwnd,
                                st,
                                &item.month,
                                &item.label,
                                item.total_secs,
                                item.bytes,
                            );
                        }
                    }
                }
                HitTarget::Toggle => (*st.app).mini_clicked(),
                HitTarget::Settings => (*st.app).open_settings(),
                HitTarget::ResetToday => confirm_reset_today(hwnd, st.app),
                HitTarget::None => {}
            }
            LRESULT(0)
        }

        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }

        WM_DESTROY => {
            let st = Box::from_raw(ptr);
            let _ = DeleteObject(st.font_hero.into());
            let _ = DeleteObject(st.font_value.into());
            let _ = DeleteObject(st.font_medium.into());
            let _ = DeleteObject(st.font_body.into());
            let _ = DeleteObject(st.font_small.into());
            let _ = DeleteObject(st.font_caps.into());
            let _ = DeleteObject(st.font_tiny.into());
            (*st.app).on_dashboard_closed();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
