// SPDX-License-Identifier: GPL-3.0-or-later
use super::wire::*;

#[test]
fn a_frame_round_trips_and_a_clean_end_is_none() {
    let mut buf = Vec::new();
    write_frame(&mut buf, b"hello").unwrap();
    let mut r = &buf[..];
    assert_eq!(
        read_frame(&mut r, 64).unwrap().as_deref(),
        Some(&b"hello"[..])
    );
    assert_eq!(read_frame(&mut r, 64).unwrap(), None);
}

#[test]
fn an_oversized_or_cut_frame_is_an_error_not_a_huge_allocation() {
    let mut buf = Vec::new();
    write_frame(&mut buf, &[7u8; 100]).unwrap();
    assert!(read_frame(&mut &buf[..], 99).is_err(), "over the limit");
    assert!(read_frame(&mut &buf[..50], 1000).is_err(), "cut short");
    let huge = u32::MAX.to_le_bytes();
    assert!(
        read_frame(&mut &huge[..], 1 << 20).is_err(),
        "a lying length"
    );
}

#[test]
fn cancel_part_and_unstoppable_frames_are_told_apart() {
    assert_eq!(cancel_target(&cancel_frame(42)), Some(42));
    assert_eq!(cancel_target(&part_frame(42, b"x")), None);
    assert_eq!(part_of(&part_frame(7, b"jpeg"), 7), Some(&b"jpeg"[..]));
    assert_eq!(
        part_of(&part_frame(7, b"jpeg"), 8),
        None,
        "another request's part"
    );
    assert_eq!(part_of(&unstoppable_frame(7), 7), None);
    assert_eq!(cancel_target(&unstoppable_frame(7)), None);
}

#[test]
fn the_decoder_refuses_what_is_not_there() {
    let mut e = Encoder::new();
    e.u32(9);
    e.bytes(b"ab");
    let mut d = Decoder::new(&e.buf);
    assert_eq!(d.u32(), Some(9));
    assert_eq!(d.bytes(), Some(&b"ab"[..]));
    assert_eq!(d.u8(), None);
    // a length that points past the end
    let mut d = Decoder::new(&[9, 0, 0, 0, 1]);
    assert_eq!(d.bytes(), None);
}
