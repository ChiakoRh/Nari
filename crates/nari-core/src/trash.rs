// SPDX-License-Identifier: GPL-3.0-or-later

//! Deleting library files. Windows recycles them so the delete is undoable;
//! nothing here removes a file outright.

use std::io;
use std::path::Path;

/// Moves `path` to the Recycle Bin. Fails when the file is locked by another
/// program, which includes a player still holding the track.
#[cfg(windows)]
pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        any_operations_aborted: i32,
        name_mappings: *mut c_void,
        progress_title: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(operation: *mut ShFileOpStructW) -> i32;
    }

    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    // The API takes a list ending in two NULs, not one.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);

    let mut operation = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: from.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        any_operations_aborted: 0,
        name_mappings: std::ptr::null_mut(),
        progress_title: std::ptr::null(),
    };

    // SAFETY: the struct and the NUL-terminated path live for the call, and
    // both pointers the API reads come from them.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 {
        return Err(io::Error::other(describe(code, operation.any_operations_aborted)));
    }
    if operation.any_operations_aborted != 0 {
        return Err(io::Error::other("the delete was cancelled"));
    }
    Ok(())
}

/// `SHFileOperationW` returns its own `DE_*` codes, not a `GetLastError`
/// number, so `io::Error::from_raw_os_error` used to label each failure with
/// whatever unrelated Windows error shared the number.
#[cfg(windows)]
fn describe(code: i32, aborted: i32) -> String {
    let text = match code {
        0x71 => "the source and target are the same file",
        0x72 => "only one target can be given for several sources",
        0x73 => "source and target are different folders",
        0x74 => "the source is a root folder",
        0x75 => "the operation was cancelled",
        0x76 => "the target folder is inside a source folder",
        0x78 => "access to the file was denied",
        0x79 => "the path is too deep",
        0x7A => "the same file was given more than once",
        0x7C => "the path is invalid",
        0x7D => "the file is already in that folder",
        0x7E => "the target folder name is an existing file",
        0x7F => "the file name is an existing folder",
        0x81 => "the file name is too long",
        0x82 => "the target is a CD-ROM",
        0x83 => "the target is a DVD",
        0x84 => "the target is a recordable CD",
        0x85 => "the file is too large for the target",
        0x86 => "the file is on a CD-ROM",
        0x87 => "the file is on a DVD",
        0x88 => "the file is on a recordable CD",
        0x10000 => "the operation was cancelled",
        0x10001 => "some files were not deleted",
        other => return format!("the delete failed with code {other:#x}"),
    };
    if aborted != 0 && code != 0x75 && code != 0x10000 {
        return format!("{text}; the shell also reported a cancel");
    }
    text.to_string()
}

/// Only Windows has a Recycle Bin; elsewhere this reports the gap instead of
/// deleting without a way back.
#[cfg(not(windows))]
pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    let _ = path;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "moving files to the Recycle Bin is Windows only",
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "leaves a file in the real Recycle Bin"]
    fn a_file_lands_in_the_recycle_bin() {
        let path = std::env::temp_dir().join("nari-recycle-test.txt");
        std::fs::write(&path, "nari").unwrap();
        move_to_recycle_bin(&path).unwrap();
        assert!(!path.exists());
    }
}
