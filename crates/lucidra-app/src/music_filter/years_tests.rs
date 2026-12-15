use super::Span;

fn span(a: u16, b: u16) -> Option<Span> {
    Some(Span { from: a, to: b })
}

/// AC-MF-5: year ranges, as ticked or typed.
#[test]
fn ac_mf_5_year_ranges_parse() {
    assert_eq!(Span::parse("1994"), span(1994, 1994));
    assert_eq!(Span::parse("1990-1999"), span(1990, 1999));
    assert_eq!(Span::parse(" 1990 .. 1999 "), span(1990, 1999));
    assert_eq!(Span::parse("1999-1990"), span(1990, 1999), "turned round");
    assert_eq!(Span::parse("2000-"), span(2000, 9999));
    assert_eq!(Span::parse("-1979"), span(1, 1979));
    for bad in [
        "", "-", "..", "abc", "0", "10000", "19x4", "١٩٩٤", "1990-abc",
    ] {
        assert_eq!(Span::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn ac_mf_5_a_span_has_its_ends_and_never_an_unknown_year() {
    let s = Span::parse("1990-1999").unwrap();
    assert!(s.has(1990) && s.has(1999) && !s.has(1989) && !s.has(2000));
    assert!(!Span::parse("-1999").unwrap().has(0), "year 0 is none");
}
