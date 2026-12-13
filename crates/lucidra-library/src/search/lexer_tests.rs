// SPDX-License-Identifier: GPL-3.0-or-later
use super::lexer::*;

fn terms(s: &str) -> Vec<(bool, Option<String>, String)> {
    lex(s)
        .into_iter()
        .map(|t| match t {
            Tok::Or => (false, Some("OR".into()), String::new()),
            Tok::Term(t) => (t.neg, t.key, t.value),
        })
        .collect()
}

#[test]
fn ac_sr_4_words_tokens_negation_and_or_are_split() {
    let t = terms("wadi -rum year:2024 OR -type:video");
    assert_eq!(t[0], (false, None, "wadi".into()));
    assert_eq!(t[1], (true, None, "rum".into()));
    assert_eq!(t[2], (false, Some("year".into()), "2024".into()));
    assert_eq!(t[3].1.as_deref(), Some("OR"));
    assert_eq!(t[4], (true, Some("type".into()), "video".into()));
}

#[test]
fn ac_sr_4_quotes_make_one_term_and_a_quoted_phrase_is_never_a_token() {
    let t = terms(r#"camera:"pixel 8" "a:b c" in:"D:/My Pics""#);
    assert_eq!(t[0], (false, Some("camera".into()), "pixel 8".into()));
    assert_eq!(t[1], (false, None, "a:b c".into()));
    assert_eq!(t[2], (false, Some("in".into()), "D:/My Pics".into()));
}

#[test]
fn ac_sr_4_an_open_quote_runs_to_the_end_and_a_lone_dash_is_a_word() {
    assert_eq!(terms(r#""never closed"#)[0].2, "never closed");
    assert_eq!(terms("a - b").len(), 3);
    assert!(!terms("- b")[0].0);
}

#[test]
fn ac_sr_4_ratio_keeps_its_own_colon() {
    assert_eq!(terms("ratio:16:9")[0].2, "16:9");
}

#[test]
fn ac_sr_4_controls_and_direction_marks_are_blanks_and_the_work_is_bounded() {
    let t = terms("a\0b\u{200F}year:2024\u{202E}c");
    let words: Vec<_> = t.iter().map(|t| t.2.as_str()).collect();
    assert_eq!(words, ["a", "b", "2024", "c"]);
    assert!(lex(&"word ".repeat(10_000)).len() <= MAX_TERMS);
    assert!(lex(&"x".repeat(10_000)).len() == 1);
}
