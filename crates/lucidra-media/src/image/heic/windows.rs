// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC on Windows (AC-HC-2): WIC with the HEIF codec Microsoft's "HEIF Image Extensions" install
//! (HEVC comes from "HEVC Video Extensions" or the device's own). COM lives on the decode
//! thread only. Without the codec the card says which extension to get.
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapDecoder, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::Error;

use super::{Failure, Info, Missing};
use crate::image::decode::Rgba;
use crate::image::orient::Orientation;

/// WINCODEC_ERR_COMPONENTNOTFOUND and WINCODEC_ERR_UNKNOWNIMAGEFORMAT: no codec for the file.
const NO_CODEC: [i32; 2] = [0x8898_2F50_u32 as i32, 0x8898_2F07_u32 as i32];
/// WINCODEC_ERR_COMPONENTINITIALIZEFAILURE (the HEIF codec is registered but its HEVC part
/// cannot start: seen on the GitHub Windows runner, run 49219281753), MF_E_TOPO_CODEC_NOT_FOUND
/// and the component-not-found of the frame: the HEVC part is missing.
const NO_HEVC: [i32; 3] = [
    0x8898_2F8B_u32 as i32,
    0xC00D_5212_u32 as i32,
    0x8898_2F50_u32 as i32,
];

/// COM on this thread for as long as it lives.
struct Com(bool);

impl Com {
    fn init() -> Com {
        // SAFETY: plain flags; paired with CoUninitialize in Drop when it succeeded (a thread
        // already in another COM mode answers an error and is left alone).
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with the successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn code(e: &Error) -> i32 {
    e.code().0
}

pub fn decode(bytes: &[u8], info: Option<Info>, _max_side: u32) -> Result<Rgba, Failure> {
    let _com = Com::init();
    let words = |e: Error| Failure::Damaged(e.message());
    // SAFETY: COM calls on a live factory; `bytes` outlives the stream (it reads them in place)
    // and the pixel buffer is exactly `stride * height` bytes.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(words)?;
        let stream = factory.CreateStream().map_err(words)?;
        stream.InitializeFromMemory(bytes).map_err(words)?;
        let decoder: IWICBitmapDecoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|e| match code(&e) {
                c if c == NO_HEVC[0] => Failure::Missing(Missing::Hevc),
                c if NO_CODEC.contains(&c) => Failure::Missing(Missing::Codec),
                _ => words(e),
            })?;
        let after_open = |e: Error| match NO_HEVC.contains(&code(&e)) {
            true => Failure::Missing(Missing::Hevc),
            false => words(e),
        };
        let frame = decoder.GetFrame(0).map_err(after_open)?;
        let (mut fw, mut fh) = (0u32, 0u32);
        frame.GetSize(&mut fw, &mut fh).map_err(words)?;
        super::check_size(fw, fh, info)?;
        let convert = factory.CreateFormatConverter().map_err(words)?;
        convert
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(after_open)?;
        let (mut w, mut h) = (0u32, 0u32);
        convert.GetSize(&mut w, &mut h).map_err(words)?;
        let len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|p| p.checked_mul(4))
            .filter(|&l| l > 0)
            .ok_or_else(|| Failure::Damaged("no pixels".into()))?;
        let mut pixels = vec![0u8; len];
        convert
            .CopyPixels(std::ptr::null(), w * 4, &mut pixels)
            .map_err(after_open)?;
        let rgba = Rgba {
            width: w,
            height: h,
            pixels,
        };
        Ok(turn(rgba, info))
    }
}

/// The turn `irot` asks for, when the codec returned the stored pixels (the decoded size is the
/// size before the turn) instead of turning them.
// ponytail: WIC's HEIF codec is not confirmed to turn by itself; a quarter turn is recognised by
// the size and a 180° or a mirror is left as decoded. Check on a real Windows machine.
fn turn(rgba: Rgba, info: Option<Info>) -> Rgba {
    let Some(i) = info.filter(|i| i.unturned != (i.width, i.height)) else {
        return rgba;
    };
    if (rgba.width, rgba.height) != i.unturned {
        return rgba;
    }
    let (pixels, width, height) =
        Orientation::new(u32::from(i.exif_orientation)).apply(rgba.pixels, rgba.width, rgba.height);
    Rgba {
        width,
        height,
        pixels,
    }
}
