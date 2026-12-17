use std::sync::Arc;

use iced::Task;
use lucidra_library::Catalog;

use crate::music_filter::fixture;
use crate::music_filter::{Field, Msg, State, Suggest};
use crate::music_filter::{Filter, Shown, Typed, parse_draft, run};

fn setup() -> (State, Arc<Catalog>) {
    (State::default(), Arc::new(fixture::catalog()))
}

/// Runs what the worker would and delivers its answer (the task itself needs iced's runtime).
fn settle(s: &mut State, cat: &Arc<Catalog>) {
    let want = match parse_draft(&s.draft) {
        Typed::Token(f, _) => Some(f),
        Typed::Words(_) => s.open,
    };
    let a = Arc::new(run(&s.filter, cat, want));
    let _ = s.update(Msg::Done(s.asked(), Some(a)), Some(cat));
}

fn typed(s: &mut State, cat: &Arc<Catalog>, text: &str) {
    let _ = s.update(Msg::Draft(text.into()), Some(cat));
    settle(s, cat);
}

fn shown(s: &State) -> usize {
    Shown::new(s.hits.as_ref().map(|a| a.hits.as_slice()), 8).len()
}

/// AC-MF-1: a chip opens its checklist; ticking values filters; the chip shows its picks; ✕
/// removes; Clear all resets.
#[test]
fn ac_mf_1_chips_open_tick_remove_and_clear() {
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Open(Field::Artist), Some(&cat));
    settle(&mut s, &cat);
    assert_eq!(s.open, Some(Field::Artist));
    let f = s.facet.clone().expect("the checklist's values");
    assert_eq!((f.field, f.rows.len()), (Field::Artist, 3));
    let _ = s.update(Msg::Toggle(Field::Artist, "Nour Khalil".into()), Some(&cat));
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 3);
    let _ = s.update(
        Msg::Toggle(Field::Artist, "The Amman Session".into()),
        Some(&cat),
    );
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 4);
    assert_eq!(
        s.open,
        Some(Field::Artist),
        "the checklist stays open for more ticks"
    );
    let _ = s.update(Msg::Open(Field::Artist), Some(&cat));
    assert_eq!(s.open, None, "the chip again closes it");
    let _ = s.update(Msg::Remove(Field::Artist), Some(&cat));
    settle(&mut s, &cat);
    assert!(s.filter.is_empty() && s.hits.is_none());
    let _ = s.update(Msg::Toggle(Field::Genre, "Jazz".into()), Some(&cat));
    let _ = s.update(Msg::Toggle(Field::Year, "2005".into()), Some(&cat));
    let _ = s.update(Msg::Clear, Some(&cat));
    assert!(s.filter.is_empty() && s.draft.is_empty() && s.hits.is_none());
}

/// AC-MF-1: counts follow the other filters, in the answer the open chip gets.
#[test]
fn ac_mf_1_the_open_checklist_counts_under_the_other_filters() {
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Toggle(Field::Format, "flac".into()), Some(&cat));
    let _ = s.update(Msg::Open(Field::Genre), Some(&cat));
    settle(&mut s, &cat);
    let rows: Vec<_> = s
        .facet
        .unwrap()
        .rows
        .into_iter()
        .map(|(v, n)| (v.to_string(), n))
        .collect();
    assert_eq!(rows, [("Folk".to_string(), 2), ("طرب".to_string(), 1)]);
}

/// AC-MF-2: `artist:` and a part of a value suggest values with counts, most songs first.
#[test]
fn ac_mf_2_a_token_in_the_making_suggests_values_with_counts() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "artist:");
    let Suggest::Values(Field::Artist, rows) = s.suggest() else {
        panic!("{:?}", s.suggest())
    };
    assert_eq!(rows[0], ("Nour Khalil".into(), 3));
    typed(&mut s, &cat, "artist:amman");
    assert_eq!(
        s.suggest(),
        Suggest::Values(Field::Artist, vec![("The Amman Session".into(), 1)])
    );
    typed(&mut s, &cat, "artist:ليلى");
    assert_eq!(
        s.suggest(),
        Suggest::Values(Field::Artist, vec![("ليلى حداد".into(), 2)])
    );
}

/// AC-MF-2: the start of a key suggests the key; unknown text suggests nothing.
#[test]
fn ac_mf_2_the_start_of_a_key_suggests_it() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "ar");
    assert_eq!(s.suggest(), Suggest::Keys(vec![Field::Artist]));
    typed(&mut s, &cat, "a");
    assert_eq!(
        s.suggest(),
        Suggest::Keys(vec![Field::Artist, Field::Album])
    );
    typed(&mut s, &cat, "zzz");
    assert_eq!(s.suggest(), Suggest::None);
    let _ = s.update(Msg::Complete(Field::Genre), Some(&cat));
    assert_eq!(s.draft, "genre:");
}

/// AC-MF-2: Enter makes a token (the top suggestion when the text is not a whole value), the
/// token is the Artist chip's pick, the box empties, and Backspace in the empty box removes
/// the last one.
#[test]
fn ac_mf_2_enter_makes_a_token_and_backspace_removes_the_last() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "artist:nour");
    let _ = s.update(Msg::Enter, Some(&cat));
    assert_eq!(s.filter.picks, [(Field::Artist, "Nour Khalil".into())]);
    assert!(s.draft.is_empty());
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 3);
    typed(&mut s, &cat, "year:1990-1999");
    let _ = s.update(Msg::Enter, Some(&cat));
    settle(&mut s, &cat);
    assert_eq!(s.filter.picks.len(), 2);
    assert_eq!(shown(&s), 3);
    // Backspace in an empty box sends the empty text again
    let _ = s.update(Msg::Draft(String::new()), Some(&cat));
    settle(&mut s, &cat);
    assert_eq!(s.filter.picks, [(Field::Artist, "Nour Khalil".into())]);
    let _ = s.update(Msg::Draft(String::new()), Some(&cat));
    settle(&mut s, &cat);
    assert!(s.filter.is_empty() && s.hits.is_none());
    let _ = s.update(Msg::Draft(String::new()), Some(&cat));
    assert!(s.filter.is_empty(), "nothing left to remove");
}

/// AC-MF-2: a token that is not a value is kept as typed (it finds nothing, and the chip says so).
#[test]
fn ac_mf_2_a_token_not_in_the_list_is_kept_as_typed() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "genre:polka");
    let _ = s.update(Msg::Enter, Some(&cat));
    assert_eq!(s.filter.picks, [(Field::Genre, "polka".into())]);
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 0);
    typed(&mut s, &cat, "genre:");
    let _ = s.update(Msg::Enter, Some(&cat));
    assert_eq!(s.filter.picks.len(), 1, "an empty token is no token");
}

/// AC-MF-2: plain words still search names while typing; a token in the making is not words.
#[test]
fn ac_mf_2_plain_words_filter_as_typed() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "salt");
    assert_eq!((s.filter.words.as_str(), shown(&s)), ("salt", 1));
    typed(&mut s, &cat, "artist:no");
    assert!(
        s.filter.words.is_empty(),
        "a token in the making is not a word"
    );
    typed(&mut s, &cat, "");
    assert!(s.filter.is_empty() && s.hits.is_none());
}

/// AC-MF-2: a typed token and the chip are one pick (a token ticked in the checklist is the
/// typed one, and the other way round).
#[test]
fn ac_mf_2_tokens_and_chips_are_the_same_state() {
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Toggle(Field::Genre, "Folk".into()), Some(&cat));
    typed(&mut s, &cat, "genre:folk");
    let _ = s.update(Msg::Enter, Some(&cat));
    assert_eq!(s.filter.picks.len(), 1, "the same pick is not made twice");
    let _ = s.update(Msg::Pick(Field::Genre, "Jazz".into()), Some(&cat));
    assert!(s.filter.has(Field::Genre, "Jazz") && s.filter.has(Field::Genre, "Folk"));
}

/// AC-MF-4: the list keeps the last answer until the new one comes; an answer of an older
/// question is dropped.
#[test]
fn ac_mf_4_the_last_answer_stays_and_stale_answers_are_dropped() {
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Toggle(Field::Artist, "Nour Khalil".into()), Some(&cat));
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 3);
    let old = s.asked();
    let _ = s.update(Msg::Toggle(Field::Genre, "Jazz".into()), Some(&cat));
    assert_eq!(shown(&s), 3, "the last answer shows until the new one");
    let stale = Arc::new(run(&Filter::default(), &cat, None));
    let _ = s.update(Msg::Done(old, Some(stale)), Some(&cat));
    assert_eq!(shown(&s), 3, "an older answer is dropped");
    settle(&mut s, &cat);
    assert_eq!(shown(&s), 0);
    assert!(
        s.take_rewind() && !s.take_rewind(),
        "the list goes back to its top, once"
    );
}

/// AC-MF-3: nothing is remembered: a new state is unfiltered.
#[test]
fn ac_mf_3_a_fresh_state_shows_everything() {
    let s = State::default();
    assert!(s.filter.is_empty() && s.hits.is_none() && s.draft.is_empty() && s.open.is_none());
    let _: Task<Msg> = Task::none();
}

/// Esc closes the checklist, then empties a token in the making, then is not ours.
#[test]
fn ac_mf_1_escape_closes_the_checklist_then_the_suggestions() {
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Open(Field::Year), Some(&cat));
    assert!(s.escape() && s.open.is_none());
    typed(&mut s, &cat, "year:19");
    assert!(s.escape() && s.draft.is_empty());
    assert!(!s.escape());
}

/// AC-MF-5: a range of years typed is offered as one row with its songs.
#[test]
fn ac_mf_5_a_typed_year_range_is_offered_with_its_count() {
    let (mut s, cat) = setup();
    typed(&mut s, &cat, "year:1990-1999");
    let Suggest::Values(Field::Year, rows) = s.suggest() else {
        panic!()
    };
    assert_eq!(rows[0], ("1990-1999".into(), 3));
}

/// AC-FD-5: a list that opens drops (the frame clock is wanted while it moves, and only then); a
/// press on another chip starts the NEW list's drop; a closed list has none.
#[test]
fn ac_fd_5_a_list_drops_when_it_opens_and_no_clock_runs_otherwise() {
    use std::time::{Duration, Instant};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let (mut s, cat) = setup();
    let t0 = Instant::now();
    assert!(!s.dropping(t0), "nothing open, nothing moving");
    let _ = s.update(Msg::Open(Field::Folder), Some(&cat));
    s.restart_drop(t0);
    assert!(s.dropping(t0 + Duration::from_millis(40)), "the drop moves");
    assert!(
        !s.dropping(t0 + Duration::from_secs(3)),
        "settled: no frames asked"
    );
    // (switching: the new list starts from closed, the old one's drop is not carried over)
    let _ = s.update(Msg::Open(Field::Artist), Some(&cat));
    assert_eq!(s.drop().value(), Some(&Field::Artist));
    assert!(s.dropping(Instant::now()), "the new list drops");
    let _ = s.update(Msg::Close, Some(&cat));
    assert!(s.drop().value().is_none() && !s.dropping(Instant::now()));
}

/// AC-FD-5: under reduced motion the list is in place at once (no slide, no clock).
#[test]
fn ac_fd_5_reduced_motion_has_no_drop() {
    lucidra_kit::motion::set_reduced(true);
    let (mut s, cat) = setup();
    let _ = s.update(Msg::Open(Field::Genre), Some(&cat));
    let moving = s.dropping(std::time::Instant::now());
    lucidra_kit::motion::set_reduced(false);
    assert!(!moving);
}
