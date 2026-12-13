// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared by the `lucidra-raw` helper integration tests: the helper under test, scratch folders,
//! a valid DNG, and the recipes of the crash inputs (the committed fixtures are built from them).
#![allow(dead_code)]
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lucidra_media::image::raw_helper;
use lucidra_media::image::testing::{ExifEntry as E, PatchValue, dng, patch_entry, solid_jpeg};
use lucidra_media::image::{self as media, Format, Step, Ticket};

static SERIAL: Mutex<()> = Mutex::new(());

/// Serialises the tests of one file (they share the one helper) and points them at `lucidra-raw`.
pub fn setup_helper() -> std::sync::MutexGuard<'static, ()> {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_lucidra-raw"));
    raw_helper::set_executable(exe, Vec::new());
    guard
}

pub fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("lucidra-helper-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn valid_dng_bytes() -> Vec<u8> {
    let prev = solid_jpeg(800, 600, [40, 120, 200]);
    dng(
        128,
        96,
        |_, _| [10_000, 55_000, 10_000],
        Some((800, 600, &prev)),
        Some(1),
        &[E::Ascii(0x010F, "Nikon"), E::Ascii(0x0110, "Nikon Z8")],
        &[
            E::Ascii(0x9003, "2026:12:13 02:00:00"),
            E::Short(0x8827, 200),
            E::Ascii(0xA434, "NIKKOR Z 50mm f/1.8 S"),
        ],
        &[],
    )
}

/// A long value for [`patch_entry`].
fn long(v: u32) -> PatchValue<'static> {
    PatchValue::Inline(v.to_le_bytes())
}

/// `brk_04`: IFD0's next-IFD pointer points back at IFD0, so `rawler` loops until the timeout.
pub fn gen_brk_04_ifd_self_loop() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    // IFD0 starts at offset 8; count is u16 at [8..10]; next_ifd u32 is at 8 + 2 + count*12.
    let count = u16::from_le_bytes([b[8], b[9]]) as usize;
    let next_at = 8 + 2 + count * 12;
    b[next_at..next_at + 4].copy_from_slice(&8u32.to_le_bytes());
    b
}

/// `brk_14`: an IFD0 entry claiming 0x7FFF_FFFF LONGs: the allocation aborts the process.
pub fn gen_brk_14_entry_count_bomb() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    b[12..14].copy_from_slice(&4u16.to_le_bytes()); // LONG
    b[14..18].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    b
}

/// `brk_17`: the preview SubIFD says `SamplesPerPixel = 16387`.
pub fn gen_brk_17_samples_per_pixel_bomb() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    let mut needle = [0u8; 12];
    needle[0..2].copy_from_slice(&0x0115u16.to_le_bytes());
    needle[2..4].copy_from_slice(&3u16.to_le_bytes());
    needle[4..8].copy_from_slice(&1u32.to_le_bytes());
    needle[8..10].copy_from_slice(&3u16.to_le_bytes());
    let pos = b
        .windows(12)
        .position(|w| w == needle)
        .expect("SamplesPerPixel entry");
    b[pos + 8..pos + 10].copy_from_slice(&16_387u16.to_le_bytes());
    b
}

/// `brk_05`: the RAW IFD is tiled (strip tags renamed to the tile tags) with `TileWidth` and
/// `TileLength` = 300 000. The preview still opens; the develop is what dies.
pub fn gen_brk_05_raw_tile_bomb() -> Vec<u8> {
    let mut b = valid_dng_bytes();
    patch_entry(&mut b, (0x0116, 4), (0x0143, 4, 1), long(300_000), 0); // RowsPerStrip -> TileLength
    patch_entry(&mut b, (0xC61A, 4), (0x0142, 4, 1), long(300_000), 0); // BlackLevel -> TileWidth
    let strip_at = |b: &[u8], tag: u16| {
        let mut h = [0u8; 8];
        h[0..2].copy_from_slice(&tag.to_le_bytes());
        h[2..4].copy_from_slice(&4u16.to_le_bytes());
        h[4..8].copy_from_slice(&1u32.to_le_bytes());
        let p = b.windows(8).position(|w| w == h).unwrap();
        <[u8; 4]>::try_from(&b[p + 8..p + 12]).unwrap()
    };
    let (offs, counts) = (strip_at(&b, 0x0111), strip_at(&b, 0x0117));
    patch_entry(
        &mut b,
        (0x0111, 4),
        (0x0144, 4, 1),
        PatchValue::Inline(offs),
        0,
    ); // -> TileOffsets
    patch_entry(
        &mut b,
        (0x0117, 4),
        (0x0145, 4, 1),
        PatchValue::Inline(counts),
        0,
    ); // -> TileByteCounts
    b
}

/// `brk_15`: a Panasonic RW2 (`IIU\0`, "DMC-G1") 64x2 sensor whose borders (top 8, left 8, bottom
/// 200, right 8) lie outside it. Lucidra's own header checks refuse it before `rawler` decodes.
pub fn gen_brk_15_rw2_borders_outside_sensor() -> Vec<u8> {
    let (make, model) = (b"Panasonic\0", b"DMC-G1\0");
    let n = 12usize;
    let make_at = 8 + 2 + n * 12 + 4;
    let model_at = make_at + make.len();
    let data_at = (model_at + model.len() + 3) & !3;
    let ent = |tag: u16, ty: u16, cnt: u32, val: u32| -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&tag.to_le_bytes());
        v.extend_from_slice(&ty.to_le_bytes());
        v.extend_from_slice(&cnt.to_le_bytes());
        v.extend_from_slice(&val.to_le_bytes());
        v
    };
    let mut out = b"IIU\x00\x08\x00\x00\x00".to_vec();
    out.extend_from_slice(&(n as u16).to_le_bytes());
    for e in [
        ent(2, 3, 1, 64),
        ent(3, 3, 1, 2),
        ent(4, 3, 1, 8),
        ent(5, 3, 1, 8),
        ent(6, 3, 1, 200),
        ent(7, 3, 1, 8),
        ent(0x0a, 3, 1, 12),
        ent(0x11, 3, 1, 512),
        ent(0x12, 3, 1, 512),
        ent(0x10F, 2, make.len() as u32, make_at as u32),
        ent(0x110, 2, model.len() as u32, model_at as u32),
        ent(0x111, 4, 1, data_at as u32),
    ] {
        out.extend_from_slice(&e);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(make);
    out.extend_from_slice(model);
    out.resize(data_at, 0);
    out.extend_from_slice(&[0x55u8; 1024]);
    out
}

pub fn assert_valid_dng_opens(path: &Path) {
    let mut got_header = false;
    let mut got_meta = false;
    let mut got_screen = false;
    media::open(path, (1920, 1080), &Ticket::new(), |step| match step {
        Ok(Step::Header(h)) => {
            assert_eq!(h.format, Format::Raw);
            assert_eq!((h.width, h.height), (128, 96));
            got_header = true;
        }
        Ok(Step::Meta(m)) => {
            assert_eq!(m.camera.as_deref(), Some("Nikon Z8"));
            assert_eq!(m.lens.as_deref(), Some("NIKKOR Z 50mm f/1.8 S"));
            got_meta = true;
        }
        Ok(Step::Screen(px)) => {
            assert_eq!((px.width, px.height), (800, 600));
            got_screen = true;
        }
        Ok(_) => {}
        Err(e) => panic!("valid DNG failed: {e}"),
    });
    assert!(got_header && got_meta && got_screen);
}
