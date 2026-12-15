use super::*;

/// AC-MF-2: the six keys make tokens, in any case, with or without quotes.
#[test]
fn ac_mf_2_the_six_keys_make_tokens() {
    for f in Field::ALL {
        let t = format!("{}:abc", f.key());
        assert_eq!(parse_draft(&t), Typed::Token(f, "abc"), "{t}");
    }
    assert_eq!(
        parse_draft("ARTIST:Alan"),
        Typed::Token(Field::Artist, "Alan")
    );
    assert_eq!(
        parse_draft("album:\"Desert Glass\""),
        Typed::Token(Field::Album, "Desert Glass")
    );
    assert_eq!(parse_draft("artist:"), Typed::Token(Field::Artist, ""));
    assert_eq!(
        parse_draft("genre: Rock "),
        Typed::Token(Field::Genre, "Rock")
    );
}

/// AC-MF-2: plain words, unknown keys and a colon inside a word stay words.
#[test]
fn ac_mf_2_everything_else_is_plain_words() {
    assert_eq!(parse_draft("  salt roads "), Typed::Words("salt roads"));
    assert_eq!(parse_draft("http://x"), Typed::Words("http://x"));
    assert_eq!(parse_draft("track:3"), Typed::Words("track:3"));
    assert_eq!(parse_draft(""), Typed::Words(""));
    assert_eq!(parse_draft("على الطريق"), Typed::Words("على الطريق"));
}

/// AC-MF-2 (Arabic): a value in Arabic is a value.
#[test]
fn ac_mf_2_an_arabic_value_is_kept_whole() {
    assert_eq!(
        parse_draft("artist:ليلى حداد"),
        Typed::Token(Field::Artist, "ليلى حداد")
    );
}
