// SPDX-License-Identifier: GPL-3.0-or-later
//! The `Run` key of the current user: value `Nyra` holds the command.
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Nyra";

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(Some(0))
        .collect()
}

fn check(code: u32) -> io::Result<()> {
    match code {
        0 => Ok(()),
        c => Err(io::Error::from_raw_os_error(c as i32)),
    }
}

pub(super) fn set(on: bool, exe: &Path) -> io::Result<()> {
    let key = wide(KEY);
    let value = wide(VALUE);
    let mut hkey: HKEY = 0;
    // SAFETY: NUL-terminated wide strings that outlive the calls; `hkey` is closed below.
    unsafe {
        check(RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        ))?;
        let result = match on {
            true => {
                let data = wide(&super::command(exe));
                check(RegSetValueExW(
                    hkey,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                ))
            }
            false => match RegDeleteValueW(hkey, value.as_ptr()) {
                ERROR_FILE_NOT_FOUND => Ok(()),
                code => check(code),
            },
        };
        RegCloseKey(hkey);
        result
    }
}

pub(super) fn command() -> io::Result<Option<String>> {
    let key = wide(KEY);
    let value = wide(VALUE);
    let mut hkey: HKEY = 0;
    // SAFETY: as `set`; the buffer is `len` bytes and the call reports how many it filled.
    unsafe {
        match RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            code => check(code)?,
        }
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let code = RegQueryValueExW(
            hkey,
            value.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        );
        RegCloseKey(hkey);
        match code {
            ERROR_FILE_NOT_FOUND => Ok(None),
            0 => {
                buf.truncate(len as usize / 2);
                while buf.last() == Some(&0) {
                    buf.pop();
                }
                Ok(Some(String::from_utf16_lossy(&buf)))
            }
            c => Err(io::Error::from_raw_os_error(c as i32)),
        }
    }
}
