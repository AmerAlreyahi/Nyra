// SPDX-License-Identifier: GPL-3.0-or-later
//! Streaming XMP sidecar writer and atomic file replacement (`quick-xml`, AC-TAG-14).
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use quick_xml::NsReader;
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::name::{Namespace, ResolveResult};

use super::read::{self, ParseError};
use super::{HIER_PREFIX_DK, HIER_PREFIX_LR, NS_DC, NS_DIGIKAM, NS_LR, NS_NYRA, NS_RDF, NS_X};

static TMP_SEQ: AtomicU32 = AtomicU32::new(0);

/// Escapes `/` in a `digiKam:TagsList` segment if a category name ever contains one.
fn escape_dk_leaf(leaf: &str) -> String {
    leaf.replace('/', "\\/")
}

/// Renders a minimal XMP packet for a photo with no existing `.xmp` sidecar (AC-TAG-14b).
pub fn render_new(asset_id_hex: &str, categories_en: &[&str]) -> Vec<u8> {
    let mut w = Writer::new_with_indent(Cursor::new(Vec::with_capacity(1024)), b' ', 2);
    let _ = w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)));

    let mut xmpmeta = BytesStart::new("x:xmpmeta");
    xmpmeta.push_attribute(("xmlns:x", NS_X));
    xmpmeta.push_attribute(("x:xmptk", "Nyra"));
    let _ = w.write_event(Event::Start(xmpmeta));

    let mut rdf = BytesStart::new("rdf:RDF");
    rdf.push_attribute(("xmlns:rdf", NS_RDF));
    let _ = w.write_event(Event::Start(rdf));

    let mut desc = BytesStart::new("rdf:Description");
    desc.push_attribute(("rdf:about", ""));
    desc.push_attribute(("xmlns:dc", NS_DC));
    desc.push_attribute(("xmlns:lr", NS_LR));
    desc.push_attribute(("xmlns:digiKam", NS_DIGIKAM));
    desc.push_attribute(("xmlns:nyra", NS_NYRA));
    let _ = w.write_event(Event::Start(desc));

    write_simple(&mut w, "nyra:AssetId", asset_id_hex);
    if !categories_en.is_empty() {
        write_bag(
            &mut w,
            "dc:subject",
            "rdf",
            "rdf:Bag",
            categories_en.iter().copied(),
        );
        let lr_items: Vec<String> = categories_en
            .iter()
            .map(|c| format!("{HIER_PREFIX_LR}{c}"))
            .collect();
        write_bag(
            &mut w,
            "lr:hierarchicalSubject",
            "rdf",
            "rdf:Bag",
            lr_items.iter().map(String::as_str),
        );
        let dk_items: Vec<String> = categories_en
            .iter()
            .map(|c| format!("{HIER_PREFIX_DK}{}", escape_dk_leaf(c)))
            .collect();
        write_bag(
            &mut w,
            "digiKam:TagsList",
            "rdf",
            "rdf:Seq",
            dk_items.iter().map(String::as_str),
        );
    }

    let _ = w.write_event(Event::End(BytesEnd::new("rdf:Description")));
    let _ = w.write_event(Event::End(BytesEnd::new("rdf:RDF")));
    let _ = w.write_event(Event::End(BytesEnd::new("x:xmpmeta")));
    let mut out = w.into_inner().into_inner();
    out.push(b'\n');
    out
}

fn write_simple(w: &mut Writer<Cursor<Vec<u8>>>, tag: &str, value: &str) {
    let _ = w.write_event(Event::Start(BytesStart::new(tag)));
    let _ = w.write_event(Event::Text(BytesText::new(value)));
    let _ = w.write_event(Event::End(BytesEnd::new(tag)));
}

fn write_bag<'a>(
    w: &mut Writer<Cursor<Vec<u8>>>,
    outer: &str,
    rdf_prefix: &str,
    container: &str,
    items: impl Iterator<Item = &'a str>,
) {
    let li_name = format!("{rdf_prefix}:li");
    let _ = w.write_event(Event::Start(BytesStart::new(outer)));
    let _ = w.write_event(Event::Start(BytesStart::new(container)));
    for item in items {
        let _ = w.write_event(Event::Start(BytesStart::new(li_name.as_str())));
        let _ = w.write_event(Event::Text(BytesText::new(item)));
        let _ = w.write_event(Event::End(BytesEnd::new(li_name.as_str())));
    }
    let _ = w.write_event(Event::End(BytesEnd::new(container)));
    let _ = w.write_event(Event::End(BytesEnd::new(outer)));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RewriteBag {
    DcSubject,
    LrHierarchical,
    DigikamTags,
}

/// Rewrites an existing valid XMP packet via streaming `quick-xml` copy, preserving all
/// non-Nyra elements and attributes while updating `nyra:AssetId` and Nyra-managed keywords
/// (AC-TAG-14c).
pub fn rewrite_existing(
    existing: &[u8],
    asset_id_hex: &str,
    categories_en: &[&str],
    known_nyra_leaves: &[&str],
) -> Result<Vec<u8>, ParseError> {
    let parsed = read::parse(existing)?;
    let text = std::str::from_utf8(existing).map_err(|_| ParseError::NotUtf8)?;

    let mut nyra_leaves: BTreeSet<String> =
        known_nyra_leaves.iter().map(|s| (*s).to_string()).collect();
    for &c in categories_en {
        nyra_leaves.insert(c.to_string());
    }
    if let Some(lr) = &parsed.lr_hierarchical {
        for item in lr {
            if let Some(leaf) = item.strip_prefix(HIER_PREFIX_LR) {
                nyra_leaves.insert(leaf.to_string());
            }
        }
    }
    if let Some(dk) = &parsed.digikam_tags {
        for item in dk {
            if let Some(leaf) = item.strip_prefix(HIER_PREFIX_DK) {
                nyra_leaves.insert(leaf.replace("\\/", "/"));
            }
        }
    }

    let mut reader = NsReader::from_str(text);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;

    let mut writer = Writer::new(Cursor::new(Vec::with_capacity(existing.len() + 256)));
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut ns_stack: Vec<(usize, String, String)> = Vec::new();

    let mut primary_desc_depth: Option<usize> = None;
    let mut saw_primary_desc = false;
    let mut wrote_asset_id_attr = false;
    let mut wrote_asset_id_elem = false;
    let mut wrote_dc = false;
    let mut wrote_lr = false;
    let mut wrote_dk = false;

    let mut in_asset_id_depth: Option<usize> = None;
    let mut bag: Option<(RewriteBag, usize, String, String, Vec<String>)> = None;
    let mut li_depth: Option<usize> = None;
    let mut li_text = String::new();

    loop {
        match reader.read_resolved_event_into(&mut buf) {
            Ok((ns, Event::Start(e))) => {
                record_ns(&e, depth, &mut ns_stack);
                let local = e.local_name();
                let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
                let is_rdf = ns == ResolveResult::Bound(Namespace(NS_RDF.as_bytes()));

                if !saw_primary_desc && is_rdf && local_s == "Description" {
                    saw_primary_desc = true;
                    primary_desc_depth = Some(depth);
                    let updated = update_desc_attrs(
                        &reader,
                        &e,
                        &ns_stack,
                        asset_id_hex,
                        !categories_en.is_empty(),
                        &mut wrote_asset_id_attr,
                    )?;
                    writer
                        .write_event(Event::Start(updated))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    depth += 1;
                    buf.clear();
                    continue;
                }

                if in_asset_id_depth.is_none()
                    && ns == ResolveResult::Bound(Namespace(NS_NYRA.as_bytes()))
                    && local_s == "AssetId"
                {
                    in_asset_id_depth = Some(depth);
                    wrote_asset_id_elem = true;
                    writer
                        .write_event(Event::Start(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    writer
                        .write_event(Event::Text(BytesText::new(asset_id_hex)))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    depth += 1;
                    buf.clear();
                    continue;
                }

                if bag.is_none()
                    && let Some(kind) = match_bag(ns, local_s)
                {
                    let qname = std::str::from_utf8(e.name().as_ref())
                        .unwrap_or("dc:subject")
                        .to_string();
                    let container_default = match kind {
                        RewriteBag::DigikamTags => {
                            format!("{}:Seq", prefix_for(&ns_stack, NS_RDF, "rdf"))
                        }
                        _ => format!("{}:Bag", prefix_for(&ns_stack, NS_RDF, "rdf")),
                    };
                    match kind {
                        RewriteBag::DcSubject => wrote_dc = true,
                        RewriteBag::LrHierarchical => wrote_lr = true,
                        RewriteBag::DigikamTags => wrote_dk = true,
                    }
                    bag = Some((kind, depth, qname, container_default, Vec::new()));
                    depth += 1;
                    buf.clear();
                    continue;
                }

                if let Some((_, _, _, container_name, _)) = &mut bag {
                    if is_rdf && (local_s == "Bag" || local_s == "Seq" || local_s == "Alt") {
                        *container_name = std::str::from_utf8(e.name().as_ref())
                            .unwrap_or("rdf:Bag")
                            .to_string();
                    } else if li_depth.is_none() && is_rdf && local_s == "li" {
                        li_depth = Some(depth);
                        li_text.clear();
                    }
                    depth += 1;
                    buf.clear();
                    continue;
                }

                if in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::Start(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
                depth += 1;
            }
            Ok((ns, Event::Empty(e))) => {
                let local = e.local_name();
                let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
                let is_rdf = ns == ResolveResult::Bound(Namespace(NS_RDF.as_bytes()));

                if !saw_primary_desc && is_rdf && local_s == "Description" {
                    saw_primary_desc = true;
                    record_ns(&e, depth, &mut ns_stack);
                    let updated = update_desc_attrs(
                        &reader,
                        &e,
                        &ns_stack,
                        asset_id_hex,
                        !categories_en.is_empty(),
                        &mut wrote_asset_id_attr,
                    )?;
                    let end_name = std::str::from_utf8(updated.name().as_ref())
                        .unwrap_or("rdf:Description")
                        .to_string();
                    writer
                        .write_event(Event::Start(updated))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    inject_missing(
                        &mut writer,
                        &ns_stack,
                        asset_id_hex,
                        categories_en,
                        !wrote_asset_id_attr && !wrote_asset_id_elem && parsed.asset_id.is_none(),
                        !wrote_dc && parsed.dc_subject.is_none(),
                        !wrote_lr && parsed.lr_hierarchical.is_none(),
                        !wrote_dk && parsed.digikam_tags.is_none(),
                    )?;
                    writer
                        .write_event(Event::End(BytesEnd::new(end_name)))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    ns_stack.retain(|(d, _, _)| *d < depth);
                    buf.clear();
                    continue;
                }

                if ns == ResolveResult::Bound(Namespace(NS_NYRA.as_bytes())) && local_s == "AssetId"
                {
                    wrote_asset_id_elem = true;
                    let qname = std::str::from_utf8(e.name().as_ref())
                        .unwrap_or("nyra:AssetId")
                        .to_string();
                    writer
                        .write_event(Event::Start(BytesStart::new(qname.as_str())))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    writer
                        .write_event(Event::Text(BytesText::new(asset_id_hex)))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    writer
                        .write_event(Event::End(BytesEnd::new(qname.as_str())))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    buf.clear();
                    continue;
                }

                if bag.is_none()
                    && let Some(kind) = match_bag(ns, local_s)
                {
                    let qname = std::str::from_utf8(e.name().as_ref())
                        .unwrap_or("dc:subject")
                        .to_string();
                    let container_default = match kind {
                        RewriteBag::DigikamTags => {
                            format!("{}:Seq", prefix_for(&ns_stack, NS_RDF, "rdf"))
                        }
                        _ => format!("{}:Bag", prefix_for(&ns_stack, NS_RDF, "rdf")),
                    };
                    match kind {
                        RewriteBag::DcSubject => wrote_dc = true,
                        RewriteBag::LrHierarchical => wrote_lr = true,
                        RewriteBag::DigikamTags => wrote_dk = true,
                    }
                    let rdf_p = prefix_for(&ns_stack, NS_RDF, "rdf");
                    emit_rewritten_bag(
                        &mut writer,
                        kind,
                        &qname,
                        rdf_p,
                        &container_default,
                        &[],
                        categories_en,
                        &nyra_leaves,
                    )?;
                    buf.clear();
                    continue;
                }

                if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::Empty(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
            }
            Ok((_, Event::End(e))) => {
                depth = depth.saturating_sub(1);

                if in_asset_id_depth == Some(depth) {
                    in_asset_id_depth = None;
                    writer
                        .write_event(Event::End(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    ns_stack.retain(|(d, _, _)| *d < depth);
                    buf.clear();
                    continue;
                }

                if li_depth == Some(depth) {
                    li_depth = None;
                    let v = li_text.trim().to_string();
                    if !v.is_empty()
                        && let Some((_, _, _, _, items)) = &mut bag
                    {
                        items.push(v);
                    }
                    ns_stack.retain(|(d, _, _)| *d < depth);
                    buf.clear();
                    continue;
                }

                if let Some((kind, _bag_d, qname, container_name, items)) =
                    bag.as_ref().filter(|b| b.1 == depth).cloned()
                {
                    let rdf_p = prefix_for(&ns_stack, NS_RDF, "rdf");
                    emit_rewritten_bag(
                        &mut writer,
                        kind,
                        &qname,
                        rdf_p,
                        &container_name,
                        &items,
                        categories_en,
                        &nyra_leaves,
                    )?;
                    bag = None;
                    ns_stack.retain(|(d, _, _)| *d < depth);
                    buf.clear();
                    continue;
                }

                if primary_desc_depth == Some(depth) {
                    primary_desc_depth = None;
                    inject_missing(
                        &mut writer,
                        &ns_stack,
                        asset_id_hex,
                        categories_en,
                        !wrote_asset_id_attr && !wrote_asset_id_elem && parsed.asset_id.is_none(),
                        !wrote_dc && parsed.dc_subject.is_none(),
                        !wrote_lr && parsed.lr_hierarchical.is_none(),
                        !wrote_dk && parsed.digikam_tags.is_none(),
                    )?;
                }

                if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::End(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
                ns_stack.retain(|(d, _, _)| *d < depth);
            }
            Ok((_, Event::Text(e))) => {
                if li_depth.is_some() {
                    let t = e.decode().map_err(|err| ParseError::Xml(err.to_string()))?;
                    let u = quick_xml::escape::unescape(&t)
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                    li_text.push_str(&u);
                } else if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::Text(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
            }
            Ok((_, Event::CData(e))) => {
                if li_depth.is_some() {
                    let u = e.decode().map_err(|err| ParseError::Xml(err.to_string()))?;
                    li_text.push_str(&u);
                } else if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::CData(e.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
            }
            Ok((_, Event::GeneralRef(r))) => {
                if li_depth.is_some() {
                    read::push_general_ref(&mut li_text, &r)?;
                } else if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(Event::GeneralRef(r.to_owned()))
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
            }
            Ok((_, Event::Eof)) => break,
            Ok((_, ev)) => {
                if bag.is_none() && in_asset_id_depth.is_none() {
                    writer
                        .write_event(ev.into_owned())
                        .map_err(|err| ParseError::Xml(err.to_string()))?;
                }
            }
            Err(e) => return Err(ParseError::Xml(e.to_string())),
        }
        buf.clear();
    }

    if !saw_primary_desc {
        return Err(ParseError::Xml("missing rdf:Description".into()));
    }
    Ok(writer.into_inner().into_inner())
}

fn match_bag(ns: ResolveResult<'_>, local: &str) -> Option<RewriteBag> {
    if ns == ResolveResult::Bound(Namespace(NS_DC.as_bytes())) && local == "subject" {
        Some(RewriteBag::DcSubject)
    } else if ns == ResolveResult::Bound(Namespace(NS_LR.as_bytes()))
        && local.eq_ignore_ascii_case("hierarchicalSubject")
    {
        Some(RewriteBag::LrHierarchical)
    } else if ns == ResolveResult::Bound(Namespace(NS_DIGIKAM.as_bytes())) && local == "TagsList" {
        Some(RewriteBag::DigikamTags)
    } else {
        None
    }
}

fn record_ns(e: &BytesStart<'_>, depth: usize, stack: &mut Vec<(usize, String, String)>) {
    for attr in e.attributes().flatten() {
        let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
        if let Some(prefix) = k.strip_prefix("xmlns:")
            && let Ok(val) = std::str::from_utf8(&attr.value)
        {
            stack.push((depth, prefix.to_string(), val.to_string()));
        }
    }
}

fn has_ns(stack: &[(usize, String, String)], uri: &str) -> bool {
    stack.iter().any(|(_, _, u)| u == uri)
}

fn prefix_for<'a>(stack: &'a [(usize, String, String)], uri: &str, default: &'a str) -> &'a str {
    stack
        .iter()
        .rev()
        .find(|(_, _, u)| u == uri)
        .map_or(default, |(_, p, _)| p.as_str())
}

fn update_desc_attrs<'a>(
    reader: &NsReader<&[u8]>,
    e: &BytesStart<'a>,
    ns_stack: &[(usize, String, String)],
    asset_id_hex: &str,
    need_tag_ns: bool,
    wrote_asset_id_attr: &mut bool,
) -> Result<BytesStart<'static>, ParseError> {
    let name = std::str::from_utf8(e.name().as_ref())
        .unwrap_or("rdf:Description")
        .to_string();
    let mut out = BytesStart::new(name);
    for attr in e.attributes() {
        let attr = attr.map_err(|err| ParseError::Xml(err.to_string()))?;
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
        if ns == ResolveResult::Bound(Namespace(NS_NYRA.as_bytes())) && local_s == "AssetId" {
            let k = std::str::from_utf8(attr.key.as_ref())
                .map_err(|err| ParseError::Xml(err.to_string()))?;
            out.push_attribute((k, asset_id_hex));
            *wrote_asset_id_attr = true;
        } else {
            out.push_attribute(attr);
        }
    }
    if !has_ns(ns_stack, NS_NYRA) {
        out.push_attribute(("xmlns:nyra", NS_NYRA));
    }
    if need_tag_ns {
        if !has_ns(ns_stack, NS_DC) {
            out.push_attribute(("xmlns:dc", NS_DC));
        }
        if !has_ns(ns_stack, NS_LR) {
            out.push_attribute(("xmlns:lr", NS_LR));
        }
        if !has_ns(ns_stack, NS_DIGIKAM) {
            out.push_attribute(("xmlns:digiKam", NS_DIGIKAM));
        }
    }
    Ok(out.into_owned())
}

#[allow(clippy::too_many_arguments)]
fn inject_missing(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    ns_stack: &[(usize, String, String)],
    asset_id_hex: &str,
    categories_en: &[&str],
    need_asset_id: bool,
    need_dc: bool,
    need_lr: bool,
    need_dk: bool,
) -> Result<(), ParseError> {
    let rdf_p = prefix_for(ns_stack, NS_RDF, "rdf");
    let nyra_p = prefix_for(ns_stack, NS_NYRA, "nyra");
    if need_asset_id {
        let tag = format!("{nyra_p}:AssetId");
        write_elem_text(writer, &tag, asset_id_hex)?;
    }
    if !categories_en.is_empty() {
        if need_dc {
            let dc_p = prefix_for(ns_stack, NS_DC, "dc");
            emit_rewritten_bag(
                writer,
                RewriteBag::DcSubject,
                &format!("{dc_p}:subject"),
                rdf_p,
                &format!("{rdf_p}:Bag"),
                &[],
                categories_en,
                &BTreeSet::new(),
            )?;
        }
        if need_lr {
            let lr_p = prefix_for(ns_stack, NS_LR, "lr");
            emit_rewritten_bag(
                writer,
                RewriteBag::LrHierarchical,
                &format!("{lr_p}:hierarchicalSubject"),
                rdf_p,
                &format!("{rdf_p}:Bag"),
                &[],
                categories_en,
                &BTreeSet::new(),
            )?;
        }
        if need_dk {
            let dk_p = prefix_for(ns_stack, NS_DIGIKAM, "digiKam");
            emit_rewritten_bag(
                writer,
                RewriteBag::DigikamTags,
                &format!("{dk_p}:TagsList"),
                rdf_p,
                &format!("{rdf_p}:Seq"),
                &[],
                categories_en,
                &BTreeSet::new(),
            )?;
        }
    }
    Ok(())
}

fn write_elem_text(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tag: &str,
    value: &str,
) -> Result<(), ParseError> {
    writer
        .write_event(Event::Start(BytesStart::new(tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    writer
        .write_event(Event::Text(BytesText::new(value)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new(tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_rewritten_bag(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    kind: RewriteBag,
    outer_tag: &str,
    rdf_prefix: &str,
    container_tag: &str,
    existing_items: &[String],
    categories_en: &[&str],
    nyra_leaves: &BTreeSet<String>,
) -> Result<(), ParseError> {
    let mut final_items: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for item in existing_items {
        let is_nyra = match kind {
            RewriteBag::DcSubject => nyra_leaves.contains(item.as_str()),
            RewriteBag::LrHierarchical => {
                item.starts_with(HIER_PREFIX_LR) || item.starts_with("Nyra|")
            }
            RewriteBag::DigikamTags => {
                item.starts_with(HIER_PREFIX_DK) || item.starts_with("Nyra/")
            }
        };
        if !is_nyra && seen.insert(item.clone()) {
            final_items.push(item.clone());
        }
    }

    for &cat in categories_en {
        let item = match kind {
            RewriteBag::DcSubject => cat.to_string(),
            RewriteBag::LrHierarchical => format!("{HIER_PREFIX_LR}{cat}"),
            RewriteBag::DigikamTags => format!("{HIER_PREFIX_DK}{}", escape_dk_leaf(cat)),
        };
        if seen.insert(item.clone()) {
            final_items.push(item);
        }
    }

    if final_items.is_empty() {
        return Ok(());
    }

    let li_tag = format!("{rdf_prefix}:li");
    writer
        .write_event(Event::Start(BytesStart::new(outer_tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    writer
        .write_event(Event::Start(BytesStart::new(container_tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    for item in &final_items {
        write_elem_text(writer, &li_tag, item)?;
    }
    writer
        .write_event(Event::End(BytesEnd::new(container_tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    writer
        .write_event(Event::End(BytesEnd::new(outer_tag)))
        .map_err(|err| ParseError::Xml(err.to_string()))?;
    Ok(())
}

/// Builds a unique `.xmp` temporary path in the same folder as `sidecar_path`.
fn temp_sidecar_path(sidecar_path: &Path) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut s = sidecar_path.as_os_str().to_os_string();
    s.push(format!(".{}.{n}.tmp.xmp", std::process::id()));
    PathBuf::from(s)
}

/// What the sidecar must still look like on disk when it is replaced.
#[derive(Clone, Copy, Debug)]
pub enum Expect {
    /// No file there (a new sidecar).
    Absent,
    /// The file whose bytes hash to this (what was read and merged).
    Hash([u8; 32]),
}

/// The sidecar changed after it was read: another app wrote it, so Nyra does not replace it.
#[derive(Debug)]
pub struct Changed;

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the sidecar changed since it was read")
    }
}

impl std::error::Error for Changed {}

/// Whether `e` is the [`Changed`] refusal of [`write_atomic_sidecar`].
pub fn is_changed(e: &std::io::Error) -> bool {
    e.get_ref().is_some_and(|i| i.is::<Changed>())
}

/// Whether the file at `path` still matches `expect`.
fn still_as_read(path: &Path, expect: Expect) -> std::io::Result<bool> {
    let now = match super::read_bounded(path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    Ok(match (expect, now) {
        (Expect::Absent, None) => true,
        (Expect::Hash(h), Some(b)) => super::content_hash(&b) == h,
        _ => false,
    })
}

/// Writes `bytes` atomically to `sidecar_path` (temp file in the same folder + `flush` +
/// `rename`), unless the file no longer matches `expect` (then a [`Changed`] error and nothing is
/// replaced). `sidecar_path` must be a `.xmp` path produced by [`super::sidecar_path`].
pub fn write_atomic_sidecar(
    sidecar_path: &Path,
    bytes: &[u8],
    expect: Expect,
) -> std::io::Result<()> {
    let valid_ext = sidecar_path.file_name().is_some_and(super::is_xmp_name)
        && sidecar_path
            .as_os_str()
            .as_encoded_bytes()
            .to_ascii_lowercase()
            .ends_with(b".xmp");
    if !valid_ext {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to write non-XMP path",
        ));
    }
    let tmp = temp_sidecar_path(sidecar_path);
    let res = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
        // (data on disk before the rename over a sidecar that exists: a power cut must not leave
        // an empty file in place of the user's own. A new sidecar needs none: fsync costs about
        // 2 ms a file on a virtual disk and a lost new file is only written again.)
        if !matches!(expect, Expect::Absent) {
            f.sync_all()?;
        }
        drop(f);
        // ponytail: check-then-rename leaves a window of microseconds; closing it needs
        // OS-level locks or link()-based create, add when a real clash is seen.
        if !still_as_read(sidecar_path, expect)? {
            return Err(std::io::Error::other(Changed));
        }
        std::fs::rename(&tmp, sidecar_path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
