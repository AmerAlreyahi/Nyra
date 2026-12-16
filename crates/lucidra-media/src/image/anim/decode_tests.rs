// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::image::testing;

#[test]
fn ac_an_1_still_images_are_not_animated() {
    // Still GIF (1 frame)
    let still_gif = testing::animated_gif(8, 6, &[(testing::LEFT, 100)], None);
    let src = Source::new(still_gif, Format::Gif);
    assert!(!is_animated(&src));
    assert!(AnimDecoder::from_source(&src).unwrap().is_none());

    // Still PNG
    let still_png = testing::encode(&testing::halves(8, 6, false), 8, 6, image::ImageFormat::Png);
    let src = Source::new(still_png, Format::Png);
    assert!(!is_animated(&src));
    assert!(AnimDecoder::from_source(&src).unwrap().is_none());

    // Still WebP
    let still_webp = testing::encode(
        &testing::halves(8, 6, false),
        8,
        6,
        image::ImageFormat::WebP,
    );
    let src = Source::new(still_webp, Format::WebP);
    assert!(!is_animated(&src));
    assert!(AnimDecoder::from_source(&src).unwrap().is_none());
}

#[test]
fn ac_an_1_decodes_animated_gif_with_delays_and_loop_count() {
    let bytes = testing::animated_gif(
        8,
        6,
        &[
            ([255, 0, 0], 50),
            ([0, 255, 0], 10), // < 20 ms -> clamped to 100 ms
            ([0, 0, 255], 80),
        ],
        Some(2),
    );
    let src = Source::new(bytes, Format::Gif);
    assert!(is_animated(&src));
    let mut dec = AnimDecoder::from_source(&src).unwrap().expect("animated");
    assert_eq!(dec.info().width, 8);
    assert_eq!(dec.info().height, 6);
    assert_eq!(dec.info().loop_count, LoopCount::Finite(3));

    let ticket = Ticket::new();
    let mut got = Vec::new();
    loop {
        match dec.next_frame(&ticket) {
            FrameStep::Frame(f) => got.push(f),
            FrameStep::Done => break,
            other => panic!("unexpected step: {other:?}"),
        }
    }
    assert_eq!(got.len(), 3);
    assert_eq!(got[0].index, 0);
    assert_eq!(got[0].delay, Duration::from_millis(50));
    assert_eq!(got[1].delay, Duration::from_millis(100));
    assert_eq!(got[2].delay, Duration::from_millis(80));
    // Rewind decodes again from frame 0 without re-reading disk.
    dec.rewind().unwrap();
    match dec.next_frame(&ticket) {
        FrameStep::Frame(f) => assert_eq!(f.index, 0),
        other => panic!("expected frame 0 after rewind, got {other:?}"),
    }
}

#[test]
fn ac_an_1_decodes_animated_apng_and_webp() {
    // APNG
    let apng = testing::animated_apng(
        8,
        6,
        &[([255, 0, 0], 40), ([0, 255, 0], 0), ([0, 0, 255], 60)],
        0, // infinite
    );
    let src = Source::new(apng, Format::Png);
    assert!(is_animated(&src));
    let mut dec = AnimDecoder::from_source(&src).unwrap().expect("apng");
    assert_eq!(dec.info().frame_count, Some(3));
    assert_eq!(dec.info().loop_count, LoopCount::Infinite);
    let ticket = Ticket::new();
    let mut frames = Vec::new();
    while let FrameStep::Frame(f) = dec.next_frame(&ticket) {
        frames.push(f);
    }
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].delay, Duration::from_millis(40));
    assert_eq!(frames[1].delay, Duration::from_millis(100)); // 0 ms -> 100 ms
    assert_eq!(frames[2].delay, Duration::from_millis(60));
    assert_eq!(&frames[0].rgba.pixels[0..4], &[255, 0, 0, 255]);
    assert_eq!(&frames[1].rgba.pixels[0..4], &[0, 255, 0, 255]);
    assert_eq!(&frames[2].rgba.pixels[0..4], &[0, 0, 255, 255]);

    // Animated WebP
    let webp = testing::animated_webp(8, 6, &[([200, 10, 10], 30), ([10, 200, 10], 10)], 3);
    let src = Source::new(webp, Format::WebP);
    assert!(is_animated(&src));
    let mut dec = AnimDecoder::from_source(&src).unwrap().expect("webp");
    assert_eq!(dec.info().frame_count, Some(2));
    assert_eq!(dec.info().loop_count, LoopCount::Finite(3));
    let mut frames = Vec::new();
    while let FrameStep::Frame(f) = dec.next_frame(&ticket) {
        frames.push(f);
    }
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].delay, Duration::from_millis(30));
    assert_eq!(frames[1].delay, Duration::from_millis(100)); // 10 ms -> 100 ms
    assert_eq!(&frames[0].rgba.pixels[0..4], &[200, 10, 10, 255]);
    assert_eq!(&frames[1].rgba.pixels[0..4], &[10, 200, 10, 255]);
}

#[test]
fn ac_an_3_decoder_cancels_mid_stream() {
    let bytes = testing::animated_gif(
        8,
        6,
        &[([255, 0, 0], 50), ([0, 255, 0], 50), ([0, 0, 255], 50)],
        None,
    );
    let mut dec = AnimDecoder::from_bytes(Arc::new(bytes), Format::Gif)
        .unwrap()
        .expect("gif");
    let ticket = Ticket::new();
    assert!(matches!(dec.next_frame(&ticket), FrameStep::Frame(_)));
    ticket.cancel();
    assert!(matches!(dec.next_frame(&ticket), FrameStep::Cancelled));
}

#[test]
fn ac_an_4_hostile_truncated_huge_canvas_and_zero_delay() {
    // 1. Huge canvas (20000 x 20000 GIF header -> 1.6 GB RGBA > 1 GB MAX_ALLOC) is rejected.
    let mut huge_gif = testing::animated_gif(8, 6, &[([255, 0, 0], 50), ([0, 255, 0], 50)], None);
    huge_gif[6..8].copy_from_slice(&20_000u16.to_le_bytes());
    huge_gif[8..10].copy_from_slice(&20_000u16.to_le_bytes());
    assert_eq!(
        probe_info(&huge_gif, Format::Gif),
        Err(Error::TooLarge),
        "huge canvas must be rejected by MAX_ALLOC"
    );

    // 2. Truncated animated GIF: decodes what is valid, then returns Truncated or Done without panic.
    let full = testing::animated_gif(
        16,
        16,
        &[
            ([255, 0, 0], 0),
            ([0, 255, 0], 0),
            ([0, 0, 255], 0),
            ([255, 255, 0], 0),
        ],
        None,
    );
    let cut = full[..full.len() * 2 / 3].to_vec();
    let mut dec = AnimDecoder::from_bytes(Arc::new(cut), Format::Gif)
        .unwrap()
        .expect("truncated gif still has >=2 descriptors or decodes");
    let ticket = Ticket::new();
    let mut count = 0usize;
    let mut ended_cleanly_or_truncated = false;
    for _ in 0..10 {
        match dec.next_frame(&ticket) {
            FrameStep::Frame(f) => {
                assert_eq!(f.delay, Duration::from_millis(100));
                count += 1;
            }
            FrameStep::Truncated => {
                ended_cleanly_or_truncated = true;
                break;
            }
            other => panic!("expected FrameStep::Truncated, got {other:?}"),
        }
    }
    assert!(count >= 1, "must yield at least one good frame");
    assert!(ended_cleanly_or_truncated);
}

#[test]
fn ac_an_4_hostile_10k_frames_streams_without_loading_all() {
    // Build a 10,000-frame 2x2 animated GIF in memory and verify probe_info is instant and
    // AnimDecoder streams only the requested prefix without buffering all 10,000 frames.
    let spec: Vec<([u8; 3], u32)> = (0..10_000)
        .map(|i| ([(i % 251) as u8, ((i / 251) % 251) as u8, 40], 20))
        .collect();
    let bytes = testing::animated_gif(2, 2, &spec, None);
    let info = probe_info(&bytes, Format::Gif)
        .expect("probe ok")
        .expect("animated");
    assert_eq!(info.width, 2);
    assert_eq!(info.height, 2);
    assert_eq!(info.loop_count, LoopCount::Infinite);

    let mut dec = AnimDecoder::from_bytes(Arc::new(bytes), Format::Gif)
        .unwrap()
        .expect("decoder");
    let ticket = Ticket::new();
    for expected in 0..16 {
        match dec.next_frame(&ticket) {
            FrameStep::Frame(f) => assert_eq!(f.index, expected),
            other => panic!("frame {expected}: unexpected {other:?}"),
        }
    }
    ticket.cancel();
    assert!(matches!(dec.next_frame(&ticket), FrameStep::Cancelled));
}

#[test]
fn review_an_3_refuses_canvas_over_max_side_and_downscales_to_screen_room() {
    // 1. Canvas wider than MAX_SIDE (8192), even if total bytes < MAX_ALLOC (e.g. 9000 x 100),
    // must be refused with Error::TooLarge (ADR 0011 §6).
    let mut wide_gif = testing::animated_gif(8, 6, &[([255, 0, 0], 50), ([0, 255, 0], 50)], None);
    wide_gif[6..8].copy_from_slice(&9000u16.to_le_bytes());
    wide_gif[8..10].copy_from_slice(&100u16.to_le_bytes());
    assert_eq!(
        probe_info(&wide_gif, Format::Gif),
        Err(Error::TooLarge),
        "canvas side > MAX_SIDE (8192) must be rejected"
    );

    // 2. Composited frame larger than screen room is downscaled before entering the ring.
    let big = testing::animated_gif(256, 256, &[([255, 0, 0], 50), ([0, 255, 0], 50)], None);
    let mut dec = AnimDecoder::from_bytes(Arc::new(big), Format::Gif)
        .unwrap()
        .expect("animated");
    let ticket = Ticket::new();
    match dec.next_frame_for(Some((64, 64)), &ticket) {
        FrameStep::Frame(f) => {
            assert!(
                f.rgba.width <= 128 && f.rgba.height <= 128,
                "expected downscaled frame for 64x64 room, got {}x{}",
                f.rgba.width,
                f.rgba.height
            );
        }
        other => panic!("expected frame, got {other:?}"),
    }
}

#[test]
fn review_an_11_anim_decoder_is_send_without_unsafe() {
    fn assert_send<T: Send>() {}
    assert_send::<AnimDecoder>();
    let src = include_str!("decode.rs");
    assert!(
        !src.contains("unsafe "),
        "anim/decode.rs must not rely on unsafe impl Send"
    );
}

#[test]
fn review_an_12_truncated_gif_apng_and_webp_return_truncated_not_error() {
    let gif = testing::animated_gif(
        16,
        16,
        &[([255, 0, 0], 40), ([0, 255, 0], 40), ([0, 0, 255], 40)],
        None,
    );
    let apng = testing::animated_apng(
        16,
        16,
        &[([255, 0, 0], 40), ([0, 255, 0], 40), ([0, 0, 255], 40)],
        0,
    );
    let webp = testing::animated_webp(
        16,
        16,
        &[([255, 0, 0], 40), ([0, 255, 0], 40), ([0, 0, 255], 40)],
        0,
    );

    for (name, full, fmt, pct) in [
        ("gif", gif, Format::Gif, 66usize),
        ("apng", apng, Format::Png, 80),
        ("webp", webp, Format::WebP, 80),
    ] {
        let cut = full[..full.len() * pct / 100].to_vec();
        let mut dec = AnimDecoder::from_bytes(Arc::new(cut), fmt)
            .unwrap()
            .expect(name);
        let ticket = Ticket::new();
        let mut good = 0usize;
        let mut saw_truncated = false;
        for _ in 0..10 {
            match dec.next_frame(&ticket) {
                FrameStep::Frame(_) => good += 1,
                FrameStep::Truncated => {
                    saw_truncated = true;
                    break;
                }
                other => panic!("{name}: expected FrameStep::Truncated, got {other:?}"),
            }
        }
        assert!(good >= 1, "{name}: must decode at least one good frame");
        assert!(saw_truncated, "{name}: must report FrameStep::Truncated");
    }
}

#[test]
fn review_an_13_gif_netscape_loop_count_n_means_n_plus_1_plays() {
    let bytes = testing::animated_gif(
        8,
        6,
        &[([255, 0, 0], 50), ([0, 255, 0], 50)],
        Some(1), // NETSCAPE repeat = 1 -> 2 total plays (initial + 1 repeat)
    );
    let info = probe_info(&bytes, Format::Gif).unwrap().unwrap();
    assert_eq!(
        info.loop_count,
        LoopCount::Finite(2),
        "GIF NETSCAPE repeat N must mean N + 1 total plays"
    );
}

#[test]
fn review_an_15_open_reuses_source_bytes_without_second_read() {
    let dir = std::env::temp_dir().join(format!("lucidra-review-an-15-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("reuse.gif");
    let bytes = testing::animated_gif(8, 6, &[([255, 0, 0], 40), ([0, 255, 0], 40)], None);
    std::fs::write(&path, &bytes).unwrap();

    let mut got_shared = None;
    crate::image::open(&path, (64, 64), &Ticket::new(), |step| {
        if let Ok(crate::image::Step::Animated(_, shared)) = step {
            got_shared = Some(shared);
        }
    });
    let shared = got_shared.expect("open must emit Step::Animated with SharedSource");
    // Delete the file on disk before constructing AnimDecoder: proves from_shared reuses the
    // already-read bytes (and its budget reservation) without a second disk open, and is immune
    // to parallel tests mutating the global SOURCE_OPENS counter.
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!path.exists());

    let mut dec = AnimDecoder::from_shared(shared)
        .expect("from_shared ok")
        .expect("animated");
    assert!(matches!(
        dec.next_frame(&Ticket::new()),
        FrameStep::Frame(_)
    ));
    assert!(matches!(
        dec.next_frame(&Ticket::new()),
        FrameStep::Frame(_)
    ));
}

#[test]
fn review2_an_1_into_shared_shrinks_reservation_so_many_slots_do_not_exhaust_budget() {
    use crate::image::budget::Budget;

    let dir = std::env::temp_dir().join(format!("lucidra-review2-an-1-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("big_canvas.gif");
    // 1024x1024 2-frame solid GIF: tiny file (~15 KB), but screen decode grows reservation by ~9 MB.
    let bytes = testing::animated_gif(1024, 1024, &[([255, 0, 0], 40), ([0, 255, 0], 40)], None);
    let file_len = bytes.len();
    std::fs::write(&path, &bytes).unwrap();

    // Exact per-source reservation check (immune to parallel tests mutating global MEMORY):
    // `into_shared()` must shrink the ~9 MB grown decode reservation back to `file_len`.
    let mut got = None;
    crate::image::open(&path, (1024, 1024), &Ticket::new(), |step| {
        if let Ok(crate::image::Step::Animated(_, shared)) = step {
            got = Some(shared);
        }
    });
    let shared = got.expect("Step::Animated");
    assert_eq!(
        shared.reserved_bytes(),
        file_len,
        "SharedSource must hold only file_len ({file_len} B), not the grown decode working set"
    );
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);

    // Meaningful tight-budget test (round-3 item 9): on a 1 MiB budget, 12 reservations that each
    // grow to 512 KiB (6 MiB total if unshrunk -> would deadlock) and shrink to `file_len` fit
    // easily and leave room for a 13th 512 KiB decode without blocking.
    static TIGHT: Budget = Budget::new(1 << 20);
    let mut held = Vec::new();
    for _ in 0..12 {
        let mut r = TIGHT.reserve(file_len as u64);
        r.grow_to(512 << 10);
        r.shrink_to(file_len as u64);
        held.push(r);
    }
    assert_eq!(TIGHT.used(), file_len * 12);
    let thirteenth = TIGHT
        .reserve_cancellable(512 << 10, || true)
        .expect("13th 512 KiB reservation must succeed immediately once prior 12 shrunk");
    drop(thirteenth);
    drop(held);
    assert_eq!(TIGHT.used(), 0);
}

#[test]
fn review2_an_8_p3_apng_frames_match_still_srgb_colours() {
    let p3 = crate::colour::tests::p3();
    let rgb = [200u8, 60, 40];
    // Build a 2-frame APNG where both frames are solid `rgb`, then inject the Display P3 iCCP
    // chunk (copied from a P3 still PNG) right after IHDR.
    let raw_apng = testing::animated_apng(8, 6, &[(rgb, 40), (rgb, 40)], 0);
    let mut still_px = Vec::with_capacity(8 * 6 * 4);
    for _ in 0..(8 * 6) {
        still_px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let p3_still = testing::encode_with_icc(&still_px, 8, 6, image::ImageFormat::Png, &p3);

    // Extract the iCCP chunk (including length, type, data, CRC) from `p3_still`.
    let iccp_chunk = {
        let mut pos = 8usize;
        let mut found = None;
        while pos + 12 <= p3_still.len() {
            let len = u32::from_be_bytes([
                p3_still[pos],
                p3_still[pos + 1],
                p3_still[pos + 2],
                p3_still[pos + 3],
            ]) as usize;
            if &p3_still[pos + 4..pos + 8] == b"iCCP" {
                found = Some(p3_still[pos..pos + 12 + len].to_vec());
                break;
            }
            pos += 12 + len;
        }
        found.expect("iCCP chunk in P3 PNG")
    };
    // Insert iCCP right after IHDR in `raw_apng` (IHDR is 8 sig + 4 len + 4 type + 13 data + 4 crc = 33).
    let mut p3_apng = Vec::with_capacity(raw_apng.len() + iccp_chunk.len());
    p3_apng.extend_from_slice(&raw_apng[..33]);
    p3_apng.extend_from_slice(&iccp_chunk);
    p3_apng.extend_from_slice(&raw_apng[33..]);

    // Decode still (frame 0 via still pipeline) and animated frames 0 & 1 via AnimDecoder.
    let still_src = Source::new(p3_apng.clone(), Format::Png);
    let hdr = crate::image::decode::header(&still_src).unwrap();
    let still_rgba = crate::image::decode::screen(&still_src, &hdr, (64, 64)).unwrap();

    let mut dec = AnimDecoder::from_bytes(Arc::new(p3_apng), Format::Png)
        .unwrap()
        .expect("p3 apng");
    let ticket = Ticket::new();
    let f0 = match dec.next_frame(&ticket) {
        FrameStep::Frame(f) => f,
        other => panic!("expected frame 0, got {other:?}"),
    };
    let f1 = match dec.next_frame(&ticket) {
        FrameStep::Frame(f) => f,
        other => panic!("expected frame 1, got {other:?}"),
    };

    assert_ne!(
        &still_rgba.pixels[0..3],
        &rgb,
        "Display P3 conversion must shift raw RGB values"
    );
    assert_eq!(
        &f0.rgba.pixels[0..4],
        &still_rgba.pixels[0..4],
        "animated frame 0 must match still sRGB colours"
    );
    assert_eq!(
        &f1.rgba.pixels[0..4],
        &still_rgba.pixels[0..4],
        "animated frame 1 must match still sRGB colours"
    );
}

#[test]
fn review3_an_7_colour_converter_cached_once_per_decoder() {
    let p3 = crate::colour::tests::p3();
    // (the reuse itself is the cache's own test, `colour::cache` on a local cache: here the
    // process-wide LRU is shared with tests running in parallel, which can evict P3 between two
    // lookups, so a pointer check flaked on CI)
    assert!(
        crate::colour::converter(&p3).is_some(),
        "Display P3 converter"
    );
    assert!(
        crate::colour::converter(&[]).is_none(),
        "empty profile returns None"
    );

    // Build a 4-frame Display P3 APNG and decode all 4 frames + rewind + 2 more frames:
    // the decoder must look up the colour converter exactly ONCE (not once per frame).
    let rgb = [200u8, 60, 40];
    let raw_apng = testing::animated_apng(8, 6, &[(rgb, 40), (rgb, 40), (rgb, 40), (rgb, 40)], 0);
    let mut still_px = Vec::with_capacity(8 * 6 * 4);
    for _ in 0..(8 * 6) {
        still_px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let p3_still = testing::encode_with_icc(&still_px, 8, 6, image::ImageFormat::Png, &p3);
    let iccp_chunk = {
        let mut pos = 8usize;
        let mut found = None;
        while pos + 12 <= p3_still.len() {
            let len = u32::from_be_bytes([
                p3_still[pos],
                p3_still[pos + 1],
                p3_still[pos + 2],
                p3_still[pos + 3],
            ]) as usize;
            if &p3_still[pos + 4..pos + 8] == b"iCCP" {
                found = Some(p3_still[pos..pos + 12 + len].to_vec());
                break;
            }
            pos += 12 + len;
        }
        found.expect("iCCP chunk")
    };
    let mut p3_apng = Vec::with_capacity(raw_apng.len() + iccp_chunk.len());
    p3_apng.extend_from_slice(&raw_apng[..33]);
    p3_apng.extend_from_slice(&iccp_chunk);
    p3_apng.extend_from_slice(&raw_apng[33..]);

    let mut dec = AnimDecoder::from_bytes(Arc::new(p3_apng), Format::Png)
        .unwrap()
        .expect("p3 apng");
    let ticket = Ticket::new();
    for _ in 0..4 {
        assert!(matches!(dec.next_frame(&ticket), FrameStep::Frame(_)));
    }
    dec.rewind().unwrap();
    for _ in 0..2 {
        assert!(matches!(dec.next_frame(&ticket), FrameStep::Frame(_)));
    }
    assert_eq!(
        dec.converter_lookups(),
        1,
        "AnimDecoder must look up the colour converter once per decoder, not once per frame"
    );
}

#[test]
fn review3_an_8_cancelled_reservation_returns_quickly() {
    use crate::image::budget::Budget;

    // Minimal 2-frame GIF whose logical screen is 8192x8192 (canvas_bytes = 256 MiB) with 1x1
    // image descriptors so construction takes < 1 ms while exercising the full 8192² reservation.
    let mut gif = testing::animated_gif(1, 1, &[([10, 20, 30], 50), ([40, 50, 60], 50)], Some(0));
    gif[6..8].copy_from_slice(&8192u16.to_le_bytes());
    gif[8..10].copy_from_slice(&8192u16.to_le_bytes());

    // Local budget (round-4 item 7): never stalls parallel media tests sharing global MEMORY.
    static LOCAL: Budget = Budget::new(300 << 20);
    let mut dec = AnimDecoder::from_bytes_with_budget(Arc::new(gif), Format::Gif, &LOCAL)
        .unwrap()
        .expect("8192x8192 gif");
    assert_eq!(dec.info().width, 8192);
    assert_eq!(dec.info().height, 8192);

    // Fill LOCAL so a 256 MiB reservation cannot fit.
    let held = LOCAL.reserve(200 << 20);
    let ticket = Ticket::new();
    let cancel_ticket = ticket.clone();

    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        cancel_ticket.cancel();
    });

    let t0 = std::time::Instant::now();
    let step = dec.next_frame_for(Some((128, 128)), &ticket);
    let elapsed = t0.elapsed();
    let _ = canceller.join();
    drop(held);

    assert!(
        matches!(step, FrameStep::Cancelled),
        "expected FrameStep::Cancelled, got {step:?}"
    );
    assert!(
        // (the bug held the decoder for seconds; 500 ms leaves room for a slow CI runner's
        // scheduling: macOS took 165 ms once, of which 20 ms is the canceller's own wait)
        elapsed < Duration::from_millis(500),
        "cancelled reservation took {elapsed:?}, expected < 500 ms"
    );
}

#[test]
fn review5_an_1_cancel_never_loses_or_mislabels_a_frame() {
    // 8-frame GIF where frame i is solid colour (i*30, 80, 160) so pixel content uniquely
    // identifies each frame (round-5 item 1). Use 256x256 so each frame takes a few ms in debug,
    // allowing cancellation to land right after `frames.next()`.
    let spec: Vec<([u8; 3], u32)> = (0..8).map(|i| ([(i * 30) as u8, 80, 160], 50)).collect();
    let gif = Arc::new(testing::animated_gif(256, 256, &spec, Some(1)));

    for delay_us in [0u64, 50, 200, 500, 1_500, 4_000, 10_000] {
        let mut dec = AnimDecoder::from_bytes(gif.clone(), Format::Gif)
            .unwrap()
            .expect("8-frame gif");
        let t_ok = Ticket::new();
        let f0 = match dec.next_frame(&t_ok) {
            FrameStep::Frame(f) => f,
            other => panic!("delay {delay_us}us: expected frame 0, got {other:?}"),
        };
        assert_eq!(f0.index, 0);
        assert!(f0.rgba.pixels[0] <= 5, "frame 0 red channel mismatch");

        // Cancel during frame 1 at `delay_us`.
        let t_cancel = Ticket::new();
        let c = t_cancel.clone();
        let handle = std::thread::spawn(move || {
            if delay_us > 0 {
                std::thread::sleep(Duration::from_micros(delay_us));
            }
            c.cancel();
        });
        let step1 = dec.next_frame(&t_cancel);
        let _ = handle.join();
        if let FrameStep::Frame(f) = step1 {
            assert_eq!(f.index, 1);
            let got = f.rgba.pixels[0];
            assert!(
                got.abs_diff(30) <= 5,
                "delay {delay_us}us: frame 1 colour mismatch: got {got}, expected ~30"
            );
        }

        // Drain all remaining frames with a fresh ticket: every yielded frame's pixel colour MUST
        // match `f.index * 30`, and the pass must end with `dec.next_index() == 8`.
        loop {
            match dec.next_frame(&t_ok) {
                FrameStep::Frame(f) => {
                    let want = (f.index * 30) as u8;
                    let got = f.rgba.pixels[0];
                    assert!(
                        got.abs_diff(want) <= 5,
                        "delay {delay_us}us: frame {} colour mismatch: got R={got}, expected ~{want} (frame was lost/shifted on cancel!)",
                        f.index
                    );
                }
                FrameStep::Done => break,
                other => panic!("delay {delay_us}us: unexpected step {other:?}"),
            }
        }
        assert_eq!(
            dec.next_index(),
            8,
            "delay {delay_us}us: total frames at pass end must stay 8"
        );
    }
}
