//! Remembering in-flight Focus and Timer state across a restart or shutdown.
//!
//! Stored next to the config as `session.toml`. Both the active mode and any
//! paused background mode snapshot are preserved so switching modes or
//! restarting the machine never loses progress.

use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::timer::{FocusSnapshot, Mode, Phase, State, Timer};

const FILE: &str = "session.toml";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SavedPhase {
    #[default]
    None,
    Focus,
    ShortBreak,
    LongBreak,
    Timer,
}

impl From<Phase> for SavedPhase {
    fn from(p: Phase) -> Self {
        match p {
            Phase::Focus => SavedPhase::Focus,
            Phase::ShortBreak => SavedPhase::ShortBreak,
            Phase::LongBreak => SavedPhase::LongBreak,
        }
    }
}

impl TryFrom<SavedPhase> for Phase {
    type Error = ();

    fn try_from(p: SavedPhase) -> Result<Self, ()> {
        match p {
            SavedPhase::Focus => Ok(Phase::Focus),
            SavedPhase::ShortBreak => Ok(Phase::ShortBreak),
            SavedPhase::LongBreak => Ok(Phase::LongBreak),
            SavedPhase::None | SavedPhase::Timer => Err(()),
        }
    }
}

/// Preserved focus or break interval stored alongside an active Timer session.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedFocus {
    pub phase: SavedPhase,
    pub total_secs: f64,
    pub remaining_secs: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSession {
    pub phase: SavedPhase,
    pub total_secs: f64,
    pub remaining_secs: f64,
    pub running: bool,
    pub completed_focus: u32,
    /// Unix seconds at the moment of saving.
    pub saved_at: u64,
    pub active_mode: Option<String>,
    pub saved_focus: Option<SavedFocus>,
    pub saved_stopwatch_secs: Option<f64>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn path() -> Option<std::path::PathBuf> {
    crate::config::app_dir().map(|d| d.join(FILE))
}

fn mode_name(mode: Mode) -> String {
    match mode {
        Mode::Focus => "focus".into(),
        Mode::Timer => "timer".into(),
    }
}

/// Persist the active state and any background-mode snapshot, or clear when empty.
pub fn save(timer: &Timer) {
    let Some(p) = path() else { return };
    let bg_focus = timer.saved_focus().map(|s| SavedFocus {
        phase: s.phase.into(),
        total_secs: s.total.as_secs_f64(),
        remaining_secs: s.remaining.as_secs_f64(),
    });
    let bg_stopwatch = timer
        .saved_stopwatch()
        .filter(|d| !d.is_zero())
        .map(|d| d.as_secs_f64());

    if !timer.state().is_active() && bg_focus.is_none() && bg_stopwatch.is_none() {
        let _ = std::fs::remove_file(&p);
        return;
    }

    let (phase, total_secs, remaining_secs, running) = match timer.state() {
        State::Idle => (SavedPhase::None, 0.0, 0.0, false),
        State::Running {
            phase,
            total,
            remaining,
        } => (
            (*phase).into(),
            total.as_secs_f64(),
            remaining.as_secs_f64(),
            true,
        ),
        State::Paused {
            phase,
            total,
            remaining,
        } => (
            (*phase).into(),
            total.as_secs_f64(),
            remaining.as_secs_f64(),
            false,
        ),
        State::StopwatchRunning { elapsed } => {
            (SavedPhase::Timer, 0.0, elapsed.as_secs_f64(), true)
        }
        State::StopwatchPaused { elapsed } => {
            (SavedPhase::Timer, 0.0, elapsed.as_secs_f64(), false)
        }
    };

    let saved = SavedSession {
        phase,
        total_secs,
        remaining_secs,
        running,
        completed_focus: timer.completed_focus(),
        saved_at: now_unix(),
        active_mode: Some(mode_name(timer.mode())),
        saved_focus: bg_focus,
        saved_stopwatch_secs: bg_stopwatch,
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = toml::to_string_pretty(&saved) {
        let tmp = p.with_extension("toml.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

pub fn clear() {
    if let Some(p) = path() {
        let _ = std::fs::remove_file(p);
    }
}

/// Rebuild a timer from disk, always returning it paused.
pub fn restore() -> Option<Timer> {
    let raw = std::fs::read_to_string(path()?).ok()?;
    let s: SavedSession = toml::from_str(&raw).ok()?;
    Some(rebuild(&s, now_unix()))
}

/// Testable core of [`restore`].
pub fn rebuild(s: &SavedSession, now: u64) -> Timer {
    let bg_focus = s.saved_focus.as_ref().and_then(|f| {
        let phase = Phase::try_from(f.phase).ok()?;
        let remaining = Duration::from_secs_f64(f.remaining_secs.max(0.0));
        if remaining.is_zero() {
            return None;
        }
        Some(FocusSnapshot {
            phase,
            total: Duration::from_secs_f64(f.total_secs.max(1.0)),
            remaining,
        })
    });
    let bg_stopwatch = s
        .saved_stopwatch_secs
        .map(|secs| Duration::from_secs_f64(secs.max(0.0)))
        .filter(|d| !d.is_zero());

    let mode = match s.active_mode.as_deref() {
        Some("timer") => Mode::Timer,
        Some("focus") => Mode::Focus,
        _ => {
            if s.phase == SavedPhase::Timer {
                Mode::Timer
            } else {
                Mode::Focus
            }
        }
    };

    let state = match s.phase {
        SavedPhase::None => State::Idle,
        SavedPhase::Timer => {
            let elapsed = Duration::from_secs_f64(s.remaining_secs.max(0.0));
            if elapsed.is_zero() {
                State::Idle
            } else {
                State::StopwatchPaused { elapsed }
            }
        }
        other => match Phase::try_from(other) {
            Ok(phase) => {
                let away = Duration::from_secs(now.saturating_sub(s.saved_at));
                let remaining = Duration::from_secs_f64(s.remaining_secs.max(0.0));
                let left = if s.running {
                    remaining.saturating_sub(away)
                } else {
                    remaining
                };
                if left.is_zero() {
                    State::Idle
                } else {
                    State::Paused {
                        phase,
                        total: Duration::from_secs_f64(s.total_secs.max(1.0)),
                        remaining: left,
                    }
                }
            }
            Err(()) => State::Idle,
        },
    };

    Timer::restore_full(mode, state, bg_focus, bg_stopwatch, s.completed_focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(running: bool, remaining: f64, saved_at: u64) -> SavedSession {
        SavedSession {
            phase: SavedPhase::Focus,
            total_secs: 1500.0,
            remaining_secs: remaining,
            running,
            completed_focus: 3,
            saved_at,
            ..Default::default()
        }
    }

    #[test]
    fn running_session_loses_the_time_the_app_was_closed() {
        let t = rebuild(&saved(true, 600.0, 1000), 1300);
        assert_eq!(t.state().remaining(), Some(Duration::from_secs(300)));
        assert!(
            matches!(t.state(), State::Paused { .. }),
            "never auto-resumes"
        );
        assert_eq!(t.completed_focus(), 3);
    }

    #[test]
    fn stale_session_is_dropped_but_cadence_survives() {
        let t = rebuild(&saved(true, 600.0, 100_000), 200_000);
        assert_eq!(*t.state(), State::Idle);
        assert_eq!(t.completed_focus(), 3, "long-break cadence is preserved");
    }

    #[test]
    fn stopwatch_session_restores_paused_in_timer_mode() {
        let s = SavedSession {
            phase: SavedPhase::Timer,
            total_secs: 0.0,
            remaining_secs: 125.0,
            running: true,
            completed_focus: 2,
            saved_at: 1000,
            ..Default::default()
        };
        let t = rebuild(&s, 1500);
        assert_eq!(t.mode(), Mode::Timer);
        assert_eq!(
            *t.state(),
            State::StopwatchPaused {
                elapsed: Duration::from_secs(125)
            }
        );
        assert_eq!(t.completed_focus(), 2);
    }

    #[test]
    fn dual_mode_snapshot_restores_paused_timer_and_background_focus() {
        let s = SavedSession {
            phase: SavedPhase::Timer,
            total_secs: 0.0,
            remaining_secs: 75.0,
            running: false,
            completed_focus: 1,
            saved_at: 1000,
            active_mode: Some("timer".into()),
            saved_focus: Some(SavedFocus {
                phase: SavedPhase::Focus,
                total_secs: 1500.0,
                remaining_secs: 900.0,
            }),
            saved_stopwatch_secs: None,
        };
        let mut t = rebuild(&s, 9999);
        assert_eq!(t.mode(), Mode::Timer);
        assert_eq!(t.state().elapsed(), Some(Duration::from_secs(75)));
        t.update(
            crate::timer::Cmd::SetMode(Mode::Focus),
            &crate::config::Config::default().plan(),
        );
        assert_eq!(t.state().remaining(), Some(Duration::from_secs(900)));
        assert!(t.state().is_paused());
    }
}
