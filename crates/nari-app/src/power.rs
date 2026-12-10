// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeps the display awake while music plays, when the setting asks for it.
//!
//! `SetThreadExecutionState` is per thread and the flags reset when the display
//! state changes elsewhere, so it is re-asserted every frame instead of once.

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}

const ES_CONTINUOUS: u32 = 0x8000_0000;
const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

#[cfg(target_os = "windows")]
pub fn keep_awake(awake: bool) {
    let flags = if awake {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: the call takes a bitmask and has no other requirement.
    unsafe {
        SetThreadExecutionState(flags);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn keep_awake(_awake: bool) {}
