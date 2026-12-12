//! Per-user Windows startup registration (`HKCU\...\Run`).
//!
//! Keeps Taskbar-Focus launching automatically when the user signs in, without
//! requiring administrator access or creating scheduled tasks.

use windows::Win32::System::Registry::KEY_SET_VALUE;

use crate::os::registry::Key;

pub const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const RUN_VALUE_NAME: &str = "TaskbarFocus";

/// Register or remove the per-user startup entry for the current executable.
pub fn sync(enabled: bool) -> bool {
    let Some(key) = Key::open(RUN_KEY_PATH, KEY_SET_VALUE) else {
        return false;
    };
    if enabled {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let command = format!("\"{}\" --background", exe.display());
        key.set_string(RUN_VALUE_NAME, &command)
    } else {
        if !is_enabled() {
            return true;
        }
        key.delete_value(RUN_VALUE_NAME)
    }
}

/// Whether the current user has a startup entry registered for Taskbar-Focus.
pub fn is_enabled() -> bool {
    Key::open_read(RUN_KEY_PATH)
        .and_then(|k| k.get_string(RUN_VALUE_NAME))
        .is_some()
}
