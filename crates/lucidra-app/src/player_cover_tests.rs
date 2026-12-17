// SPDX-License-Identifier: GPL-3.0-or-later
//! The queue rows' covers (owner report: rows 12 and 13 of Up next showed the empty disc until
//! song 12 played). The asked window is wider than the cache, so covers that arrived were
//! dropped for newer ones and nothing asked for them again.
use super::tests::Fake;
use super::*;

/// A queue of `n` songs, each from its own album folder with a cover, current row `current`, and
/// `recent` songs in Recently played with covers of their own.
fn world(n: usize, current: usize, recent: usize) -> (Player, settings::Player) {
    let mut pl = Player::with_engine(Arc::new(Fake::default()));
    pl.queue
        .add((0..n).map(|i| Track::new(PathBuf::from(format!("/m/{i}/song.flac")))));
    for i in 0..n {
        pl.queue.get_mut(i).unwrap().tagged(Tags {
            art: Some(Art::Folder(format!("/m/{i}/cover.jpg").into())),
            ..Tags::default()
        });
    }
    pl.queue.set_current(current);
    let mut p = settings::Player::default();
    for j in 0..recent {
        p.recent.push(settings::Played {
            path: format!("/r/{j}/song.flac"),
            title: String::new(),
            artist: None,
            at: j as i64,
            cover: Some(format!("/r/{j}/cover.jpg")),
            embedded: false,
            cover_key: Some(format!("/r/{j}/cover.jpg")),
        });
    }
    (pl, p)
}

/// The app's asking, and the worker's answers (every cover decodes), until nothing is asked.
fn settle(pl: &mut Player, p: &mut settings::Player) {
    for _ in 0..20 {
        let _ = pl.ask_art();
        let _ = pl.ask_recent_art(&p.recent.clone());
        let asked = std::mem::take(&mut pl.art_asked);
        if asked.is_empty() {
            return;
        }
        for key in asked {
            let h = lucidra_kit::upload::handle(1, 1, vec![0, 0, 0, 255]);
            let row = RowArt {
                row: h.clone(),
                tint: Color::BLACK,
            };
            let _ = pl.update(Msg::Cover(key, Some((row, h))), p);
        }
    }
    panic!("the covers never settled: asked {:?}", pl.art_asked);
}

fn bare_rows(pl: &Player) -> Vec<usize> {
    pl.art_rows()
        .into_iter()
        .filter(|&i| {
            pl.queue
                .get(i)
                .and_then(Track::art_key)
                .and_then(|k| pl.row_art(k))
                .is_none()
        })
        .collect()
}

/// AC-QC-1: every row the queue asks covers for has its cover once the answers are in, however
/// many albums the queue and Recently played hold.
#[test]
fn ac_qc_1_every_asked_row_keeps_its_cover() {
    let (mut pl, mut p) = world(80, 20, 20);
    settle(&mut pl, &mut p);
    assert_eq!(
        bare_rows(&pl),
        Vec::<usize>::new(),
        "rows with the empty disc"
    );
    for r in &p.recent {
        assert!(
            pl.row_art(r.cover_key.as_deref().unwrap()).is_some(),
            "{r:?}"
        );
    }
}

/// AC-QC-2: rows that scroll into view, and rows that a removal moves into the asked window, get
/// their covers without the song having to play.
#[test]
fn ac_qc_2_scrolling_and_removing_ask_for_the_rows_that_come_into_view() {
    let (mut pl, mut p) = world(200, 0, 0);
    settle(&mut pl, &mut p);
    pl.queue_scroll = 150.0 * 56.0;
    let _ = pl.update(Msg::Press(Press::Scrolled(pl.queue_scroll as u32)), &mut p);
    settle(&mut pl, &mut p);
    assert_eq!(bare_rows(&pl), Vec::<usize>::new(), "scrolled down");
    // back at the top: the first rows are asked again if they were let go
    pl.queue_scroll = 0.0;
    let _ = pl.update(Msg::Press(Press::Scrolled(0)), &mut p);
    settle(&mut pl, &mut p);
    assert_eq!(bare_rows(&pl), Vec::<usize>::new(), "scrolled back");
    // a row removed: the row that slides into the window is asked at once
    pl.focus = Some(2);
    let before = pl.art_rows().len();
    let _ = pl.update(Msg::Key(Key::Remove), &mut p);
    assert!(before > 0);
    assert!(
        !pl.art_asked.is_empty() || bare_rows(&pl).is_empty(),
        "the new row at the edge is asked"
    );
    settle(&mut pl, &mut p);
    assert_eq!(bare_rows(&pl), Vec::<usize>::new(), "after a removal");
}

/// AC-QC-5: coming back to the Music page (the song stage folds) re-decodes no cover: the queue's
/// rows decoded meanwhile did not push Recently played's covers out of the cache, so the page
/// asks the worker for nothing at the moment the fold is animating.
#[test]
fn ac_qc_5_the_music_page_returning_decodes_nothing() {
    let (mut pl, mut p) = world(80, 20, 20);
    // Recently played first (the Music page), then the song stage's queue and its covers
    let _ = pl.ask_recent_art(&p.recent.clone());
    for key in std::mem::take(&mut pl.art_asked) {
        let h = lucidra_kit::upload::handle(1, 1, vec![0, 0, 0, 255]);
        let row = RowArt {
            row: h.clone(),
            tint: Color::BLACK,
        };
        let _ = pl.update(Msg::Cover(key, Some((row, h))), &mut p);
    }
    settle(&mut pl, &mut p);
    let _ = pl.ask_recent_art(&p.recent.clone());
    assert!(
        pl.art_asked.is_empty(),
        "the page asked for {:?}",
        pl.art_asked
    );
}
