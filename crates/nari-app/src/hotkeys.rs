// SPDX-License-Identifier: GPL-3.0-or-later

//! Hardware media keys.
//!
//! `RegisterHotKey` delivers `WM_HOTKEY` to the message queue of the thread
//! that registered it, and only that thread can pump it. The UI thread belongs
//! to CUI's own event loop, so the registration and the `GetMessageW` pump live
//! on a dedicated thread that forwards each keypress through a channel.

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
}

const VK_MEDIA_NEXT_TRACK: u32 = 0xB0;
const VK_MEDIA_PREV_TRACK: u32 = 0xB1;
const VK_MEDIA_STOP: u32 = 0xB2;
const VK_MEDIA_PLAY_PAUSE: u32 = 0xB3;

/// `MOD_NOREPEAT` keeps a held key from repeating; the id is ours to choose.
const MOD_NOREPEAT: u32 = 0x4000;
const WM_HOTKEY: u32 = 0x0312;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn RegisterHotKey(hwnd: *mut c_void, id: i32, modifiers: u32, vk: u32) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
}

#[cfg(target_os = "windows")]
pub fn spawn() -> Receiver<MediaKey> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let keys = [
            (1, VK_MEDIA_PLAY_PAUSE, MediaKey::PlayPause),
            (2, VK_MEDIA_NEXT_TRACK, MediaKey::Next),
            (3, VK_MEDIA_PREV_TRACK, MediaKey::Previous),
            (4, VK_MEDIA_STOP, MediaKey::Stop),
        ];
        let mut registered = Vec::new();
        for (id, vk, key) in keys {
            // SAFETY: no pointers; the thread owns the message queue.
            let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, MOD_NOREPEAT, vk) };
            if ok != 0 {
                registered.push((id, key));
            } else {
                log::warn!("media key {vk:#x} is taken by another program");
            }
        }
        if registered.is_empty() {
            return;
        }
        loop {
            let mut msg = Msg {
                hwnd: std::ptr::null_mut(),
                message: 0,
                wparam: 0,
                lparam: 0,
                time: 0,
                pt: Point { x: 0, y: 0 },
            };
            // SAFETY: `msg` is a valid writable `MSG` for the duration of the call.
            let got = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if got <= 0 {
                return;
            }
            if msg.message == WM_HOTKEY {
                let id = msg.wparam as i32;
                if let Some((_, key)) = registered.iter().find(|(known, _)| *known == id) {
                    if tx.send(*key).is_err() {
                        return;
                    }
                }
            } else {
                // SAFETY: the message came from this thread's queue.
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    });
    rx
}

#[cfg(not(target_os = "windows"))]
pub fn spawn() -> Receiver<MediaKey> {
    // Wayland and X11 hand media keys to whatever owns the session, not to a
    // window; there is nothing to register here yet.
    let (_tx, rx) = mpsc::channel();
    rx
}
