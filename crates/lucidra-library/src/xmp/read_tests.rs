use super::*;

#[test]
fn ac_tag_15_b_parses_digikam8_darktable4_lightroom_fixtures() {
    let digikam = include_bytes!("../../tests/fixtures/xmp/digikam8.jpg.xmp");
    let p = parse(digikam).unwrap();
    assert_eq!(p.rating, Some(4));
    assert_eq!(
        p.dc_subject.as_deref(),
        Some(&["Jordan".to_string(), "Wadi Rum".to_string()][..])
    );
    assert_eq!(
        p.lr_hierarchical.as_deref(),
        Some(&["Travel|Jordan".to_string(), "Places|Wadi Rum".to_string()][..])
    );
    assert_eq!(
        p.digikam_tags.as_deref(),
        Some(&["Travel/Jordan".to_string(), "Places/Wadi Rum".to_string()][..])
    );

    let darktable = include_bytes!("../../tests/fixtures/xmp/darktable4.nef.xmp");
    let p = parse(darktable).unwrap();
    assert_eq!(p.rating, Some(3));
    assert_eq!(p.dc_subject.as_deref(), Some(&["Desert".to_string()][..]));
    assert_eq!(
        p.lr_hierarchical.as_deref(),
        Some(&["Nature|Desert".to_string()][..])
    );

    let lr = include_bytes!("../../tests/fixtures/xmp/lightroom_classic.cr3.xmp");
    let p = parse(lr).unwrap();
    assert_eq!(p.rating, Some(5));
    assert_eq!(
        p.dc_subject.as_deref(),
        Some(&["Amman".to_string(), "Night".to_string()][..])
    );
    assert_eq!(
        p.lr_hierarchical.as_deref(),
        Some(&["Cities|Amman".to_string(), "Time|Night".to_string()][..])
    );
}

#[test]
fn ac_tag_14_c_rejects_malformed_xml() {
    assert!(parse(b"<x:xmpmeta><rdf:RDF><unclosed></x:xmpmeta>").is_err());
    assert!(parse(b"not xml at all").is_err());
    assert!(parse(b"\xff\xfe<x/>").is_err());
}

#[test]
fn ac_tag_16_reads_nyra_asset_id_element_and_attribute() {
    let elem = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
            <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description xmlns:nyra="{}">
                    <nyra:AssetId>0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef</nyra:AssetId>
                </rdf:Description>
            </rdf:RDF>
        </x:xmpmeta>"#,
        crate::xmp::NS_NYRA
    );
    assert_eq!(
        parse(elem.as_bytes()).unwrap().asset_id.as_deref(),
        Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
    );

    let attr = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
            <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
                <rdf:Description xmlns:custom="{}" custom:AssetId="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"/>
            </rdf:RDF>
        </x:xmpmeta>"#,
        crate::xmp::NS_NYRA
    );
    assert_eq!(
        parse(attr.as_bytes()).unwrap().asset_id.as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
}

#[test]
fn ac_tag_15_a_detects_rejections_from_darktable_lightroom_or_immich_edits() {
    // Nyra wrote Cat + Dog; darktable removed Cat from dc:subject & lr:hierarchicalSubject
    // (leaving digiKam:TagsList stale) -> Cat must be rejected!
    let edited_by_darktable = ParsedSidecar {
        asset_id: Some("a".repeat(64)),
        rating: None,
        dc_subject: Some(vec!["Dog".into(), "Wadi Rum".into()]),
        lr_hierarchical: Some(vec!["Nyra|Categories|Dog".into(), "Places|Wadi Rum".into()]),
        digikam_tags: Some(vec![
            "Nyra/Categories/Cat".into(),
            "Nyra/Categories/Dog".into(),
        ]),
    };
    let imp = interpret(&edited_by_darktable, true, &["cat", "dog"]);
    assert_eq!(imp.rejected_categories, vec!["cat"]);
    assert!(imp.keywords.contains(&"Wadi Rum".to_string()));
    assert!(imp.keywords.contains(&"Places|Wadi Rum".to_string()));
    assert!(!imp.keywords.contains(&"Dog".to_string()));

    // Immich edited only digiKam:TagsList to remove Dog (leaving dc:subject & lr stale) -> Dog rejected!
    let edited_by_immich = ParsedSidecar {
        asset_id: Some("a".repeat(64)),
        rating: None,
        dc_subject: Some(vec!["Cat".into(), "Dog".into()]),
        lr_hierarchical: Some(vec![
            "Nyra|Categories|Cat".into(),
            "Nyra|Categories|Dog".into(),
        ]),
        digikam_tags: Some(vec!["Nyra/Categories/Cat".into(), "Trip/2026".into()]),
    };
    let imp2 = interpret(&edited_by_immich, true, &["cat", "dog"]);
    assert_eq!(imp2.rejected_categories, vec!["dog"]);
    assert!(imp2.keywords.contains(&"Trip/2026".to_string()));

    // Pre-existing sidecar (nyra_wrote = false) with "Cat" in dc:subject and no Nyra| prefix:
    // imported as external keyword "Cat", NOT rejected!
    let pre = ParsedSidecar {
        asset_id: None,
        rating: Some(4),
        dc_subject: Some(vec!["Cat".into()]),
        lr_hierarchical: None,
        digikam_tags: None,
    };
    let imp3 = interpret(&pre, false, &["cat"]);
    assert!(imp3.rejected_categories.is_empty());
    assert_eq!(imp3.keywords, vec!["Cat".to_string()]);
}
