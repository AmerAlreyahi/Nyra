//! Spike B — image decode bench (PLAN.md §8 Phase 0 task 5).
//!
//! Throwaway code. Measures, per (decoder, file): decode time to RGBA8, peak RSS and peak Rust
//! heap. Each measurement runs in a fresh child process so peak RSS is not polluted by earlier
//! runs.
//!
//!   imgbench run <dir> [--iters N] [--json out.json] [--screen 2560x1440]
//!   imgbench one <decoder> <file> [--iters N] [--screen WxH]
//!   imgbench list
//!
//! Decoders: image, zune-jpeg, jpeg-decoder, jxl-oxide, resvg, libheif (feature `heif`),
//! rawler / rawler-preview (feature `raw`), and the open-to-preview paths for JPEG:
//! preview-full, preview-dct, preview-dct8, preview-exif-thumb.

mod mem;

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[global_allocator]
static ALLOC: mem::Counting = mem::Counting;

/// A decoded image: RGBA8, tightly packed.
struct Rgba {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Screen {
    w: u32,
    h: u32,
}

fn decoders_for(ext: &str) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    match ext {
        "jpg" | "jpeg" => {
            v.extend(["image", "zune-jpeg", "jpeg-decoder"]);
            if cfg!(feature = "turbo") {
                v.push("turbojpeg");
            }
        }
        "png" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "qoi" | "ico" | "apng" => v.push("image"),
        "jxl" => v.push("jxl-oxide"),
        "svg" => v.push("resvg"),
        "avif" => {
            if cfg!(feature = "avif-native") {
                v.push("image");
            }
            if cfg!(feature = "heif") {
                v.push("libheif");
            }
        }
        "heic" | "heif" => {
            if cfg!(feature = "heif") {
                v.push("libheif");
            }
        }
        "cr2" | "cr3" | "arw" | "nef" | "dng" | "orf" | "raf" | "rw2" | "pef" => {
            if cfg!(feature = "raw") {
                v.extend(["rawler-preview", "rawler"]);
            }
        }
        _ => {}
    }
    v
}

fn preview_decoders() -> Vec<&'static str> {
    let mut v = vec![
        "preview-exif-thumb",
        "preview-dct8",
        "preview-dct",
        "preview-full",
    ];
    if cfg!(feature = "turbo") {
        v.extend([
            "preview-turbo-dct8",
            "preview-turbo-dct",
            "preview-turbo-full",
        ]);
    }
    v
}

fn decode(decoder: &str, bytes: &[u8], path: &Path, screen: Screen) -> Result<Rgba, String> {
    match decoder {
        "image" => {
            let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
            let rgba = img.into_rgba8();
            Ok(Rgba {
                w: rgba.width(),
                h: rgba.height(),
                px: rgba.into_raw(),
            })
        }
        "zune-jpeg" => zune_full(bytes),
        "jpeg-decoder" => jpeg_decoder_scaled(bytes, u16::MAX, u16::MAX),
        "jxl-oxide" => {
            let image = jxl_oxide::JxlImage::builder()
                .read(Cursor::new(bytes))
                .map_err(|e| e.to_string())?;
            let render = image.render_frame(0).map_err(|e| e.to_string())?;
            let mut stream = render.stream();
            let (w, h, ch) = (stream.width(), stream.height(), stream.channels() as usize);
            let mut buf = vec![0u8; w as usize * h as usize * ch];
            stream.write_to_buffer(&mut buf);
            Ok(Rgba {
                w,
                h,
                px: expand_to_rgba(buf, ch),
            })
        }
        "resvg" => {
            let mut opt = resvg::usvg::Options::default();
            opt.fontdb_mut().load_system_fonts();
            let tree = resvg::usvg::Tree::from_data(bytes, &opt).map_err(|e| e.to_string())?;
            // Render to fit the screen (what the viewer shows), not the intrinsic size.
            let s = tree.size();
            let k = (screen.w as f32 / s.width()).min(screen.h as f32 / s.height());
            let (w, h) = (
                (s.width() * k).round() as u32,
                (s.height() * k).round() as u32,
            );
            let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("pixmap")?;
            resvg::render(
                &tree,
                resvg::tiny_skia::Transform::from_scale(k, k),
                &mut pixmap.as_mut(),
            );
            Ok(Rgba {
                w,
                h,
                px: pixmap.take(),
            })
        }
        #[cfg(feature = "heif")]
        "libheif" => heif::decode(bytes),
        #[cfg(feature = "turbo")]
        "turbojpeg" => turbo::decode(bytes, None),
        #[cfg(feature = "turbo")]
        "preview-turbo-full" => Ok(fit(&turbo::decode(bytes, None)?, screen)),
        #[cfg(feature = "turbo")]
        "preview-turbo-dct" => Ok(fit(&turbo::decode(bytes, Some(screen))?, screen)),
        #[cfg(feature = "turbo")]
        "preview-turbo-dct8" => turbo::decode(bytes, Some(Screen { w: 1, h: 1 })),
        #[cfg(feature = "raw")]
        "rawler" | "rawler-preview" => raw::decode(path, decoder == "rawler-preview"),
        // ---- open-to-preview paths (JPEG). All end in an RGBA buffer that fits `screen`.
        "preview-full" => {
            let full = zune_full(bytes)?;
            Ok(fit(&full, screen))
        }
        "preview-dct" => {
            // Smallest DCT scale (1/1, 1/2, 1/4, 1/8) whose output still covers the screen fit box,
            // then a cheap resize down to the exact fit size.
            let (iw, ih) = jpeg_dims(bytes)?;
            let k = (screen.w as f32 / iw as f32)
                .min(screen.h as f32 / ih as f32)
                .min(1.0);
            let (tw, th) = ((iw as f32 * k).ceil() as u16, (ih as f32 * k).ceil() as u16);
            let scaled = jpeg_decoder_scaled(bytes, tw, th)?;
            Ok(fit(&scaled, screen))
        }
        "preview-dct8" => jpeg_decoder_scaled(bytes, 1, 1), // 1/8 scale: fastest "something visible"
        "preview-exif-thumb" => {
            let exif = exif::Reader::new()
                .read_from_container(&mut Cursor::new(bytes))
                .map_err(|e| e.to_string())?;
            let off = exif
                .get_field(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL)
                .and_then(|f| f.value.get_uint(0))
                .ok_or("no EXIF thumbnail")? as usize;
            let len = exif
                .get_field(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL)
                .and_then(|f| f.value.get_uint(0))
                .ok_or("no EXIF thumbnail length")? as usize;
            let tiff = exif.buf();
            let thumb = tiff.get(off..off + len).ok_or("thumbnail out of range")?;
            zune_full(thumb)
        }
        _ => {
            let _ = path;
            Err(format!("unknown or disabled decoder {decoder}"))
        }
    }
}

fn zune_full(bytes: &[u8]) -> Result<Rgba, String> {
    use zune_core::bytestream::ZCursor;
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGBA)
        .set_max_width(1 << 16)
        .set_max_height(1 << 16);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    let px = d.decode().map_err(|e| format!("{e:?}"))?;
    let info = d.info().ok_or("no info")?;
    Ok(Rgba {
        w: info.width as u32,
        h: info.height as u32,
        px,
    })
}

fn jpeg_dims(bytes: &[u8]) -> Result<(u32, u32), String> {
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    d.read_info().map_err(|e| e.to_string())?;
    let i = d.info().ok_or("no info")?;
    Ok((i.width as u32, i.height as u32))
}

/// jpeg-decoder with reduced IDCT: output is the smallest of 1/8, 1/4, 1/2, 1/1 that is >= the
/// requested size.
fn jpeg_decoder_scaled(bytes: &[u8], rw: u16, rh: u16) -> Result<Rgba, String> {
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    let (w, h) = d.scale(rw, rh).map_err(|e| e.to_string())?;
    let px = d.decode().map_err(|e| e.to_string())?;
    let fmt = d.info().ok_or("no info")?.pixel_format;
    let ch = match fmt {
        jpeg_decoder::PixelFormat::L8 => 1,
        jpeg_decoder::PixelFormat::RGB24 => 3,
        jpeg_decoder::PixelFormat::CMYK32 => return Err("CMYK not handled in spike".into()),
        jpeg_decoder::PixelFormat::L16 => return Err("L16 not handled in spike".into()),
    };
    Ok(Rgba {
        w: w as u32,
        h: h as u32,
        px: expand_to_rgba(px, ch),
    })
}

fn expand_to_rgba(buf: Vec<u8>, ch: usize) -> Vec<u8> {
    match ch {
        4 => buf,
        3 => {
            let mut out = Vec::with_capacity(buf.len() / 3 * 4);
            for p in buf.as_chunks::<3>().0 {
                out.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
            out
        }
        1 => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        2 => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        _ => buf,
    }
}

/// Resize to fit inside the screen box (keeps aspect; never upscales). SIMD + rayon.
fn fit(src: &Rgba, screen: Screen) -> Rgba {
    use fast_image_resize as fr;
    let k = (screen.w as f64 / src.w as f64)
        .min(screen.h as f64 / src.h as f64)
        .min(1.0);
    let (w, h) = (
        ((src.w as f64 * k).round() as u32).max(1),
        ((src.h as f64 * k).round() as u32).max(1),
    );
    if (w, h) == (src.w, src.h) {
        return Rgba {
            w,
            h,
            px: src.px.clone(),
        };
    }
    let s = fr::images::ImageRef::new(src.w, src.h, &src.px, fr::PixelType::U8x4).expect("src");
    let mut d = fr::images::Image::new(w, h, fr::PixelType::U8x4);
    // Bilinear convolution is plenty for a transient preview; the full image replaces it.
    let opts = fr::ResizeOptions::new()
        .resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Bilinear))
        .use_alpha(false);
    fr::Resizer::new()
        .resize(&s, &mut d, &opts)
        .expect("resize");
    Rgba {
        w,
        h,
        px: d.into_vec(),
    }
}

#[cfg(feature = "heif")]
mod heif {
    use super::Rgba;
    use libheif_rs::{ColorSpace, HeifContext, LibHeif, RgbChroma};
    pub fn decode(bytes: &[u8]) -> Result<Rgba, String> {
        let lib = LibHeif::new();
        let ctx = HeifContext::read_from_bytes(bytes).map_err(|e| e.to_string())?;
        let handle = ctx.primary_image_handle().map_err(|e| e.to_string())?;
        let img = lib
            .decode(&handle, ColorSpace::Rgb(RgbChroma::Rgba), None)
            .map_err(|e| e.to_string())?;
        let planes = img.planes();
        let p = planes.interleaved.ok_or("no interleaved plane")?;
        let row = p.width as usize * 4;
        let mut px = Vec::with_capacity(row * p.height as usize);
        for y in 0..p.height as usize {
            px.extend_from_slice(&p.data[y * p.stride..y * p.stride + row]);
        }
        Ok(Rgba {
            w: p.width,
            h: p.height,
            px,
        })
    }
}

#[cfg(feature = "turbo")]
mod turbo {
    use super::{Rgba, Screen};
    use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor};
    /// `cover`: pick the smallest DCT scale (1/8..1/1) whose output still covers the fit box.
    pub fn decode(bytes: &[u8], cover: Option<Screen>) -> Result<Rgba, String> {
        let mut d = Decompressor::new().map_err(|e| e.to_string())?;
        let header = d.read_header(bytes).map_err(|e| e.to_string())?;
        let mut factor = ScalingFactor::ONE;
        if let Some(s) = cover {
            let k = (s.w as f64 / header.width as f64).min(s.h as f64 / header.height as f64);
            for f in [
                ScalingFactor::ONE_EIGHTH,
                ScalingFactor::ONE_QUARTER,
                ScalingFactor::ONE_HALF,
            ] {
                let sw = f.scale(header.width) as f64;
                if sw >= (header.width as f64 * k).ceil() {
                    factor = f;
                    break;
                }
            }
        }
        d.set_scaling_factor(factor).map_err(|e| e.to_string())?;
        let h = header.scaled(factor);
        let mut px = vec![0u8; h.width * h.height * 4];
        let img = Image {
            pixels: &mut px[..],
            width: h.width,
            pitch: h.width * 4,
            height: h.height,
            format: PixelFormat::RGBA,
        };
        d.decompress(bytes, img).map_err(|e| e.to_string())?;
        Ok(Rgba {
            w: h.width as u32,
            h: h.height as u32,
            px,
        })
    }
}

#[cfg(feature = "raw")]
mod raw {
    use super::Rgba;
    use rawler::decoders::RawDecodeParams;
    use rawler::rawsource::RawSource;
    use std::path::Path;
    pub fn decode(path: &Path, preview: bool) -> Result<Rgba, String> {
        let src = RawSource::new(path).map_err(|e| e.to_string())?;
        let dec = rawler::get_decoder(&src).map_err(|e| e.to_string())?;
        let params = RawDecodeParams::default();
        let img = if preview {
            dec.preview_image(&src, &params)
                .map_err(|e| e.to_string())?
                .or(dec
                    .thumbnail_image(&src, &params)
                    .map_err(|e| e.to_string())?)
                .ok_or("no embedded preview")?
        } else {
            let raw = dec
                .raw_image(&src, &params, false)
                .map_err(|e| e.to_string())?;
            let dev = rawler::imgop::develop::RawDevelop::default();
            dev.develop_intermediate(&raw)
                .map_err(|e| e.to_string())?
                .to_dynamic_image()
                .ok_or("develop failed")?
        };
        let rgba = img.into_rgba8();
        Ok(Rgba {
            w: rgba.width(),
            h: rgba.height(),
            px: rgba.into_raw(),
        })
    }
}

// ------------------------------------------------------------------------------------------------

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn parse_screen(args: &[String]) -> Screen {
    let s = arg_value(args, "--screen").unwrap_or_else(|| "2560x1440".into());
    let (w, h) = s.split_once('x').expect("--screen WxH");
    Screen {
        w: w.parse().expect("w"),
        h: h.parse().expect("h"),
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Child-process measurement of one (decoder, file). Prints one JSON object.
fn one(decoder: &str, file: &Path, iters: usize, screen: Screen) -> i32 {
    let rss_base = mem::current_rss_bytes();
    let t = Instant::now();
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({"decoder": decoder, "file": file, "error": e.to_string()})
            );
            return 1;
        }
    };
    let read_ms = ms(t.elapsed());
    mem::reset_heap_peak();
    let mut times = Vec::new();
    let mut first: Option<(u32, u32)> = None;
    let budget = Instant::now();
    let mut err = None;
    for i in 0..iters.max(1) {
        let t = Instant::now();
        match decode(decoder, &bytes, file, screen) {
            Ok(img) => {
                times.push(ms(t.elapsed()));
                assert_eq!(
                    img.px.len(),
                    img.w as usize * img.h as usize * 4,
                    "RGBA buffer size"
                );
                first.get_or_insert((img.w, img.h));
                drop(img);
            }
            Err(e) => {
                err = Some(e);
                break;
            }
        }
        // Keep big files bounded: stop after ~4 s once we have 3 samples.
        if i >= 2 && budget.elapsed() > Duration::from_secs(4) {
            break;
        }
    }
    let rss_peak = mem::peak_rss_bytes();
    let heap_peak = mem::heap_peak_bytes();
    let file_bytes = bytes.len();
    drop(bytes);
    let mb = |b: u64| (b as f64 / 1048576.0 * 10.0).round() / 10.0;
    let out = if let Some(e) = err {
        serde_json::json!({"decoder": decoder, "file": file, "error": e})
    } else {
        let (w, h) = first.unwrap();
        let min = times.iter().cloned().fold(f64::MAX, f64::min);
        let med = median(&mut times.clone());
        serde_json::json!({
            "decoder": decoder,
            "file": file,
            "file_mb": mb(file_bytes as u64),
            "out_w": w, "out_h": h,
            "iters": times.len(),
            "read_ms": (read_ms * 100.0).round() / 100.0,
            "decode_ms_min": (min * 100.0).round() / 100.0,
            "decode_ms_median": (med * 100.0).round() / 100.0,
            "open_ms_first": ((read_ms + times[0]) * 100.0).round() / 100.0,
            "rss_base_mb": mb(rss_base),
            "rss_peak_mb": mb(rss_peak),
            "heap_peak_mb": mb(heap_peak),
            "threads_available": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        })
    };
    println!("{out}");
    // Lines for scripts/perf/run.sh ("PERF key=value"), first iteration = what a user waits for.
    if let Some(d) = out.get("open_ms_first").and_then(|v| v.as_f64()) {
        println!("PERF open_ms={d:.2}");
        println!("PERF read_ms={read_ms:.2}");
    }
    0
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn run(dir: &Path, iters: usize, json_out: Option<String>, screen: Screen) -> i32 {
    let exe = std::env::current_exe().expect("exe");
    let mut files = Vec::new();
    walk(dir, &mut files);
    // Skip robustness fixtures and the per-orientation copies (identical cost).
    files.retain(|p| {
        let s = p.to_string_lossy();
        !s.contains("/edge/") && !s.contains("\\edge\\") && !s.contains("orientation")
    });
    let mut jobs: Vec<(String, PathBuf)> = Vec::new();
    for f in &files {
        let ext = ext_of(f);
        for d in decoders_for(&ext) {
            jobs.push((d.to_string(), f.clone()));
        }
        if (ext == "jpg" || ext == "jpeg")
            && f.metadata().map(|m| m.len() > 2_000_000).unwrap_or(false)
        {
            for d in preview_decoders() {
                jobs.push((d.to_string(), f.clone()));
            }
        }
    }
    let mut results = Vec::new();
    for (d, f) in jobs {
        let out = Command::new(&exe)
            .args([
                "one",
                &d,
                &f.to_string_lossy(),
                "--iters",
                &iters.to_string(),
            ])
            .args(["--screen", &format!("{}x{}", screen.w, screen.h)])
            .output()
            .expect("spawn child");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout.lines().find(|l| l.starts_with('{')).unwrap_or("");
        let v: serde_json::Value = match serde_json::from_str(line.trim()) {
            Ok(v) => v,
            Err(_) => serde_json::json!({
                "decoder": d, "file": f,
                "error": format!("child failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or(""))
            }),
        };
        let name = f
            .strip_prefix(dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .to_string();
        if let Some(e) = v.get("error") {
            eprintln!("{:<22} {:<34} ERROR {}", d, name, e);
        } else {
            eprintln!(
                "{:<22} {:<34} {:>5}x{:<5} decode {:>8.2} ms (min {:>8.2})  open {:>8.2} ms  peakRSS {:>7.1} MB  heap {:>7.1} MB",
                d,
                name,
                v["out_w"],
                v["out_h"],
                v["decode_ms_median"].as_f64().unwrap_or(0.0),
                v["decode_ms_min"].as_f64().unwrap_or(0.0),
                v["open_ms_first"].as_f64().unwrap_or(0.0),
                v["rss_peak_mb"].as_f64().unwrap_or(0.0),
                v["heap_peak_mb"].as_f64().unwrap_or(0.0),
            );
        }
        results.push(v);
    }
    let doc = serde_json::json!({
        "tool": "spike-images imgbench",
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "threads_available": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        "screen": format!("{}x{}", screen.w, screen.h),
        "features": {
            "heif": cfg!(feature = "heif"), "raw": cfg!(feature = "raw"), "avif-native": cfg!(feature = "avif-native")
        },
        "results": results,
    });
    if let Some(p) = json_out {
        std::fs::write(&p, serde_json::to_string_pretty(&doc).unwrap()).expect("write json");
        eprintln!("wrote {p}");
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let iters = arg_value(&args, "--iters")
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let screen = parse_screen(&args);
    let code = match args.get(1).map(String::as_str) {
        Some("one") if args.len() >= 4 => one(&args[2], Path::new(&args[3]), iters, screen),
        Some("run") if args.len() >= 3 => run(
            Path::new(&args[2]),
            iters,
            arg_value(&args, "--json"),
            screen,
        ),
        Some("list") => {
            for e in [
                "jpg", "png", "webp", "gif", "avif", "jxl", "heic", "svg", "cr3",
            ] {
                println!("{e}: {:?}", decoders_for(e));
            }
            println!("jpeg > 2 MB also: {:?}", preview_decoders());
            0
        }
        _ => {
            eprintln!("usage: imgbench run <dir> [--iters N] [--json out.json] [--screen WxH]");
            eprintln!("       imgbench one <decoder> <file> [--iters N] [--screen WxH]");
            eprintln!("       imgbench list");
            2
        }
    };
    std::process::exit(code);
}
