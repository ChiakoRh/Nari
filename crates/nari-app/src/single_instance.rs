// SPDX-License-Identifier: GPL-3.0-or-later

//! One Nari per session. A second launch brings the running window forward and
//! exits, so two processes never write the same database.

use std::sync::atomic::{AtomicIsize, Ordering};

/// Held for the lifetime of the process; dropping it would release the lock.
static MUTEX: AtomicIsize = AtomicIsize::new(0);

/// Takes the session-wide lock. `false` means another Nari owns it, and this
/// call has already tried to raise that window.
#[cfg(windows)]
pub fn acquire() -> bool {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    const ERROR_ALREADY_EXISTS: u32 = 183;

    let name: Vec<u16> = "Local\\Nari.SingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: no attributes, a NUL-terminated name that outlives the call, and
    // the handle is either kept forever or discarded by the null check.
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        // Without a lock the player still works; refusing to start would not.
        log::warn!("single instance: CreateMutexW failed ({})", unsafe {
            GetLastError()
        });
        return true;
    }
    // SAFETY: reading the error of the call just made.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        focus_existing();
        return false;
    }
    MUTEX.store(handle as isize, Ordering::Relaxed);
    true
}

#[cfg(windows)]
fn focus_existing() {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> *mut c_void;
        fn IsIconic(window: *mut c_void) -> i32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn ShowWindow(window: *mut c_void, command: i32) -> i32;
    }

    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    let title: Vec<u16> = "Nari".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated title that outlives the call; the handle is only
    // used while the other process still owns it.
    unsafe {
        let window = FindWindowW(std::ptr::null(), title.as_ptr());
        if window.is_null() {
            return;
        }
        // Hidden in the tray and minimised are two different states; the first
        // needs a show, the second a restore.
        ShowWindow(
            window,
            if IsIconic(window) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(window);
    }
}

#[cfg(not(windows))]
pub fn acquire() -> bool {
    true
}
