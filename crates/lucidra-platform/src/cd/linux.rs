// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux: the drives are `/dev/sr0` and on, asked through the kernel's own calls (`linux/cdrom.h`, `scsi/sg.h`).
//! The user needs to be allowed to read the drive, as whoever sits at the computer is.
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;

use lucidra_core::cd::{SECTOR, Toc, Track};

use super::Reads;

const DRIVE_STATUS: u64 = 0x5326;
const DISC_OK: libc::c_int = 4;
const READ_TOC_HEAD: u64 = 0x5305;
const READ_TOC_ENTRY: u64 = 0x5306;
const READ_AUDIO: u64 = 0x530E;
const EJECT: u64 = 0x5309;
const SG_IO: u64 = 0x2285;
/// A place counted in sectors, not minutes.
const IN_SECTORS: u8 = 1;
/// The "track" that is the disc's end.
const LEAD_OUT: u8 = 0xAA;

#[repr(C)]
struct TocHead {
    first: u8,
    last: u8,
}

#[repr(C)]
struct TocEntry {
    track: u8,
    /// Two halves of a byte: `adr` and `ctrl`.
    control: u8,
    format: u8,
    place: libc::c_int,
    mode: u8,
}

#[repr(C)]
struct ReadAudio {
    place: libc::c_int,
    format: u8,
    count: libc::c_int,
    to: *mut u8,
}

/// `sg_io_hdr`: one command to the drive.
#[repr(C)]
struct Command {
    interface: libc::c_int,
    direction: libc::c_int,
    length: u8,
    sense_max: u8,
    pieces: u16,
    size: u32,
    to: *mut libc::c_void,
    command: *const u8,
    sense: *mut u8,
    /// In ms.
    patience: u32,
    flags: u32,
    id: libc::c_int,
    mine: *mut libc::c_void,
    status: u8,
    masked_status: u8,
    message_status: u8,
    sense_written: u8,
    host_status: u16,
    driver_status: u16,
    left: libc::c_int,
    took: u32,
    info: u32,
}

pub fn names() -> Vec<String> {
    let Ok(all) = std::fs::read_dir("/sys/block") else {
        return Vec::new();
    };
    let mut names: Vec<String> = all
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("sr"))
        .map(|n| format!("/dev/{n}"))
        .collect();
    names.sort();
    names
}

fn device(name: &str) -> io::Result<File> {
    // (without waiting for a disc, and without pulling the tray in)
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(name)
}

/// One call to the drive with a number or a struct's address.
///
/// # Safety
/// `arg` is what `call` takes: a number, or the address of its struct, which is this thread's alone meanwhile.
unsafe fn ask(f: &File, call: u64, arg: usize) -> io::Result<libc::c_int> {
    // SAFETY: an open device; the caller's word on `arg`.
    match unsafe { libc::ioctl(f.as_raw_fd(), call as _, arg) } {
        r if r < 0 => Err(io::Error::last_os_error()),
        r => Ok(r),
    }
}

pub fn open(name: &str) -> io::Result<Arc<dyn Reads>> {
    let f = device(name)?;
    // SAFETY: takes a number: the disc that is in now.
    match unsafe { ask(&f, DRIVE_STATUS, libc::c_int::MAX as usize) }? {
        DISC_OK => Ok(Arc::new(Disc(f))),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}

pub fn eject(name: &str) -> io::Result<()> {
    // SAFETY: takes nothing.
    unsafe { ask(&device(name)?, EJECT, 0) }.map(drop)
}

struct Disc(File);

impl Disc {
    fn entry(&self, track: u8) -> io::Result<(u32, u8)> {
        let mut e = TocEntry {
            track,
            control: 0,
            format: IN_SECTORS,
            place: 0,
            mode: 0,
        };
        // SAFETY: the kernel fills `e`.
        unsafe { ask(&self.0, READ_TOC_ENTRY, &raw mut e as usize) }?;
        // (bit-fields begin at the other end of the byte there)
        let control = match cfg!(target_endian = "little") {
            true => e.control >> 4,
            false => e.control & 0xF,
        };
        Ok((u32::try_from(e.place).unwrap_or(0), control))
    }
}

impl Reads for Disc {
    fn toc(&self) -> io::Result<Option<Toc>> {
        let mut head = TocHead { first: 0, last: 0 };
        // SAFETY: the kernel fills `head`.
        unsafe { ask(&self.0, READ_TOC_HEAD, &raw mut head as usize) }?;
        let mut tracks = Vec::new();
        for number in head.first..=head.last.min(99) {
            let (start, control) = self.entry(number)?;
            tracks.push(Track {
                number,
                start,
                audio: control & 4 == 0,
            });
        }
        Ok(Toc::of(tracks, self.entry(LEAD_OUT)?.0))
    }

    fn sectors(&self, at: u32, to: &mut [u8]) -> io::Result<()> {
        let bad = |_| io::Error::from(io::ErrorKind::InvalidInput);
        let mut r = ReadAudio {
            place: at.try_into().map_err(bad)?,
            format: IN_SECTORS,
            count: (to.len() / SECTOR).try_into().map_err(bad)?,
            to: to.as_mut_ptr(),
        };
        // SAFETY: the kernel writes `count` sectors, which `to` has room for.
        unsafe { ask(&self.0, READ_AUDIO, &raw mut r as usize) }.map(drop)
    }

    fn text(&self) -> Option<Vec<u8>> {
        let mut to = vec![0u8; 0xFFFF];
        // READ TOC/PMA/ATIP, format 5
        let command = [0x43, 0, 5, 0, 0, 0, 0, 0xFF, 0xFF, 0];
        let mut sense = [0u8; 32];
        // SAFETY: plain numbers and addresses, for which all zeros is a value.
        let mut c: Command = unsafe { std::mem::zeroed() };
        c.interface = 'S' as libc::c_int;
        c.direction = -3; // from the drive
        c.length = command.len() as u8;
        c.sense_max = sense.len() as u8;
        c.size = to.len() as u32;
        c.to = to.as_mut_ptr().cast();
        c.command = command.as_ptr();
        c.sense = sense.as_mut_ptr();
        c.patience = 5000;
        // SAFETY: every address in `c` is to a buffer of the size given beside it, all alive until it returns.
        unsafe { ask(&self.0, SG_IO, &raw mut c as usize) }.ok()?;
        (c.status == 0 && c.host_status == 0).then_some(())?;
        super::packs(&to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The structs are as large as the kernel's (`linux/cdrom.h`, `scsi/sg.h`).
    #[test]
    fn the_kernels_structs() {
        assert_eq!(size_of::<TocHead>(), 2);
        assert_eq!(size_of::<TocEntry>(), 12);
        #[cfg(target_pointer_width = "64")]
        assert_eq!((size_of::<ReadAudio>(), size_of::<Command>()), (24, 88));
    }

    /// What is no drive is refused, and asking is safe whatever this computer has.
    #[test]
    fn no_drive_is_no_disc() {
        assert!(open("/dev/null").is_err() && open("/no/such/drive").is_err());
        assert!(eject("/dev/null").is_err());
        let null = Disc(device("/dev/null").unwrap());
        assert!(null.toc().is_err() && null.text().is_none());
        assert!(null.sectors(0, &mut [0; SECTOR]).is_err());
        let _ = super::super::look();
    }
}
