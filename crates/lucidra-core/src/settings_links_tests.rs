// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn link(address: &str) -> Opened {
    Opened {
        address: address.into(),
        ..Opened::default()
    }
}

/// AC-LK-1, AC-LK-3: the newest first, each once; a kept one stays kept and outlives the others.
#[test]
fn ac_lk_1_the_list() {
    let mut v = Video::default();
    v.opened(link("https://a.org/kept.mp4"));
    v.links[0].kept = true;
    for i in 0..40 {
        v.opened(link(&format!("https://a.org/{i}.mp4")));
    }
    assert_eq!(v.links.len(), Video::MAX_LINKS + 1);
    assert_eq!(v.links[0].address, "https://a.org/39.mp4");
    assert!(v.links.last().unwrap().kept);
    v.opened(link("https://a.org/kept.mp4"));
    assert!(v.links[0].kept && v.links.iter().filter(|l| l.kept).count() == 1);
}

/// AC-LK-4: nothing is written while it is off, and an address with a password never is.
#[test]
fn ac_lk_4_what_is_never_written() {
    let mut v = Video::default();
    v.opened(link("https://me:secret@a.org/x.mp4"));
    v.opened(link("https://"));
    v.keep_links = false;
    v.opened(link("https://a.org/x.mp4"));
    assert!(v.links.is_empty());
}

#[test]
fn ac_lk_1_the_file_round_trips_and_junk_is_left_out() {
    #[derive(Deserialize)]
    struct File {
        #[serde(deserialize_with = "lenient")]
        links: Vec<Opened>,
    }
    let text = "links = [{ address = \"https://a.org/x\", kept = true }, 7, { address = 3 }, {}]";
    let f: File = toml::from_str(text).unwrap();
    assert_eq!((f.links.len(), f.links[0].kept), (1, true));
}
