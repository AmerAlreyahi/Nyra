// SPDX-License-Identifier: GPL-3.0-or-later
use super::ast::*;
use super::parse::{days, parse};

fn f(s: &str) -> Filter {
    match parse(s).expr {
        Some(Expr::Filter(f)) => f,
        other => panic!("{s}: {other:?}"),
    }
}

fn is_text(s: &str, words: &[&str]) {
    match parse(s).expr {
        Some(Expr::Text(t)) => assert_eq!(t.words, words, "{s}"),
        other => panic!("{s}: {other:?}"),
    }
}

fn cmp(op: Op, value: f64) -> Cmp {
    Cmp { op, value }
}

#[test]
fn ac_sr_3_type_and_ext() {
    assert_eq!(f("type:video"), Filter::Type(vec![Type::Video]));
    assert_eq!(
        f("type:image,raw,gif,audio"),
        Filter::Type(vec![Type::Image, Type::Raw, Type::Gif, Type::Audio])
    );
    assert_eq!(
        f("ext:PNG,.heic"),
        Filter::Ext(vec!["png".into(), "heic".into()])
    );
}

#[test]
fn ac_sr_3_year_and_date() {
    let y2024 = days(2024, 1, 1) * 86_400;
    assert_eq!(
        f("year:2024"),
        Filter::Date {
            from: Some(y2024),
            to: Some(days(2025, 1, 1) * 86_400)
        }
    );
    assert_eq!(
        f("date:2024-06"),
        Filter::Date {
            from: Some(days(2024, 6, 1) * 86_400),
            to: Some(days(2024, 7, 1) * 86_400)
        }
    );
    assert_eq!(
        f("date:2024-06..2024-08"),
        Filter::Date {
            from: Some(days(2024, 6, 1) * 86_400),
            to: Some(days(2024, 9, 1) * 86_400)
        }
    );
    assert_eq!(
        f("date:2024-12-31"),
        Filter::Date {
            from: Some(days(2024, 12, 31) * 86_400),
            to: Some(days(2025, 1, 1) * 86_400)
        }
    );
    assert_eq!(days(1970, 1, 1), 0);
    assert_eq!(days(2000, 3, 1), 11_017);
}

#[test]
fn ac_sr_3_orient_ratio_and_is() {
    assert_eq!(f("orient:Portrait"), Filter::Orient(Orient::Portrait));
    assert_eq!(f("ratio:>2.2"), Filter::Ratio(cmp(Op::Gt, 2.2)));
    assert_eq!(f("ratio:<1"), Filter::Ratio(cmp(Op::Lt, 1.0)));
    assert_eq!(f("ratio:1"), Filter::Ratio(cmp(Op::Eq, 1.0)));
    match f("ratio:16:9") {
        Filter::Ratio(c) => assert!((c.value - 16.0 / 9.0).abs() < 1e-9 && c.op == Op::Eq),
        o => panic!("{o:?}"),
    }
    assert_eq!(f("is:ultrawide"), Filter::Ratio(cmp(Op::Ge, 2.2)));
    assert_eq!(f("is:superwide"), Filter::Ratio(cmp(Op::Ge, 3.4)));
}

#[test]
fn ac_sr_3_res_w_h() {
    assert_eq!(f("res:>=4k"), Filter::Res(cmp(Op::Ge, 3840.0)));
    assert_eq!(f("res:1080p"), Filter::Res(cmp(Op::Eq, 1920.0)));
    assert_eq!(f("res:<=720p"), Filter::Res(cmp(Op::Le, 1280.0)));
    assert_eq!(f("w:>=3440"), Filter::Width(cmp(Op::Ge, 3440.0)));
    assert_eq!(f("h:600"), Filter::Height(cmp(Op::Eq, 600.0)));
}

#[test]
fn ac_sr_3_words_in_quotes_and_artist_album() {
    assert_eq!(f(r#"camera:"pixel 8""#), Filter::Camera("pixel 8".into()));
    assert_eq!(f(r#"lens:"24-70""#), Filter::Lens("24-70".into()));
    assert_eq!(
        f(r#"in:"D:/Wallpapers""#),
        Filter::In("D:/Wallpapers".into())
    );
    assert_eq!(f("artist:fairuz"), Filter::Artist("fairuz".into()));
    assert_eq!(f("album:trip"), Filter::Album("trip".into()));
}

#[test]
fn ac_sr_3_duration_and_size_have_units() {
    assert_eq!(f("duration:>10m"), Filter::Duration(cmp(Op::Gt, 600_000.0)));
    assert_eq!(f("duration:<30s"), Filter::Duration(cmp(Op::Lt, 30_000.0)));
    assert_eq!(f("duration:2h"), Filter::Duration(cmp(Op::Eq, 7_200_000.0)));
    assert_eq!(
        f("size:>500mb"),
        Filter::Size(cmp(Op::Gt, 500.0 * 1_048_576.0))
    );
    assert_eq!(f("size:<2kb"), Filter::Size(cmp(Op::Lt, 2048.0)));
    assert_eq!(f("size:1gb"), Filter::Size(cmp(Op::Eq, 1_073_741_824.0)));
}

#[test]
fn ac_sr_3_negation_or_and_the_default_and() {
    assert_eq!(
        parse("-type:video").expr,
        Some(Expr::Not(Box::new(Expr::Filter(Filter::Type(vec![
            Type::Video
        ])))))
    );
    assert!(matches!(parse("a b").expr, Some(Expr::And(v)) if v.len() == 2));
    // AND binds tighter than OR
    match parse("a b OR c").expr {
        Some(Expr::Or(v)) => {
            assert!(matches!(&v[0], Expr::And(a) if a.len() == 2));
            assert!(matches!(&v[1], Expr::Text(_)));
        }
        o => panic!("{o:?}"),
    }
    assert!(matches!(parse("-rum").expr, Some(Expr::Not(_))));
    // a stray OR is nothing
    is_text("OR rum OR", &["rum"]);
}

#[test]
fn ac_sr_3_unknown_tokens_and_unreadable_values_are_text() {
    is_text("foo:bar", &["foo:bar"]);
    is_text("tag:wall", &["tag:wall"]);
    is_text("is:fav", &["is:fav"]);
    is_text("year:abc", &["year:abc"]);
    is_text("year:20245", &["year:20245"]);
    is_text("date:2024-13", &["date:2024-13"]);
    is_text("date:2024-02-31", &["date:2024-02-31"]);
    is_text("type:vidio", &["type:vidio"]);
    is_text("res:9k", &["res:9k"]);
    is_text("duration:>abc", &["duration:>abc"]);
    is_text("size:inf", &["size:inf"]);
    is_text("ratio:16:0", &["ratio:16:0"]);
    is_text("w:-3", &["w:-3"]);
    is_text("12:30", &["12:30"]);
}

#[test]
fn ac_sr_2_words_are_words_and_a_phrase_keeps_its_words() {
    is_text("wadi", &["wadi"]);
    is_text("IMG_2024.jpg", &["IMG_2024.jpg"]);
    is_text(r#""wadi rum""#, &["wadi", "rum"]);
    is_text("وادي", &["وادي"]);
}

#[test]
fn ac_sr_4_nothing_to_match_is_no_expression() {
    for s in [
        "", "   ", "%", "--", "\0", "_ _ _", "-", "OR", "\u{200F}", "\"\"", "- -",
    ] {
        assert_eq!(parse(s).expr, None, "{s:?}");
    }
}

/// AC-SA2-5: the words the search window's "Type to filter" list teaches are the parser's own.
#[test]
fn ac_sa2_5_the_typed_filters_of_the_search_window_parse() {
    assert_eq!(f("folder:Japanese"), Filter::In("Japanese".into()));
    assert_eq!(f("is:favorite"), Filter::Is(Flag::Favorite));
    assert_eq!(f("is:screenshot"), Filter::Is(Flag::Screenshot));
    assert_eq!(
        f("artist:\"Leo Rojas\""),
        Filter::Artist("Leo Rojas".into())
    );
    assert_eq!(
        f("year:2020..2023"),
        Filter::Date {
            from: Some(days(2020, 1, 1) * 86_400),
            to: Some(days(2024, 1, 1) * 86_400)
        }
    );
    // (a range of anything but years is `date:`'s: here it is text)
    is_text("year:2020-06..2023", &["year:2020-06..2023"]);
}

#[test]
fn ac_tag_2_a_tag_and_is_tokens() {
    assert_eq!(f("tag:cat"), Filter::Tag("cat".into()));
    assert_eq!(f("tag:Cat"), Filter::Tag("cat".into()));
    assert_eq!(f("tag:قطة"), Filter::Tag("cat".into()));
    assert_eq!(
        parse("tag:ultrawide").expr,
        Some(Expr::And(vec![
            Expr::Filter(Filter::Ratio(cmp(Op::Ge, 2.2))),
            Expr::Filter(Filter::Ratio(cmp(Op::Lt, 3.4))),
        ]))
    );
    assert_eq!(
        parse("tag:screenshot").expr,
        Some(Expr::Or(vec![
            Expr::Filter(Filter::Is(Flag::Screenshot)),
            Expr::Filter(Filter::Tag("screenshot".into())),
        ]))
    );
    assert_eq!(
        parse("tag:selfie").expr,
        Some(Expr::Or(vec![
            Expr::Filter(Filter::Is(Flag::Selfie)),
            Expr::Filter(Filter::Tag("selfie".into())),
        ]))
    );
    assert_eq!(f("is:selfie"), Filter::Is(Flag::Selfie));
    assert_eq!(f("is:burst"), Filter::Is(Flag::Burst));
    assert_eq!(f("is:panorama"), Filter::Is(Flag::Panorama));
    assert_eq!(
        parse("-tag:cat").expr,
        Some(Expr::Not(Box::new(Expr::Filter(Filter::Tag("cat".into())))))
    );
    is_text("tag:does_not_exist", &["tag:does_not_exist"]);
}
