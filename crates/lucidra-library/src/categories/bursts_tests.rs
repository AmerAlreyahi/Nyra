// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn cam_shot(id: u8, camera: &str, taken_ms: i64) -> Shot {
    Shot {
        id: [id; 32],
        root_id: 1,
        dir: String::new(),
        file_name: format!("IMG_{id:04}.jpg"),
        camera: Some(camera.to_string()),
        taken_ms: Some(taken_ms),
    }
}

#[test]
fn ac_tag_1_b_burst_grouping() {
    // 5 shots 120 ms apart -> one burst_id (the first photo's id) on all 5
    let shots: Vec<Shot> = (0..5)
        .map(|i| cam_shot(i + 1, "Pixel 8", 1_700_000_000_000 + i64::from(i) * 120))
        .collect();
    let grouped = group(&shots);
    assert_eq!(grouped.len(), 5);
    assert!(grouped.iter().all(|(_, b)| b.as_ref() == Some(&[1; 32])));

    // 2 shots -> none
    let two = vec![
        cam_shot(10, "Pixel 8", 1_700_000_010_000),
        cam_shot(11, "Pixel 8", 1_700_000_010_120),
    ];
    assert!(group(&two).iter().all(|(_, b)| b.is_none()));

    // Gap of 600 ms splits: 3 shots + 600 ms gap + 3 shots -> two bursts
    let mut split = Vec::new();
    for i in 0..3 {
        split.push(cam_shot(
            20 + i,
            "Sony A7",
            1_700_000_020_000 + i64::from(i) * 120,
        ));
    }
    for i in 0..3 {
        split.push(cam_shot(
            30 + i,
            "Sony A7",
            1_700_000_020_240 + 600 + i64::from(i) * 120,
        ));
    }
    let grouped = group(&split);
    for (id, burst) in &grouped {
        if id[0] < 30 {
            assert_eq!(burst.as_ref(), Some(&[20; 32]));
        } else {
            assert_eq!(burst.as_ref(), Some(&[30; 32]));
        }
    }

    // Two cameras in the same second -> two groups
    let two_cams = vec![
        cam_shot(40, "Pixel 8", 1_700_000_030_000),
        cam_shot(41, "iPhone 15", 1_700_000_030_050),
        cam_shot(42, "Pixel 8", 1_700_000_030_150),
        cam_shot(43, "iPhone 15", 1_700_000_030_200),
        cam_shot(44, "Pixel 8", 1_700_000_030_300),
        cam_shot(45, "iPhone 15", 1_700_000_030_350),
    ];
    let grouped = group(&two_cams);
    for (id, burst) in &grouped {
        if id[0] % 2 == 0 {
            assert_eq!(burst.as_ref(), Some(&[40; 32]));
        } else {
            assert_eq!(burst.as_ref(), Some(&[41; 32]));
        }
    }

    // Filename burst: IMG_20231012_101500_BURST001.jpg .. _BURST005.jpg -> one burst by name
    let named: Vec<Shot> = (1..=5u8)
        .map(|i| Shot {
            id: [50 + i; 32],
            root_id: 1,
            dir: "2023".into(),
            file_name: format!("IMG_20231012_101500_BURST00{i}.jpg"),
            camera: None,
            taken_ms: None,
        })
        .collect();
    let grouped = group(&named);
    assert!(grouped.iter().all(|(_, b)| b.as_ref() == Some(&[51; 32])));
}
