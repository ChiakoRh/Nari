// SPDX-License-Identifier: GPL-3.0-or-later

//! Window position and size, remembered across launches.
//!
//! CUI creates the window before any of our code runs and offers no placement
//! API, so the handle is taken from the window title and moved with Win32.

/// The rectangle is outer window bounds in physical pixels, which is what the
/// window manager reports and expects back.
pub type Bounds = (i32, i32, i32, i32);

/// Reads the stored `x,y,w,h`. Anything malformed, or too small to hold the
/// layout, is ignored rather than fought with.
pub fn parse(text: &str) -> Option<Bounds> {
    let mut parts = text.split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    let width: i32 = parts.next()?.trim().parse().ok()?;
    let height: i32 = parts.next()?.trim().parse().ok()?;
    (width >= 640 && height >= 480).then_some((x, y, width, height))
}

/// Puts the window back where it was last time. A no-op on other platforms.
#[cfg(windows)]
pub fn apply(bounds: Bounds) {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> *mut c_void;
        fn SetWindowPos(
            window: *mut c_void,
            after: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
    }

    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;

    let (x, y, width, height) = bounds;
    let title: Vec<u16> = "Nari".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated title that outlives the call, and a handle only
    // used while the window exists.
    unsafe {
        let window = FindWindowW(std::ptr::null(), title.as_ptr());
        if window.is_null() {
            return;
        }
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(not(windows))]
pub fn apply(_bounds: Bounds) {}

/// The current outer bounds, or `None` while the window is minimised or
/// maximised: the restored rectangle is the one worth keeping.
#[cfg(windows)]
pub fn current() -> Option<Bounds> {
    use std::ffi::c_void;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> *mut c_void;
        fn GetWindowRect(window: *mut c_void, rect: *mut Rect) -> i32;
        fn IsIconic(window: *mut c_void) -> i32;
        fn IsZoomed(window: *mut c_void) -> i32;
    }

    let title: Vec<u16> = "Nari".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the rect is initialised by the call, and the handle is only used
    // while the window exists.
    unsafe {
        let window = FindWindowW(std::ptr::null(), title.as_ptr());
        if window.is_null() || IsIconic(window) != 0 || IsZoomed(window) != 0 {
            return None;
        }
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(window, &mut rect) == 0 {
            return None;
        }
        Some((
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ))
    }
}

#[cfg(not(windows))]
pub fn current() -> Option<Bounds> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_rectangle_round_trips() {
        assert_eq!(parse("100,50,1180,760"), Some((100, 50, 1180, 760)));
    }

    #[test]
    fn nonsense_is_ignored() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("1,2"), None);
        assert_eq!(parse("1,2,3,4"), None);
        assert_eq!(parse("a,b,c,d"), None);
    }
}
