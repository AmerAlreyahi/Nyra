// SPDX-License-Identifier: GPL-3.0-or-later
use super::wire::*;

#[test]
fn a_request_and_every_reply_round_trip() {
    let r = Request {
        id: 7,
        op: Op::Tag {
            thumb: "/c/thumbs/aa/bb".into(),
            old_phash: Some(0xdead_beef_0000_1111),
            want: WANT_CATEGORIES | WANT_FACES,
            hi: Some(("/c/thumbs/640/aa/bb".into(), 640)),
        },
    };
    assert_eq!(decode_request(&encode_request(&r)), Some(r));
    let none = Request {
        id: 8,
        op: Op::Tag {
            thumb: "x".into(),
            old_phash: None,
            want: 1,
            hi: None,
        },
    };
    assert_eq!(decode_request(&encode_request(&none)), Some(none));
    assert_eq!(
        decode_request(&encode_request(&Request {
            id: 9,
            op: Op::Info
        })),
        Some(Request {
            id: 9,
            op: Op::Info
        })
    );
    for reply in [
        Reply::Tagged {
            phash: 5,
            tags: vec![Scored {
                id: "cat".into(),
                score: 0.42,
            }],
            faces: vec![Face {
                x: 0.1,
                y: 0.2,
                w: 0.3,
                h: 0.4,
                px: 77,
                score: 0.91,
                embedding: (0..FACE_DIM).map(|i| i as f32 / 128.0).collect(),
            }],
        },
        Reply::Unchanged { phash: 6 },
        Reply::Info(Info {
            nice: 19,
            io_class: 3,
            threads: 3,
            idle_class: false,
        }),
        Reply::Err {
            code: Code::Refused,
            message: "outside".into(),
        },
    ] {
        assert_eq!(decode_reply(1, &encode_reply(1, &reply)), Some(reply));
    }
    // another request's reply, and junk, are nothing
    assert_eq!(
        decode_reply(2, &encode_reply(1, &Reply::Unchanged { phash: 1 })),
        None
    );
    assert_eq!(decode_request(&[1, 2, 3]), None);
    assert_eq!(decode_reply(1, &[0; 5]), None);
}
