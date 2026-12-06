// SPDX-License-Identifier: GPL-3.0-or-later
//! Waveform peaks for Now playing (`design/canvas/NowPlaying.dc.html`: 84 bars over the track):
//! the file decoded once with symphonia (pure Rust) and reduced to one loudness value per bar.
//! Blocking and CPU-bound: call from a worker thread; `cancel` stops it between packets (the
//! track changed).
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The bars the design draws.
pub const BARS: usize = 84;
/// Samples (per channel) reduced to one level before the bars are made.
const BLOCK: usize = 1024;

/// `bars` levels (0–255, the loudest bar 255) of the file at `path`, or `None` when it cannot
/// be decoded here (Opus, a broken file) or `cancel` was set.
pub fn peaks(path: &Path, bars: usize, cancel: &AtomicBool) -> Option<Vec<u8>> {
    if bars == 0 || !path.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let mut format = probed.format;
    let track = (format.tracks().iter()).find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;
    // one RMS level per BLOCK frames (a 4-minute track: ~10k floats)
    let mut levels: Vec<f32> = Vec::with_capacity(16 * 1024);
    let (mut sum, mut count) = (0f32, 0usize);
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => break, // end of stream (or a stream error: keep what was read)
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_)) => continue, // a damaged packet: skip it
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let frames = decoded.capacity() as u64;
        let buf = match &mut buffer {
            Some(b) if b.capacity() as u64 >= frames * channels as u64 => b,
            _ => buffer.insert(SampleBuffer::new(frames, spec)),
        };
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks(channels) {
            // the loudest channel of the frame
            let v = frame.iter().fold(0f32, |m, s| m.max(s.abs()));
            sum += v * v;
            count += 1;
            if count == BLOCK {
                levels.push((sum / BLOCK as f32).sqrt());
                (sum, count) = (0.0, 0);
            }
        }
    }
    if count > 0 {
        levels.push((sum / count as f32).sqrt());
    }
    if levels.is_empty() {
        return None;
    }
    Some(reduce(&levels, bars))
}

/// `levels` in `bars` equal slices, each its loudest level, scaled so the loudest bar is 255.
pub fn reduce(levels: &[f32], bars: usize) -> Vec<u8> {
    let n = levels.len();
    let raw: Vec<f32> = (0..bars)
        .map(|b| {
            let from = b * n / bars;
            let to = ((b + 1) * n / bars).max(from + 1).min(n);
            levels[from.min(n - 1)..to]
                .iter()
                .fold(0f32, |m, v| m.max(*v))
        })
        .collect();
    let top = raw.iter().fold(0f32, |m, v| m.max(*v));
    if top <= f32::EPSILON {
        return vec![0; bars];
    }
    raw.iter()
        .map(|v| ((v / top) * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit mono WAV: one second of silence, then one second of a loud tone.
    fn wav(path: &Path) {
        let rate = 22_050u32;
        let n = rate * 2;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let v = match i < rate {
                true => 0.0,
                false => (i as f32 * 0.05).sin() * 20_000.0,
            };
            b.extend_from_slice(&(v as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn ac_audio_6_the_waveform_follows_the_loudness() {
        let dir = std::env::temp_dir().join(format!("lucidra-wave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("half.wav");
        wav(&f);
        let p = peaks(&f, BARS, &AtomicBool::new(false)).expect("decodes");
        assert_eq!(p.len(), BARS);
        assert!(p[..BARS / 2 - 2].iter().all(|&v| v < 10), "silence: {p:?}");
        assert!(p[BARS / 2 + 2..].iter().all(|&v| v > 200), "loud: {p:?}");
        // cancelled: nothing; not audio: nothing
        assert_eq!(peaks(&f, BARS, &AtomicBool::new(true)), None);
        std::fs::write(dir.join("junk.mp3"), b"not audio").unwrap();
        assert_eq!(
            peaks(&dir.join("junk.mp3"), BARS, &AtomicBool::new(false)),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ac_audio_6_reduce_spreads_levels_over_the_bars() {
        assert_eq!(reduce(&[0.0, 0.5, 1.0], 3), [0, 128, 255]);
        assert_eq!(
            reduce(&[1.0], 4),
            [255, 255, 255, 255],
            "fewer levels than bars"
        );
        assert_eq!(reduce(&[0.0; 10], 2), [0, 0]);
    }
}
