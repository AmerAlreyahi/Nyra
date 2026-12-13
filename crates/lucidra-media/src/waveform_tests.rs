// SPDX-License-Identifier: GPL-3.0-or-later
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
