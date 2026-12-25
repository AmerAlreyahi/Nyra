use lucidra_library::Catalog;

use crate::music_filter::fixture;
use crate::music_filter::*;

fn pick(picks: &[(Field, &str)]) -> Filter {
    Filter {
        words: String::new(),
        picks: picks.iter().map(|(f, v)| (*f, (*v).into())).collect(),
        hearts: false,
        ..Filter::default()
    }
}

fn words(w: &str) -> Filter {
    Filter {
        words: w.into(),
        ..Filter::default()
    }
}

/// The titles of the songs `f` lets through.
fn titles(cat: &Catalog, f: &Filter) -> Vec<String> {
    apply(f, cat)
        .into_iter()
        .map(|i| {
            let s = &cat.songs[i as usize];
            s.title.as_deref().map_or_else(
                || {
                    cat.items[s.item as usize]
                        .name
                        .to_string_lossy()
                        .into_owned()
                },
                str::to_string,
            )
        })
        .collect()
}

fn rows(f: &Facet) -> Vec<(&str, u32)> {
    f.rows.iter().map(|(v, n)| (&**v, *n)).collect()
}

/// AC-MF-1: no filter lets everything through; one pick narrows; case is ignored.
#[test]
fn ac_mf_1_a_pick_narrows_and_case_is_ignored() {
    let cat = fixture::catalog();
    assert_eq!(apply(&Filter::default(), &cat).len(), 8);
    assert_eq!(
        apply(&pick(&[(Field::Artist, "nour khalil")]), &cat),
        [0, 1, 2]
    );
    assert_eq!(apply(&pick(&[(Field::Genre, "JAZZ")]), &cat), [3]);
    assert_eq!(apply(&pick(&[(Field::Album, "Rainbow Street")]), &cat), [2]);
}

/// AC-MF-1: several values of one field are alternatives; different fields all apply.
#[test]
fn ac_mf_1_values_of_a_field_are_alternatives_and_fields_are_all() {
    let cat = fixture::catalog();
    let two = pick(&[
        (Field::Artist, "Nour Khalil"),
        (Field::Artist, "The Amman Session"),
    ]);
    assert_eq!(apply(&two, &cat), [0, 1, 2, 3]);
    let and = pick(&[(Field::Artist, "Nour Khalil"), (Field::Format, "mp3")]);
    assert_eq!(apply(&and, &cat), [2]);
    let none = pick(&[(Field::Artist, "Nour Khalil"), (Field::Genre, "Jazz")]);
    assert!(apply(&none, &cat).is_empty());
}

/// AC-MF-1: Format is the file's extension, in any case.
#[test]
fn ac_mf_1_format_is_the_extension() {
    let cat = fixture::catalog();
    assert_eq!(apply(&pick(&[(Field::Format, "FLAC")]), &cat), [0, 1, 4, 7]);
    assert_eq!(apply(&pick(&[(Field::Format, "m4a")]), &cat), [5]);
}

/// AC-MF-1: Folder names the folder by its path under the library folder.
#[test]
fn ac_mf_1_folder_is_the_path_under_the_library_folder() {
    let cat = fixture::catalog();
    assert_eq!(
        apply(&pick(&[(Field::Folder, "Nour Khalil/Desert Glass")]), &cat),
        [0, 1]
    );
    assert_eq!(apply(&pick(&[(Field::Folder, "amman")]), &cat), [3]);
    // (a folder's name alone is not its path)
    assert!(apply(&pick(&[(Field::Folder, "Desert Glass")]), &cat).is_empty());
}

/// AC-MF-1: counts reflect the other active filters, not the field's own picks.
#[test]
fn ac_mf_1_counts_reflect_the_other_filters() {
    let cat = fixture::catalog();
    let all = facet(&Filter::default(), &cat, Field::Genre);
    assert_eq!(rows(&all), [("Folk", 3), ("Jazz", 1), ("طرب", 2)]);
    // Format = FLAC: the genres of FLAC songs only
    let flac = pick(&[(Field::Format, "flac")]);
    assert_eq!(
        rows(&facet(&flac, &cat, Field::Genre)),
        [("Folk", 2), ("طرب", 1)]
    );
    // a pick in the field itself does not hide the others of that field
    let folk = pick(&[(Field::Genre, "Folk")]);
    assert_eq!(rows(&facet(&folk, &cat, Field::Genre)), rows(&all));
    // and the other field's counts follow it
    assert_eq!(
        rows(&facet(&folk, &cat, Field::Artist)),
        [("Nour Khalil", 3)]
    );
}

/// AC-MF-5 (Arabic values): tags in Arabic pick, count and sort as written.
#[test]
fn ac_mf_5_arabic_tag_values_work() {
    let cat = fixture::catalog();
    assert_eq!(apply(&pick(&[(Field::Artist, "ليلى حداد")]), &cat), [4, 5]);
    assert_eq!(apply(&pick(&[(Field::Album, "أغاني الصيف")]), &cat), [4, 5]);
    assert_eq!(apply(&pick(&[(Field::Genre, "طرب")]), &cat), [4, 5]);
    assert_eq!(
        apply(&pick(&[(Field::Folder, "ليلى حداد/أغاني الصيف")]), &cat),
        [4, 5]
    );
    let artists = facet(&Filter::default(), &cat, Field::Artist);
    assert!(rows(&artists).contains(&("ليلى حداد", 2)));
}

/// AC-MF-2: plain words search the title, artist, album and file name; several words all apply.
#[test]
fn ac_mf_2_words_search_names() {
    let cat = fixture::catalog();
    assert_eq!(titles(&cat, &words("salt")), ["Salt Roads"]);
    assert_eq!(apply(&words("khalil"), &cat), [0, 1, 2], "artist");
    assert_eq!(apply(&words("rainbow"), &cat), [2], "album");
    assert_eq!(apply(&words("voice-memo"), &cat), [6], "file name");
    assert_eq!(
        apply(&words("DESERT dana"), &cat),
        [1],
        "all words, any case"
    );
    assert!(apply(&words("desert jazz"), &cat).is_empty());
    assert_eq!(apply(&words("  salt   "), &cat), [0], "blanks around");
}

/// AC-MF-2 and AC-MF-5: Arabic words search Arabic names.
#[test]
fn ac_mf_5_arabic_words_search_arabic_names() {
    let cat = fixture::catalog();
    assert_eq!(apply(&words("الطريق"), &cat), [4]);
    assert_eq!(apply(&words("حداد"), &cat), [4, 5]);
    assert_eq!(apply(&words("حداد الليل"), &cat), [5]);
}

/// AC-MF-2: words and picks apply together.
#[test]
fn ac_mf_2_words_and_picks_apply_together() {
    let cat = fixture::catalog();
    let mut f = pick(&[(Field::Artist, "Nour Khalil")]);
    f.words = "dana".into();
    assert_eq!(apply(&f, &cat), [1]);
}

/// AC-MF-5: a folder with no tags is still a folder: its songs are found by it and by their
/// names, are left out by a pick on a tag, and show when only the other fields are filtered.
#[test]
fn ac_mf_5_a_folder_without_tags_works() {
    let cat = fixture::catalog();
    assert_eq!(apply(&pick(&[(Field::Folder, "Recordings")]), &cat), [6, 7]);
    assert_eq!(
        apply(
            &pick(&[(Field::Format, "mp3"), (Field::Folder, "Recordings")]),
            &cat
        ),
        [6]
    );
    assert!(
        apply(
            &pick(&[
                (Field::Artist, "Nour Khalil"),
                (Field::Folder, "Recordings")
            ]),
            &cat
        )
        .is_empty()
    );
    assert_eq!(apply(&words("track"), &cat), [7]);
    // they are in the Folder and Format lists, in no Artist / Album / Genre / Year row
    let folders = facet(&Filter::default(), &cat, Field::Folder);
    assert!(rows(&folders).contains(&("Recordings", 2)));
    let artists = facet(&Filter::default(), &cat, Field::Artist);
    assert_eq!(rows(&artists).iter().map(|r| r.1).sum::<u32>(), 6);
    let years = facet(&Filter::default(), &cat, Field::Year);
    assert_eq!(rows(&years).iter().map(|r| r.1).sum::<u32>(), 6);
}

/// AC-MF-5: years as one year, as ranges (inclusive, open ended) and a mix; an unreadable year
/// pick matches nothing, and a song with no year is in no range.
#[test]
fn ac_mf_5_year_ranges() {
    let cat = fixture::catalog();
    assert_eq!(apply(&pick(&[(Field::Year, "1994")]), &cat), [0, 1]);
    assert_eq!(apply(&pick(&[(Field::Year, "1990-1999")]), &cat), [0, 1, 2]);
    assert_eq!(
        apply(&pick(&[(Field::Year, "1987..1994")]), &cat),
        [0, 1, 4, 5]
    );
    assert_eq!(apply(&pick(&[(Field::Year, "2000-")]), &cat), [3]);
    assert_eq!(apply(&pick(&[(Field::Year, "-1990")]), &cat), [4, 5]);
    assert_eq!(
        apply(&pick(&[(Field::Year, "1987"), (Field::Year, "2005")]), &cat),
        [3, 4, 5]
    );
    assert!(apply(&pick(&[(Field::Year, "soon")]), &cat).is_empty());
    assert!(
        apply(&pick(&[(Field::Year, "-2100")]), &cat).len() == 6,
        "a range up to a year that has none yet is every dated song"
    );
    let years = facet(&Filter::default(), &cat, Field::Year);
    assert_eq!(
        rows(&years),
        [("2005", 1), ("1999", 1), ("1994", 2), ("1987", 2)]
    );
}

/// AC-MF-3: the list a view shows is every song, or the answer's; a song a newer catalog dropped
/// is skipped; rows and songs map both ways.
#[test]
fn ac_mf_3_shown_maps_rows_to_songs() {
    let all = Shown::new(None, 8);
    assert_eq!(
        (all.len(), all.song(3), all.song(8), all.filtered()),
        (8, Some(3), None, false)
    );
    let hits = [1u32, 4, 5, 90];
    let some = Shown::new(Some(&hits), 8);
    assert_eq!((some.len(), some.filtered()), (4, true));
    assert_eq!(
        (some.song(1), some.song(3), some.song(4)),
        (Some(4), None, None)
    );
    assert_eq!((some.row_of(5), some.row_of(2)), (Some(2), None));
    assert!(Shown::new(Some(&[]), 8).is_empty());
}

/// The filter's own edits: toggle, remove a field, clear, without.
#[test]
fn ac_mf_1_a_filter_edits() {
    let mut f = Filter::default();
    assert!(f.is_empty());
    f.toggle(Field::Artist, "A");
    f.toggle(Field::Artist, "B");
    f.toggle(Field::Year, "1999");
    assert_eq!(f.of(Field::Artist).collect::<Vec<_>>(), ["A", "B"]);
    f.toggle(Field::Artist, "A");
    assert_eq!(f.of(Field::Artist).collect::<Vec<_>>(), ["B"]);
    assert_eq!(f.without(Field::Artist).picks.len(), 1);
    f.remove(Field::Artist);
    assert_eq!(f.picks.len(), 1);
    f.words = "x".into();
    f.clear();
    assert!(f.is_empty());
    assert!(
        Filter {
            words: "  ".into(),
            ..Filter::default()
        }
        .is_empty(),
        "blanks are no words"
    );
}
