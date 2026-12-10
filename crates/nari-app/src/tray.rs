// SPDX-License-Identifier: GPL-3.0-or-later

//! The notification-area icon.
//!
//! CUI owns its window procedure and does not hand out its `HWND`, so the icon
//! lives in a second, hidden window created here. Closing the main window is
//! intercepted by subclassing it: with "close to tray" on, the window hides and
//! the process keeps playing instead of exiting.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    PlayPause,
    Next,
    Previous,
}

type Hwnd = *mut c_void;
type Hicon = *mut c_void;
type Hmenu = *mut c_void;
type WndProc = extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const WM_NULL: u32 = 0x0000;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_APP_TRAY: u32 = 0x8000 + 1;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const GWLP_WNDPROC: i32 = -4;

const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;

const MF_STRING: u32 = 0x0;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_RETURNCMD: u32 = 0x100;

const IDI_APPLICATION: usize = 32512;
const IMAGE_ICON: u32 = 1;
const LR_LOADFROMFILE: u32 = 0x10;

static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
static OLD_PROC: AtomicIsize = AtomicIsize::new(0);
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);
static TRAY_SINGLE_CLICK: AtomicBool = AtomicBool::new(false);
/// Set by the tray's Quit and never cleared: the settings sync rewrites
/// `CLOSE_TO_TRAY` on every frame, so it cannot carry a one-shot request.
static QUITTING: AtomicBool = AtomicBool::new(false);
static SENDER: OnceLock<Sender<TrayCommand>> = OnceLock::new();

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: *mut c_void,
    icon: Hicon,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: Hwnd,
    id: u32,
    flags: u32,
    callback_message: u32,
    icon: Hicon,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    timeout_or_version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon_icon: Hicon,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn CallWindowProcW(
        proc: Option<WndProc>,
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn FindWindowW(class: *const u16, name: *const u16) -> Hwnd;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn LoadIconW(instance: *mut c_void, name: *const u16) -> Hicon;
    fn LoadImageW(
        instance: *mut c_void,
        name: *const u16,
        kind: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> Hicon;
    fn CreatePopupMenu() -> Hmenu;
    fn AppendMenuW(menu: Hmenu, flags: u32, id: usize, text: *const u16) -> i32;
    fn DestroyMenu(menu: Hmenu) -> i32;
    fn TrackPopupMenu(
        menu: Hmenu,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Hwnd,
        rect: *const c_void,
    ) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn send(command: TrayCommand) {
    if let Some(sender) = SENDER.get() {
        let _ = sender.send(command);
    }
    wake();
}

/// Nudges the UI thread. Commands are drained from the frame loop, and CUI
/// blocks inside `GetMessage` while the window is hidden, so a queued command
/// would sit there until the next unrelated event without this.
fn wake() {
    #[cfg(target_os = "windows")]
    {
        let main = MAIN_WINDOW.load(Ordering::Relaxed) as Hwnd;
        if !main.is_null() {
            // SAFETY: the handle is the main window this module subclassed.
            unsafe {
                PostMessageW(main, WM_NULL, 0, 0);
            }
        }
    }
}

/// Tray clicks and menu choices, delivered to the UI thread on the frame loop.
pub fn spawn() -> Receiver<TrayCommand> {
    let (tx, rx) = mpsc::channel();
    let _ = SENDER.set(tx);

    #[cfg(target_os = "windows")]
    std::thread::spawn(|| {
        // SAFETY: every handle used here is created on this thread and released
        // before it returns; no pointer outlives its owner.
        unsafe {
            run();
        }
    });

    rx
}

/// Whether closing the window should hide it instead of quitting.
pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

/// Whether a single left click on the icon shows or hides the window.
pub fn set_tray_single_click(enabled: bool) {
    TRAY_SINGLE_CLICK.store(enabled, Ordering::Relaxed);
}

/// Flips the window between shown and hidden, for the single click mode.
fn toggle_main() {
    #[cfg(target_os = "windows")]
    {
        let main = MAIN_WINDOW.load(Ordering::Relaxed) as Hwnd;
        if main.is_null() {
            return;
        }
        // SAFETY: the handle is the main window this module subclassed.
        unsafe {
            if IsWindowVisible(main) != 0 {
                ShowWindow(main, SW_HIDE);
            } else {
                ShowWindow(main, SW_SHOW);
                SetForegroundWindow(main);
            }
        }
    }
}

/// Brings the hidden window back from the tray.
pub fn show_main() {
    #[cfg(target_os = "windows")]
    {
        let main = MAIN_WINDOW.load(Ordering::Relaxed) as Hwnd;
        if !main.is_null() {
            // SAFETY: the handle is the main window this module subclassed.
            unsafe {
                ShowWindow(main, SW_SHOW);
                SetForegroundWindow(main);
            }
        }
    }
}

/// Closes the main window even when close-to-tray is on.
pub fn request_quit() {
    QUITTING.store(true, Ordering::Relaxed);
    #[cfg(target_os = "windows")]
    {
        let main = MAIN_WINDOW.load(Ordering::Relaxed) as Hwnd;
        if !main.is_null() {
            // SAFETY: the handle is the main window this module subclassed.
            unsafe {
                PostMessageW(main, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn run() {
    let class_name = wide("NariTrayWindow");
    let instance = GetModuleHandleW(std::ptr::null());
    let class = WndClassW {
        style: 0,
        wnd_proc: Some(tray_proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: std::ptr::null_mut(),
        cursor: std::ptr::null_mut(),
        background: std::ptr::null_mut(),
        menu_name: std::ptr::null(),
        class_name: class_name.as_ptr(),
    };
    if RegisterClassW(&class) == 0 {
        log::warn!("tray: RegisterClassW failed ({})", GetLastError());
        return;
    }
    let window = CreateWindowExW(
        0,
        class_name.as_ptr(),
        class_name.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    );
    if window.is_null() {
        log::warn!("tray: CreateWindowExW failed ({})", GetLastError());
        return;
    }

    let mut data = NotifyIconDataW {
        cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
        hwnd: window,
        id: 1,
        flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        callback_message: WM_APP_TRAY,
        icon: tray_icon(),
        tip: [0; 128],
        state: 0,
        state_mask: 0,
        info: [0; 256],
        timeout_or_version: 0,
        info_title: [0; 64],
        info_flags: 0,
        guid: [0; 16],
        balloon_icon: std::ptr::null_mut(),
    };
    for (slot, unit) in data.tip.iter_mut().zip("Nari".encode_utf16()) {
        *slot = unit;
    }
    if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
        log::warn!("tray: Shell_NotifyIconW failed ({})", GetLastError());
    }

    loop {
        // The main window does not exist until CUI has created it, which is
        // why the subclass is installed from here rather than from `main`.
        if MAIN_WINDOW.load(Ordering::Relaxed) == 0 {
            let main = FindWindowW(std::ptr::null(), wide("Nari").as_ptr());
            if !main.is_null() {
                let procedure = main_proc as *const () as isize;
                let previous = SetWindowLongPtrW(main, GWLP_WNDPROC, procedure);
                if previous != 0 {
                    MAIN_WINDOW.store(main as isize, Ordering::Relaxed);
                    OLD_PROC.store(previous, Ordering::Relaxed);
                    log::info!("tray: icon added");
                }
            }
        }

        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
        if got <= 0 || msg.message == WM_QUIT {
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    Shell_NotifyIconW(NIM_DELETE, &data);
    DestroyWindow(window);
}

#[cfg(target_os = "windows")]
unsafe fn tray_icon() -> Hicon {
    // Same lookup as the bundled fonts: beside the executable for a shipped
    // build, the workspace root under `cargo run`, then a bare `nari.ico`.
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("nari.ico"));
            candidates.push(dir.join("nari.ico"));
        }
    }
    candidates.push(std::path::PathBuf::from("resources").join("nari.ico"));
    for path in candidates {
        if !path.exists() {
            continue;
        }
        let wide_path = wide(&path.to_string_lossy());
        let icon = LoadImageW(
            std::ptr::null_mut(),
            wide_path.as_ptr(),
            IMAGE_ICON,
            0,
            0,
            LR_LOADFROMFILE,
        );
        if !icon.is_null() {
            log::info!("tray: icon from {}", path.display());
            return icon;
        }
    }
    log::warn!("tray: no nari.ico found, using the stock application icon");
    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION as *const u16)
}

#[cfg(target_os = "windows")]
extern "system" fn tray_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_APP_TRAY {
        let event = (lparam & 0xFFFF) as u32;
        match event {
            WM_LBUTTONUP => {
                if TRAY_SINGLE_CLICK.load(Ordering::Relaxed) {
                    toggle_main();
                }
            }
            WM_LBUTTONDBLCLK => show_main(),
            WM_RBUTTONUP => {
                // SAFETY: the menu is ours and freed in this arm.
                unsafe {
                    show_menu(hwnd, wparam);
                }
            }
            _ => {}
        }
        return 0;
    }
    // SAFETY: forwarding a message this window received to the default handler.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(target_os = "windows")]
unsafe fn show_menu(hwnd: Hwnd, _id: usize) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (id, text) in [(1, "Play/Pause"), (2, "Next"), (3, "Previous")] {
        AppendMenuW(menu, MF_STRING, id, wide(text).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    for (id, text) in [(4, "Show Nari"), (5, "Quit")] {
        AppendMenuW(menu, MF_STRING, id, wide(text).as_ptr());
    }

    let mut point = Point { x: 0, y: 0 };
    GetCursorPos(&mut point);
    // Without foreground first, the popup does not close on an outside click.
    SetForegroundWindow(hwnd);
    let choice = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD,
        point.x,
        point.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, 0, 0, 0);
    DestroyMenu(menu);

    match choice {
        1 => send(TrayCommand::PlayPause),
        2 => send(TrayCommand::Next),
        3 => send(TrayCommand::Previous),
        // Show and Quit are done here rather than queued: they have to work
        // while the UI thread is asleep in `GetMessage`.
        4 => show_main(),
        5 => request_quit(),
        _ => {}
    }
}

/// The main window's replacement procedure: hides on close when the setting
/// says so, otherwise hands the message back to CUI.
#[cfg(target_os = "windows")]
extern "system" fn main_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg == WM_CLOSE && !QUITTING.load(Ordering::Relaxed) && CLOSE_TO_TRAY.load(Ordering::Relaxed)
    {
        // SAFETY: `hwnd` is the window this procedure was installed on.
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
        return 0;
    }
    let old = OLD_PROC.load(Ordering::Relaxed);
    if old == 0 {
        // SAFETY: the window has no previous procedure to fall back to.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: the stored pointer came from `SetWindowLongPtrW` on this window.
    unsafe {
        CallWindowProcW(
            Some(std::mem::transmute::<isize, WndProc>(old)),
            hwnd,
            msg,
            wparam,
            lparam,
        )
    }
}
