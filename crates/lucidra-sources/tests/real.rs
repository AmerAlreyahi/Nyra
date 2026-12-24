// SPDX-License-Identifier: GPL-3.0-or-later
//! Against the server of `scripts/servers/immich` (by hand, `--ignored`): NYRA_IMMICH its address,
//! NYRA_IMMICH_KEY the key `seed.py` wrote.
use lucidra_sources::immich::{Immich, Size};

#[test]
#[ignore = "needs the test server"]
fn ac_imm_a_real_server_is_read_whole() {
    let var = |n| std::env::var(n).expect(n);
    let c = Immich::new(&var("NYRA_IMMICH"), &var("NYRA_IMMICH_KEY"));
    let found = c.check().unwrap();
    eprintln!("{found:?}");
    let (mut all, mut page) = (Vec::new(), Some(1));
    while let Some(n) = page {
        let p = c.page(n, None).unwrap();
        all.extend(p.assets);
        page = p.next;
    }
    assert_eq!(all.len() as u64, found.photos + found.videos);
    assert!(
        all.windows(2).all(|w| w[0].taken >= w[1].taken),
        "newest first"
    );
    assert!(
        all.iter()
            .all(|a| a.width > 0 && a.height > 0 && a.size > 0)
    );
    let months = c.months().unwrap();
    assert_eq!(months.iter().map(|m| m.1).sum::<u64>(), all.len() as u64);
    assert_eq!(c.month(&months[0].0).unwrap().len() as u64, months[0].1);
    let newest = all.iter().map(|a| a.changed).max().unwrap();
    assert!(
        c.page(1, Some(newest + 1000)).unwrap().assets.is_empty(),
        "nothing changed since"
    );
    let photo = all.iter().find(|a| !a.video).unwrap();
    let to = std::env::temp_dir().join("nyra-real");
    for (size, least) in [
        (Size::Thumb, 500),
        (Size::Preview, 2000),
        (Size::Original, photo.size),
    ] {
        c.fetch(&photo.item, size, &to, &|| false).unwrap();
        assert!(std::fs::metadata(&to).unwrap().len() >= least, "{size:?}");
    }
    let was = photo.favorite;
    c.favorite(&[photo.item], !was).unwrap();
    let now = |c: &Immich| {
        c.page(1, Some(newest))
            .unwrap()
            .assets
            .iter()
            .find(|a| a.item == photo.item)
            .unwrap()
            .favorite
    };
    assert_eq!(now(&c), !was);
    c.favorite(&[photo.item], was).unwrap();
    assert_eq!(now(&c), was);
    let _ = std::fs::remove_file(&to);
}
