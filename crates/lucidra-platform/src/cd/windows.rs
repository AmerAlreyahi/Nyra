// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows: a drive is `\\.\D:`, asked with `DeviceIoControl` (`ntddcdrm.h`).
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;

use lucidra_core::cd::{LEAD_IN, PER_SECOND, SECTOR, Toc, Track};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::Reads;

const READ_TOC: u32 = 0x0002_4000;
const READ_TOC_EX: u32 = 0x0002_4054;
const RAW_READ: u32 = 0x0002_403E;
const EJECT: u32 = 0x002D_4808;
/// The place of a raw read is counted in sectors of a data disc.
const COUNTED_IN: i64 = 2048;
const CDDA: i32 = 2;

/// `RAW_READ_INFO`.
#[repr(C)]
struct RawRead {
    place: i64,
    count: u32,
    mode: i32,
}

pub fn names() -> Vec<String> {
    let letters = crate::drive::imp::letters().into_iter();
    letters.map(|l| format!(r"\\.\{l}:")).collect()
}

/// One call to the drive; how many bytes it wrote to `to`.
///
/// # Safety
/// `given` is the struct `call` takes.
unsafe fn ask(f: &File, call: u32, given: &[u8], to: &mut [u8]) -> io::Result<usize> {
    let mut wrote = 0;
    let size = |b: &[u8]| u32::try_from(b.len()).unwrap_or(0);
    // SAFETY: an open device, two buffers with their sizes, and no overlapped work.
    let fine = unsafe {
        DeviceIoControl(
            f.as_raw_handle() as HANDLE,
            call,
            given.as_ptr().cast::<c_void>(),
            size(given),
            to.as_mut_ptr().cast::<c_void>(),
            size(to),
            &mut wrote,
            std::ptr::null_mut(),
        )
    };
    match fine {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(wrote as usize),
    }
}

pub fn open(name: &str) -> io::Result<Arc<dyn Reads>> {
    Ok(Arc::new(Disc(File::open(name)?)))
}

pub fn eject(name: &str) -> io::Result<()> {
    // SAFETY: takes nothing.
    unsafe { ask(&File::open(name)?, EJECT, &[], &mut []) }.map(drop)
}

struct Disc(File);

/// `CDROM_TOC`: its length, the first and the last track, then 8 bytes for each and for the end.
fn read(toc: &[u8]) -> Option<Toc> {
    let all = toc.get(4..)?.as_chunks::<8>().0;
    let count = usize::from(toc[3].checked_sub(toc[2])?) + 1;
    let place = |e: &[u8; 8]| {
        let [_, m, s, f] = [e[4], e[5], e[6], e[7]].map(u32::from);
        ((m * 60 + s) * PER_SECOND + f).saturating_sub(LEAD_IN)
    };
    let tracks = all.get(..count)?.iter().map(|e| Track {
        number: e[2],
        start: place(e),
        audio: e[1] & 4 == 0,
    });
    Toc::of(tracks.collect(), place(all.get(count)?))
}

impl Reads for Disc {
    fn toc(&self) -> io::Result<Option<Toc>> {
        let mut to = [0; 4 + 100 * 8];
        // SAFETY: takes nothing.
        let n = unsafe { ask(&self.0, READ_TOC, &[], &mut to) }?;
        Ok(to.get(..n).filter(|t| t.len() > 4).and_then(read))
    }

    fn sectors(&self, at: u32, to: &mut [u8]) -> io::Result<()> {
        let given = RawRead {
            place: i64::from(at) * COUNTED_IN,
            count: (to.len() / SECTOR) as u32,
            mode: CDDA,
        };
        // SAFETY: a struct without gaps, read as its bytes.
        let bytes = unsafe {
            std::slice::from_raw_parts((&raw const given).cast::<u8>(), size_of::<RawRead>())
        };
        // SAFETY: the struct this call takes; it writes `count` sectors, which `to` has room for.
        match unsafe { ask(&self.0, RAW_READ, bytes, to) }? {
            n if n == to.len() => Ok(()),
            _ => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }

    fn text(&self) -> Option<Vec<u8>> {
        let mut to = vec![0; 0xFFFF];
        // `CDROM_READ_TOC_EX`: format 5, and zeros
        // SAFETY: the struct this call takes.
        unsafe { ask(&self.0, READ_TOC_EX, &[5, 0, 0, 0], &mut to) }.ok()?;
        super::packs(&to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_as_windows_writes_it() {
        let mut toc = vec![0, 26, 1, 2];
        for (control, track, place) in [
            (0x10, 1, [0, 0, 2, 0]),
            (0x10, 2, [0, 1, 42, 10]),
            (0x10, 0xAA, [0, 3, 2, 0]),
        ] {
            toc.extend([0, control, track, 0]);
            toc.extend(place);
        }
        let toc = read(&toc).unwrap();
        let songs: Vec<_> = toc.songs().map(|s| (s.number, s.start)).collect();
        assert_eq!((songs, toc.end), (vec![(1, 0), (2, 7510)], 13_500));
        assert_eq!(read(&[0, 2, 1, 9]), None);
    }

    /// What is no drive is refused, and asking is safe whatever this computer has.
    #[test]
    fn no_drive_is_no_disc() {
        assert!(open(r"\\.\nyra-no-such-drive").is_err());
        let _ = crate::cd::look();
    }
}
