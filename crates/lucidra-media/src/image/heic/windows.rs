// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC on Windows (AC-HC-2): WIC with the HEIF codec Microsoft's "HEIF Image Extensions" install
//! (HEVC comes from "HEVC Video Extensions" or the device's own). COM lives on the decode
//! thread only. Without the codec the card says which extension to get.
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_MetadataFormatHeif, GUID_WICPixelFormat32bppRGBA,
    IWICBitmapDecoder, IWICBitmapFrameDecode, IWICBitmapSource, IWICColorContext,
    IWICImagingFactory, IWICMetadataBlockReader, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeCustom, WICColorContextProfile, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{Error, Interface};

use super::{Failure, Info, Missing, WithProfile};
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

// ponytail: WIC decodes the whole image and the caller halves it (`IWICBitmapSourceTransform`
// with a scaled size would let the codec do it); the frame's own thumbnail is the first frame.
pub fn decode(bytes: &[u8], info: Option<Info>, _max_side: u32) -> Result<WithProfile, Failure> {
    make(bytes, info, false)
}

/// The frame's own thumbnail (`IWICBitmapFrameDecode::GetThumbnail`), when the codec has one.
pub fn thumbnail(bytes: &[u8], info: Info) -> Result<Option<WithProfile>, Failure> {
    if info.thumb.is_none() {
        return Ok(None);
    }
    make(bytes, Some(info), true).map(Some)
}

fn make(bytes: &[u8], info: Option<Info>, thumbnail: bool) -> Result<WithProfile, Failure> {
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
        // (the frame's own size first, whichever source is read)
        super::check_size(fw, fh, info)?;
        let orientation = heif_orientation(&frame);
        let source: IWICBitmapSource = match thumbnail {
            true => frame.GetThumbnail().map_err(words)?,
            false => frame.cast().map_err(words)?,
        };
        if thumbnail {
            let (mut tw, mut th) = (0u32, 0u32);
            source.GetSize(&mut tw, &mut th).map_err(words)?;
            if let Some(t) = info.and_then(|i| i.thumb) {
                super::check_thumb_size(tw, th, t)?;
            }
        }
        let convert = factory.CreateFormatConverter().map_err(words)?;
        convert
            .Initialize(
                &source,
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
        // (the format converter does no colour management: the profile is the caller's to apply)
        Ok((
            turn(rgba, info, orientation, thumbnail),
            icc_profile(&frame),
        ))
    }
}

/// The frame's embedded ICC profile (`IWICColorContext` of type profile), at most
/// `colour::profile::MAX_BYTES`; EXIF colour-space contexts are ignored.
// ponytail: unverified on a machine with the HEVC extension (the runner has none).
fn icc_profile(frame: &IWICBitmapFrameDecode) -> Option<Vec<u8>> {
    // SAFETY: COM calls on live interfaces; the buffer is as long as the context said.
    unsafe {
        let mut count = 0u32;
        frame.GetColorContexts(&mut [], &mut count).ok()?;
        if count == 0 || count > 8 {
            return None;
        }
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let contexts: Vec<IWICColorContext> = (0..count)
            .map(|_| factory.CreateColorContext().ok())
            .collect::<Option<_>>()?;
        let mut slots: Vec<Option<IWICColorContext>> = contexts.into_iter().map(Some).collect();
        let mut got = 0u32;
        frame.GetColorContexts(&mut slots, &mut got).ok()?;
        for context in slots.iter().flatten() {
            if context.GetType().ok()? != WICColorContextProfile {
                continue;
            }
            let mut n = 0u32;
            context.GetProfileBytes(&mut [], &mut n).ok()?;
            if n == 0 || n as usize > crate::colour::profile::MAX_BYTES {
                continue;
            }
            let mut buf = vec![0u8; n as usize];
            context.GetProfileBytes(&mut buf, &mut n).ok()?;
            return Some(buf);
        }
        None
    }
}

/// `WICHeifOrientation` (property 1 of the HEIF metadata format, a `VT_UI2` with the numbering
/// of `System.Photo.Orientation`: the EXIF 1-8) from the frame's metadata blocks, when the codec
/// gives it. Found by the format's GUID, never by a query string.
fn heif_orientation(frame: &IWICBitmapFrameDecode) -> Option<u32> {
    // SAFETY: COM calls on live interfaces; the PROPVARIANTs are owned here and read as u16.
    unsafe {
        let blocks: IWICMetadataBlockReader = frame.cast().ok()?;
        for i in 0..blocks.GetCount().ok()? {
            let reader = blocks.GetReaderByIndex(i).ok()?;
            if reader.GetMetadataFormat().ok()? != GUID_MetadataFormatHeif {
                continue;
            }
            let id = PROPVARIANT::from(1u16);
            let mut value = PROPVARIANT::default();
            reader.GetValue(std::ptr::null(), &id, &mut value).ok()?;
            return u16::try_from(&value).ok().map(u32::from);
        }
    }
    None
}

/// The turn the container asks for, when the codec returned the stored pixels instead of turning
/// them. The orientation is WIC's own (`heif_orientation`, EXIF numbering: quarter turns, 180° and
/// mirrors), else `irot` from the container (no mirror). A quarter turn the codec already made is
/// told by the size (the decoded size is the shown one) and left alone.
// ponytail: unverified on a machine with the HEVC extension (the CI runner has none; the thumbnail's
// `irot` fallback too): whether WIC
// turns by itself is inferred from the size, so a 180° or a mirror it already applied would be
// applied twice. Check with a real iPhone photo and the rotated fixtures on Windows.
fn turn(rgba: Rgba, info: Option<Info>, wic: Option<u32>, thumbnail: bool) -> Rgba {
    let orientation =
        Orientation::new(wic.unwrap_or_else(|| info.map_or(1, |i| u32::from(i.exif_orientation))));
    if orientation.tag() == 1 {
        return rgba;
    }
    // (a thumbnail's size says nothing of the image's turn, so the shortcut is for the image only;
    // the thumbnail the container names turns like the image, so `irot` is its fallback too)
    if let Some(i) = info.filter(|_| !thumbnail)
        && orientation.swaps()
        && (rgba.width, rgba.height) == (i.width, i.height)
        && i.width != i.height
    {
        return rgba;
    }
    let (pixels, width, height) = orientation.apply(rgba.pixels, rgba.width, rgba.height);
    Rgba {
        width,
        height,
        pixels,
    }
}
