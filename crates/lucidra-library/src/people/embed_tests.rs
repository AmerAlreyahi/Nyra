// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn f16_roundtrip_handles_normal_subnormal_zero_and_specials() {
    let vals = [
        0.0f32, -0.0, 1.0, -1.0, 0.5, -0.25, 0.1234, -0.8765, 65504.0, 6.1035e-5, 1e-6, -1e-6,
    ];
    for v in vals {
        let bits = f32_to_f16_bits(v);
        let back = f16_bits_to_f32(bits);
        let tol = (v.abs() * 1e-3).max(1e-6);
        assert!((back - v).abs() <= tol, "v={v} back={back}");
    }
    assert!(f16_bits_to_f32(f32_to_f16_bits(f32::INFINITY)).is_infinite());
    assert!(f16_bits_to_f32(f32_to_f16_bits(f32::NAN)).is_nan());
    assert_eq!(f32_to_f16_bits(100_000.0), 0x7C00);
    assert_eq!(f32_to_f16_bits(-100_000.0), 0xFC00);
}

#[test]
fn encode_and_decode_f16_blob_is_256_bytes_and_unit_length() {
    let mut raw = [0.0f32; DIM];
    for (i, x) in raw.iter_mut().enumerate() {
        *x = ((i as f32) * 0.37).sin();
    }
    let blob = encode_f16_le(&raw);
    assert_eq!(blob.len(), 256);

    let decoded = decode_f16_le(&blob).unwrap();
    let norm: f32 = decoded.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-5, "norm={norm}");

    let expected = l2_normalize(&raw);
    let sim = dot_128(&decoded, &expected);
    assert!(sim > 0.9999, "sim={sim}");
    assert!(decode_f16_le(&blob[..255]).is_none());
}

#[test]
fn dot_128_and_dot_128_f16_agree_with_cosine_similarity() {
    let mut a = [0.0f32; DIM];
    let mut b = [0.0f32; DIM];
    for i in 0..DIM {
        a[i] = ((i as f32) * 0.13).cos();
        b[i] = ((i as f32) * 0.29 + 0.5).sin();
    }
    let a = l2_normalize(&a);
    let b_blob = encode_f16_le(&b);
    let b_words = decode_f16_words(&b_blob).unwrap();
    let b_dec = decode_f16_le(&b_blob).unwrap();

    let sim_cos = cosine_similarity(&a, &b_dec);
    let sim_dot = dot_128(&a, &b_dec);
    let sim_f16 = dot_128_f16(&a, &b_words);
    assert!((sim_cos - sim_dot).abs() < 1e-5);
    assert!((sim_cos - sim_f16).abs() < 1e-3);
}

#[test]
fn zero_and_non_finite_vectors_are_safe() {
    let zero = [0.0f32; DIM];
    assert_eq!(l2_normalize(&zero), zero);
    assert_eq!(cosine_similarity(&zero, &zero), 0.0);

    let mut bad = [0.0f32; DIM];
    bad[0] = f32::NAN;
    bad[1] = 1.0;
    let norm = l2_normalize(&bad);
    assert_eq!(norm[0], 0.0);
    assert!((norm[1] - 1.0).abs() < 1e-6);
}
