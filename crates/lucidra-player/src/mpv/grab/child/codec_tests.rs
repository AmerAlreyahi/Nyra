// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::path::Path;

fn req(secs: f64) -> Vec<u8> {
    request_at(
        9,
        Path::new("/f/a.mkv"),
        Path::new("/s"),
        Duration::from_secs(5),
        secs,
    )
}

#[test]
fn ac_sp_2_an_at_request_round_trips() {
    let r = parse(&req(12.5)).unwrap();
    assert_eq!(
        (r.id, r.at, r.timeout),
        (9, Some(12.5), Duration::from_secs(5))
    );
    assert_eq!(r.film, Path::new("/f/a.mkv"));
    let g = parse(&request(
        3,
        Path::new("/f/b.mkv"),
        Path::new("/s"),
        Duration::from_secs(5),
    ))
    .unwrap();
    assert_eq!(g.at, None, "a thumbnail grab has no time");
}

#[test]
fn ac_sp_2_a_non_finite_or_negative_time_is_refused() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        assert!(parse(&req(bad)).is_none(), "{bad}");
    }
    assert!(parse(&req(0.0)).is_some());
}

#[test]
fn ac_sp_2_an_unknown_op_or_a_cut_off_frame_is_refused() {
    let mut unknown = req(1.0);
    unknown[8] = 99; // the op byte follows the id
    assert!(parse(&unknown).is_none());
    let whole = req(1.0);
    for cut in 0..whole.len() {
        assert!(parse(&whole[..cut]).is_none(), "cut at {cut}");
    }
}
