// SPDX-License-Identifier: GPL-3.0-or-later
//! 128-D SFace embedding helpers: L2-normalisation, IEEE-754 `f16` (256-byte LE) encoding/decoding,
//! and SIMD-friendly cosine similarity (`docs/specs/people.md`).

/// SFace embedding dimensionality.
pub const DIM: usize = 128;
/// Stored BLOB length in `faces.embedding`: `128 × f16` little-endian.
pub const BLOB_BYTES: usize = DIM * 2;

/// A 128-D face embedding in `f32`.
pub type Embedding = [f32; DIM];
/// A 128-D face embedding stored as IEEE-754 `f16` bit patterns.
pub type EmbeddingF16 = [u16; DIM];

/// L2-normalises `v`. Non-finite or near-zero vectors become `[0.0; 128]`.
pub fn l2_normalize(v: &Embedding) -> Embedding {
    let norm_sq: f64 = v
        .iter()
        .map(|&x| {
            let x = if x.is_finite() { f64::from(x) } else { 0.0 };
            x * x
        })
        .sum();
    if norm_sq <= 1e-24 {
        return [0.0; DIM];
    }
    let inv = (1.0 / norm_sq.sqrt()) as f32;
    let mut out = [0.0; DIM];
    for (dst, &src) in out.iter_mut().zip(v.iter()) {
        *dst = if src.is_finite() { src * inv } else { 0.0 };
    }
    out
}

/// 8-lane unrolled dot product of two 128-D `f32` vectors (for unit vectors, equals cosine similarity).
#[inline]
pub fn dot_128(a: &Embedding, b: &Embedding) -> f32 {
    let mut acc = [0.0f32; 8];
    for (ca, cb) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0.iter()) {
        for i in 0..8 {
            acc[i] += ca[i] * cb[i];
        }
    }
    (acc[0] + acc[1]) + (acc[2] + acc[3]) + (acc[4] + acc[5]) + (acc[6] + acc[7])
}

/// Cosine similarity between two arbitrary 128-D vectors (clamped to `[-1.0, 1.0]`).
pub fn cosine_similarity(a: &Embedding, b: &Embedding) -> f32 {
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let (x, y) = (f64::from(x), f64::from(y));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = (na * nb).sqrt();
    if denom <= 1e-24 {
        return 0.0;
    }
    (dot / denom).clamp(-1.0, 1.0) as f32
}

/// Encodes an IEEE-754 `f32` to `binary16` (`f16`) bits with round-to-nearest-even.
#[inline]
pub fn f32_to_f16_bits(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 0xFF {
        // Inf or NaN
        if mant == 0 {
            return sign | 0x7C00;
        }
        let payload = ((mant >> 13) as u16).max(1);
        return sign | 0x7C00 | payload;
    }

    let unbiased = exp - 127;
    if unbiased > 15 {
        // Overflow -> Inf
        return sign | 0x7C00;
    }
    if unbiased >= -14 {
        // Normal f16
        let h_exp = ((unbiased + 15) as u16) << 10;
        let round_bit = mant & 0x1000;
        let sticky = mant & 0x0FFF;
        let mut h_mant = (mant >> 13) as u16;
        if round_bit != 0 && (sticky != 0 || (h_mant & 1) != 0) {
            h_mant += 1;
        }
        return sign | (h_exp + h_mant);
    }
    if unbiased >= -25 {
        // Subnormal f16 (or rounds to normal min)
        let full_mant = mant | 0x0080_0000;
        let shift = (-14 - unbiased) as u32 + 13;
        let half = 1u32 << (shift - 1);
        let mask = (1u32 << shift) - 1;
        let rem = full_mant & mask;
        let mut h_mant = (full_mant >> shift) as u16;
        if rem > half || (rem == half && (h_mant & 1) != 0) {
            h_mant += 1;
        }
        return sign | h_mant;
    }
    sign
}

/// Decodes IEEE-754 `binary16` (`f16`) bits to `f32`.
#[inline]
pub fn f16_bits_to_f32(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = (h >> 10) & 0x1F;
    let mant = (h & 0x03FF) as u32;
    let bits = match exp {
        0 if mant == 0 => sign,
        0 => {
            let mut m = mant;
            let mut e = 127u32 - 15 + 1;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | (e << 23) | (m << 13)
        }
        0x1F => sign | 0x7F80_0000 | (mant << 13),
        _ => sign | (((exp as u32) + 112) << 23) | (mant << 13),
    };
    f32::from_bits(bits)
}

/// L2-normalises `v` and encodes it as 256 bytes (`128 × f16` little-endian).
pub fn encode_f16_le(v: &Embedding) -> [u8; BLOB_BYTES] {
    let norm = l2_normalize(v);
    let mut out = [0u8; BLOB_BYTES];
    for (chunk, &val) in out.as_chunks_mut::<2>().0.iter_mut().zip(norm.iter()) {
        let b = f32_to_f16_bits(val).to_le_bytes();
        *chunk = b;
    }
    out
}

/// Decodes a 256-byte `f16` LE blob into `EmbeddingF16` words (without allocating).
pub fn decode_f16_words(blob: &[u8]) -> Option<EmbeddingF16> {
    if blob.len() != BLOB_BYTES {
        return None;
    }
    let mut out = [0u16; DIM];
    for (dst, pair) in out.iter_mut().zip(blob.as_chunks::<2>().0.iter()) {
        *dst = u16::from_le_bytes(*pair);
    }
    Some(out)
}

/// Decodes a 256-byte `f16` LE blob to an L2-normalised `f32` embedding.
pub fn decode_f16_le(blob: &[u8]) -> Option<Embedding> {
    let words = decode_f16_words(blob)?;
    Some(decode_words_normalized(&words))
}

/// Decodes `[u16; 128]` `f16` words to an L2-normalised `f32` embedding.
#[inline]
pub fn decode_words_normalized(words: &EmbeddingF16) -> Embedding {
    let mut raw = [0.0f32; DIM];
    for (dst, &w) in raw.iter_mut().zip(words.iter()) {
        *dst = f16_bits_to_f32(w);
    }
    l2_normalize(&raw)
}

/// Direct `f16 -> f32` dot product between an `f32` unit query and stored `f16` words (saves 50%
/// RAM during 100k scans while decoding on the fly).
#[inline]
pub fn dot_128_f16(query: &Embedding, stored: &EmbeddingF16) -> f32 {
    let mut acc = [0.0f32; 8];
    for (cq, cs) in query
        .as_chunks::<8>()
        .0
        .iter()
        .zip(stored.as_chunks::<8>().0.iter())
    {
        for i in 0..8 {
            acc[i] += cq[i] * f16_bits_to_f32(cs[i]);
        }
    }
    (acc[0] + acc[1]) + (acc[2] + acc[3]) + (acc[4] + acc[5]) + (acc[6] + acc[7])
}

/// 4-query dot product against one `stored` vector (keeps `stored` in L1/registers across 4 queries).
#[inline]
pub fn dot_128_x4(q: [&Embedding; 4], stored: &Embedding) -> [f32; 4] {
    let mut a0 = [0.0f32; 8];
    let mut a1 = [0.0f32; 8];
    let mut a2 = [0.0f32; 8];
    let mut a3 = [0.0f32; 8];
    let q0 = q[0].as_chunks::<8>().0;
    let q1 = q[1].as_chunks::<8>().0;
    let q2 = q[2].as_chunks::<8>().0;
    let q3 = q[3].as_chunks::<8>().0;
    let st = stored.as_chunks::<8>().0;
    for b in 0..16 {
        let s = st[b];
        let c0 = q0[b];
        let c1 = q1[b];
        let c2 = q2[b];
        let c3 = q3[b];
        for i in 0..8 {
            let sv = s[i];
            a0[i] += c0[i] * sv;
            a1[i] += c1[i] * sv;
            a2[i] += c2[i] * sv;
            a3[i] += c3[i] * sv;
        }
    }
    let sum = |a: [f32; 8]| (a[0] + a[1]) + (a[2] + a[3]) + (a[4] + a[5]) + (a[6] + a[7]);
    [sum(a0), sum(a1), sum(a2), sum(a3)]
}

#[cfg(test)]
#[path = "embed_tests.rs"]
mod tests;
