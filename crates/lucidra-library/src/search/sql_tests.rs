// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::types::Value;

use super::parse;
use super::sql::*;
use crate::db::Root;

fn sql(q: &str) -> Sql {
    compile(&parse(q), &[]).expect(q)
}

/// `?` placeholders in the condition.
fn marks(s: &Sql) -> usize {
    s.cond.matches('?').count()
}

#[test]
fn ac_sr_4_every_value_is_a_parameter_never_part_of_the_text() {
    for q in [
        "wadi rum",
        "year:2024 type:video camera:\"pixel 8\" artist:x album:y lens:z",
        "ext:jpg,png w:>=3440 h:<10 res:>=4k ratio:16:9 size:>1mb duration:<2m",
        "in:\"/pics/2026\" date:2024-06..2024-08 orient:square is:ultrawide",
        "tag:cat -tag:dog is:selfie is:burst is:panorama tag:screenshot",
        "-wadi OR rum -type:raw",
    ] {
        let s = sql(q);
        assert_eq!(marks(&s), s.params.len(), "{q}: {}", s.cond);
    }
}

#[test]
fn ac_sr_4_hostile_text_never_reaches_the_statement() {
    let evil = [
        "'; DROP TABLE assets; --",
        "\" OR 1=1 --",
        "%",
        "_",
        "a%b_c\\",
        "camera:\"x' OR '1'='1\"",
        "ext:jpg') OR 1=1 --",
        "NEAR(a b) AND NOT c",
        "😀 وادي رم \u{200F}\u{202E}",
        "col:*",
        "in:\"/x' OR 1=1 --\"",
    ];
    for q in evil {
        if let Some(s) = compile(&parse(q), &[]) {
            for bad in ["DROP", "OR 1=1", "--", "NEAR", "😀"] {
                assert!(!s.cond.contains(bad), "{q}: {}", s.cond);
            }
            assert_eq!(marks(&s), s.params.len(), "{q}");
        }
    }
}

#[test]
fn ac_sr_2_words_are_quoted_prefix_matches_joined_with_and() {
    let s = sql("wadi rum");
    assert_eq!(s.params, vec![Value::Text("\"wadi\"* AND \"rum\"*".into())]);
    // an embedded quote is doubled, so it cannot end the string
    let s = sql(r#"a"b"#);
    assert_eq!(s.params, vec![Value::Text("\"a\"\"b\"*".into())]);
    let s = sql(r#""wadi rum""#);
    assert_eq!(s.params, vec![Value::Text("\"wadi rum\"*".into())]);
}

#[test]
fn ac_sr_3_a_negated_word_leaves_its_matches_out() {
    let s = sql("-rum");
    assert!(s.cond.contains("NOT IN"), "{}", s.cond);
}

#[test]
fn ac_sr_3_like_values_take_wildcards_literally() {
    let s = sql(r#"camera:"50%_\x""#);
    assert_eq!(s.params, vec![Value::Text("%50\\%\\_\\\\x%".into())]);
    assert!(s.cond.contains("ESCAPE"));
}

#[test]
fn ac_sr_3_in_is_a_root_or_a_byte_range_inside_one() {
    let roots = [Root {
        id: 7,
        path: "/pics".into(),
        added_at: 0,
        last_scan_at: None,
    }];
    let whole = compile(&parse(r#"in:"/pics""#), &roots).unwrap();
    assert_eq!(whole.params, vec![Value::Integer(7)]);
    let sub = compile(&parse(r#"in:"/pics/2026/""#), &roots).unwrap();
    assert_eq!(sub.params.len(), 3);
    #[cfg(unix)]
    assert_eq!(
        sub.params[1..],
        [
            Value::Blob(b"2026/".to_vec()),
            Value::Blob(b"2026\x30".to_vec())
        ]
    );
    let none = compile(&parse(r#"in:"/elsewhere""#), &roots).unwrap();
    assert_eq!(none.cond, "0");
}

#[test]
fn ac_sr_3_res_equal_is_a_class_up_to_the_next() {
    let s = sql("res:1080p");
    assert_eq!(s.params, vec![Value::Real(1920.0), Value::Real(3840.0)]);
    let s = sql("res:8k");
    assert_eq!(s.params, vec![Value::Real(7680.0)]);
}
