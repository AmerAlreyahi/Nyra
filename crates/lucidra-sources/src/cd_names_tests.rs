// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::cd::Track;

use super::*;
use crate::fake::Fake;

/// A disc whose songs begin at these places (as the tables count) and end at `end`.
fn disc(end: u32, starts: &[u32]) -> Toc {
    let track = |(i, &at): (usize, &u32)| Track {
        number: i as u8 + 1,
        start: at - LEAD_IN,
        audio: true,
    };
    Toc::of(
        starts.iter().enumerate().map(track).collect(),
        end - LEAD_IN,
    )
    .unwrap()
}

/// The example in MusicBrainz's own description of the disc ID.
fn known() -> Toc {
    disc(95462, &[150, 15363, 32314, 46592, 63414, 80489])
}

#[test]
fn ac_cd_6_a_discs_number_is_the_one_musicbrainz_gives_it() {
    assert_eq!(id(&known()), "49HHV7Eb8UKF3aQiNmu1GR8vKTY-");
}

#[test]
fn ac_cd_6_letters_of_an_address() {
    assert_eq!(base64(&[0xFB, 0xFF, 0xFE]), ".__.");
    assert_eq!(base64(&[0]), "AA--");
    assert_eq!(base64(&[0, 0]), "AAA-");
}

fn answer(text: &str) -> (Fake, Result<Names, Fault>) {
    let text = text.to_string();
    let fake = Fake::new(move |_| (200, text.clone().into()));
    let got = find(&fake.base, &known());
    (fake, got)
}

#[test]
fn ac_cd_6_the_names_of_the_very_disc() {
    let (fake, got) = answer(
        r#"{"id":"49HHV7Eb8UKF3aQiNmu1GR8vKTY-","releases":[
          {"title":"Another","media":[{"position":1,"discs":[{"id":"x"}],"tracks":[]}]},
          {"title":"Shoreline","country":"SE",
           "artist-credit":[{"name":"Mira Sol","joinphrase":" & "},{"name":"Idris Vane","joinphrase":"","artist":{"id":"1"}}],
           "media":[
            {"position":1,"discs":[],"tracks":[{"position":1,"title":"No"}]},
            {"position":2,"format":"CD","discs":[{"id":"49HHV7Eb8UKF3aQiNmu1GR8vKTY-","sectors":95462}],
             "tracks":[
              {"position":1,"title":"Low tide","length":202840,"artist-credit":[{"name":"Mira Sol"}]},
              {"position":2,"title":"Salt air","length":null},
              {"position":400,"title":"Out of range"}]}]}]}"#,
    );
    let got = got.unwrap();
    assert_eq!(
        (&*got.disc.title, &*got.disc.artist),
        ("Shoreline (2)", "Mira Sol & Idris Vane")
    );
    let songs: Vec<_> = (got.songs.iter())
        .map(|(n, s)| (*n, &*s.title, &*s.artist))
        .collect();
    assert_eq!(songs, [(1, "Low tide", "Mira Sol"), (2, "Salt air", "")]);
    // one request, and nothing in it but the disc's table
    let asked = fake.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].at,
        "/ws/2/discid/49HHV7Eb8UKF3aQiNmu1GR8vKTY-?toc=1+6+95462+150+15363+32314+46592+63414+80489\
         &inc=recordings+artist-credits&cdstubs=no&fmt=json"
    );
    assert_eq!((&*asked[0].body, &*asked[0].key), ("", ""));
}

/// Without this very disc: another pressing with songs as long is the same album, one with others is not.
#[test]
fn ac_cd_6_another_pressing_counts_only_when_its_songs_are_as_long() {
    let release = |off: f64| {
        let toc = known();
        let tracks: Vec<String> = (toc.songs())
            .map(|s| {
                let n = s.number;
                let ms = s.secs() * 1000.0 + off;
                format!(r#"{{"position":{n},"title":"Song {n}","length":{ms}}}"#)
            })
            .collect();
        format!(
            r#"{{"releases":[{{"title":"Shoreline","media":[{{"position":1,"tracks":[{}]}}]}}]}}"#,
            tracks.join(",")
        )
    };
    let got = answer(&release(1500.0)).1.unwrap();
    assert_eq!((&*got.disc.title, got.songs.len()), ("Shoreline", 6));
    assert_eq!(answer(&release(9000.0)).1, Err(Fault::Unknown));
}

#[test]
fn ac_cd_6_no_names_says_why() {
    let of = |status, text: &'static str| {
        let fake = Fake::new(move |_| (status, text.into()));
        find(&fake.base, &known())
    };
    assert_eq!(of(404, r#"{"error":"Not Found"}"#), Err(Fault::Unknown));
    assert_eq!(of(200, r#"{"releases":[]}"#), Err(Fault::Unknown));
    assert_eq!(of(503, ""), Err(Fault::Busy));
    assert_eq!(of(500, ""), Err(Fault::Unreachable));
    assert_eq!(
        of(200, "<html>sign in to this Wi-Fi"),
        Err(Fault::Unreachable)
    );
    // (a redirect, as a hotel's network gives, is not followed)
    assert_eq!(of(302, ""), Err(Fault::Unreachable));
    assert_eq!(
        find("http://127.0.0.1:1", &known()),
        Err(Fault::Unreachable)
    );
}
