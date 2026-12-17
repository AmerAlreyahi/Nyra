// SPDX-License-Identifier: GPL-3.0-or-later
//! Streaming XMP sidecar parser (`quick-xml`, AC-TAG-14c, AC-TAG-15, AC-TAG-16).
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::NsReader;
use quick_xml::events::Event;
use quick_xml::name::{Namespace, ResolveResult};

use crate::categories;

use super::{HIER_PREFIX_DK, HIER_PREFIX_LR, NS_DC, NS_DIGIKAM, NS_LR, NS_NYRA, NS_RDF, NS_XMP};

/// Maximum sidecar size Nyra will read into memory (16 MiB; normal sidecars are 1–20 KiB).
const MAX_SIDECAR_BYTES: u64 = 16 << 20;

/// Errors returned when an existing `.xmp` sidecar cannot be parsed (left untouched, counted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Xml(String),
    NotUtf8,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Xml(msg) => write!(f, "invalid XMP XML: {msg}"),
            ParseError::NotUtf8 => write!(f, "sidecar is not valid UTF-8"),
        }
    }
}

/// Fields extracted from an XMP sidecar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedSidecar {
    pub asset_id: Option<String>,
    pub rating: Option<i32>,
    pub dc_subject: Option<Vec<String>>,
    pub lr_hierarchical: Option<Vec<String>>,
    pub digikam_tags: Option<Vec<String>>,
}

/// Interpretation of a parsed sidecar against Nyra's current categories for an asset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// External keywords (without the `kw:` prefix).
    pub keywords: Vec<String>,
    /// Nyra category ids that were removed by another app (`tags.rejected = 1`).
    pub rejected_categories: Vec<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BagKind {
    DcSubject,
    LrHierarchical,
    DigikamTags,
}

/// Parses an XMP packet from raw bytes. Returns `Err` on malformed XML or invalid UTF-8.
pub fn parse(bytes: &[u8]) -> Result<ParsedSidecar, ParseError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ParseError::NotUtf8)?;
    let mut reader = NsReader::from_str(text);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;

    let mut out = ParsedSidecar::default();
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut saw_element = false;

    let mut in_asset_id = false;
    let mut asset_id_text = String::new();
    let mut in_rating = false;
    let mut rating_text = String::new();

    let mut bag: Option<(BagKind, usize)> = None;
    let mut li_depth: Option<usize> = None;
    let mut li_text = String::new();

    loop {
        match reader.read_resolved_event_into(&mut buf) {
            Ok((ns, Event::Start(e))) => {
                saw_element = true;
                let local = e.local_name();
                let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
                let is_rdf = ns == ResolveResult::Bound(Namespace(NS_RDF.as_bytes()));
                let is_nyra = ns == ResolveResult::Bound(Namespace(NS_NYRA.as_bytes()));
                let is_xmp = ns == ResolveResult::Bound(Namespace(NS_XMP.as_bytes()));
                let is_dc = ns == ResolveResult::Bound(Namespace(NS_DC.as_bytes()));
                let is_lr = ns == ResolveResult::Bound(Namespace(NS_LR.as_bytes()));
                let is_dk = ns == ResolveResult::Bound(Namespace(NS_DIGIKAM.as_bytes()));
                check_attrs(&reader, &e, &mut out)?;

                if is_nyra && local_s == "AssetId" {
                    in_asset_id = true;
                    asset_id_text.clear();
                } else if is_xmp && local_s == "Rating" {
                    in_rating = true;
                    rating_text.clear();
                } else if bag.is_none() {
                    let kind = if is_dc && local_s == "subject" {
                        Some(BagKind::DcSubject)
                    } else if is_lr && local_s.eq_ignore_ascii_case("hierarchicalSubject") {
                        Some(BagKind::LrHierarchical)
                    } else if is_dk && local_s == "TagsList" {
                        Some(BagKind::DigikamTags)
                    } else {
                        None
                    };
                    if let Some(k) = kind {
                        bag = Some((k, depth));
                        match k {
                            BagKind::DcSubject => out.dc_subject.get_or_insert_with(Vec::new),
                            BagKind::LrHierarchical => {
                                out.lr_hierarchical.get_or_insert_with(Vec::new)
                            }
                            BagKind::DigikamTags => out.digikam_tags.get_or_insert_with(Vec::new),
                        };
                    }
                } else if bag.is_some() && li_depth.is_none() && is_rdf && local_s == "li" {
                    li_depth = Some(depth);
                    li_text.clear();
                }
                depth += 1;
            }
            Ok((ns, Event::Empty(e))) => {
                saw_element = true;
                let local = e.local_name();
                let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
                let is_dc = ns == ResolveResult::Bound(Namespace(NS_DC.as_bytes()));
                let is_lr = ns == ResolveResult::Bound(Namespace(NS_LR.as_bytes()));
                let is_dk = ns == ResolveResult::Bound(Namespace(NS_DIGIKAM.as_bytes()));
                check_attrs(&reader, &e, &mut out)?;
                if bag.is_none() {
                    if is_dc && local_s == "subject" {
                        out.dc_subject.get_or_insert_with(Vec::new);
                    } else if is_lr && local_s.eq_ignore_ascii_case("hierarchicalSubject") {
                        out.lr_hierarchical.get_or_insert_with(Vec::new);
                    } else if is_dk && local_s == "TagsList" {
                        out.digikam_tags.get_or_insert_with(Vec::new);
                    }
                }
            }
            Ok((_, Event::End(_))) => {
                depth = depth.saturating_sub(1);
                if in_asset_id {
                    let v = asset_id_text.trim();
                    if !v.is_empty() {
                        out.asset_id = Some(v.to_string());
                    }
                    in_asset_id = false;
                }
                if in_rating {
                    if let Ok(r) = rating_text.trim().parse::<i32>() {
                        out.rating = Some(r);
                    }
                    in_rating = false;
                }
                if li_depth == Some(depth) {
                    let v = li_text.trim().to_string();
                    if !v.is_empty()
                        && let Some((kind, _)) = bag
                    {
                        let list = match kind {
                            BagKind::DcSubject => out.dc_subject.get_or_insert_with(Vec::new),
                            BagKind::LrHierarchical => {
                                out.lr_hierarchical.get_or_insert_with(Vec::new)
                            }
                            BagKind::DigikamTags => out.digikam_tags.get_or_insert_with(Vec::new),
                        };
                        list.push(v);
                    }
                    li_depth = None;
                }
                if bag.is_some_and(|(_, d)| d == depth) {
                    bag = None;
                }
            }
            Ok((_, Event::Text(e))) => {
                let t = e.decode().map_err(|err| ParseError::Xml(err.to_string()))?;
                let u = quick_xml::escape::unescape(&t)
                    .map_err(|err| ParseError::Xml(err.to_string()))?;
                if in_asset_id {
                    asset_id_text.push_str(&u);
                } else if in_rating {
                    rating_text.push_str(&u);
                } else if li_depth.is_some() {
                    li_text.push_str(&u);
                }
            }
            Ok((_, Event::CData(e))) => {
                let u = e.decode().map_err(|err| ParseError::Xml(err.to_string()))?;
                if in_asset_id {
                    asset_id_text.push_str(&u);
                } else if in_rating {
                    rating_text.push_str(&u);
                } else if li_depth.is_some() {
                    li_text.push_str(&u);
                }
            }
            Ok((_, Event::GeneralRef(r))) => {
                if in_asset_id {
                    push_general_ref(&mut asset_id_text, &r)?;
                } else if in_rating {
                    push_general_ref(&mut rating_text, &r)?;
                } else if li_depth.is_some() {
                    push_general_ref(&mut li_text, &r)?;
                }
            }
            Ok((_, Event::Eof)) => break,
            Ok(_) => {}
            Err(e) => return Err(ParseError::Xml(e.to_string())),
        }
        buf.clear();
    }

    if !saw_element || depth != 0 {
        return Err(ParseError::Xml("truncated or empty XMP".into()));
    }
    Ok(out)
}

pub(crate) fn push_general_ref(
    out: &mut String,
    r: &quick_xml::events::BytesRef<'_>,
) -> Result<(), ParseError> {
    if let Some(ch) = r
        .resolve_char_ref()
        .map_err(|err| ParseError::Xml(err.to_string()))?
    {
        out.push(ch);
        return Ok(());
    }
    let name = r.decode().map_err(|err| ParseError::Xml(err.to_string()))?;
    if let Some(val) = quick_xml::escape::resolve_predefined_entity(&name) {
        out.push_str(val);
    } else {
        out.push('&');
        out.push_str(&name);
        out.push(';');
    }
    Ok(())
}

fn check_attrs(
    reader: &NsReader<&[u8]>,
    e: &quick_xml::events::BytesStart<'_>,
    out: &mut ParsedSidecar,
) -> Result<(), ParseError> {
    for attr in e.attributes() {
        let attr = attr.map_err(|err| ParseError::Xml(err.to_string()))?;
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let local_s = std::str::from_utf8(local.as_ref()).unwrap_or("");
        if ns == ResolveResult::Bound(Namespace(NS_NYRA.as_bytes())) && local_s == "AssetId" {
            let raw = std::str::from_utf8(&attr.value).map_err(|_| ParseError::NotUtf8)?;
            let v =
                quick_xml::escape::unescape(raw).map_err(|err| ParseError::Xml(err.to_string()))?;
            let v = v.trim();
            if !v.is_empty() {
                out.asset_id = Some(v.to_string());
            }
        } else if ns == ResolveResult::Bound(Namespace(NS_XMP.as_bytes())) && local_s == "Rating" {
            let raw = std::str::from_utf8(&attr.value).map_err(|_| ParseError::NotUtf8)?;
            let v =
                quick_xml::escape::unescape(raw).map_err(|err| ParseError::Xml(err.to_string()))?;
            if let Ok(r) = v.trim().parse::<i32>() {
                out.rating = Some(r);
            }
        }
    }
    Ok(())
}

/// Extracts external keywords and detects rejected Nyra categories from `parsed`.
pub fn interpret(
    parsed: &ParsedSidecar,
    nyra_wrote: bool,
    active_category_ids: &[&str],
) -> Imported {
    let mut managed_en: BTreeSet<&'static str> = BTreeSet::new();
    let mut lr_present: BTreeSet<&'static str> = BTreeSet::new();
    let mut dk_present: BTreeSet<&'static str> = BTreeSet::new();
    let mut dc_present: BTreeSet<&'static str> = BTreeSet::new();

    if let Some(lr) = &parsed.lr_hierarchical {
        for item in lr {
            if let Some(rest) = item.strip_prefix(HIER_PREFIX_LR)
                && let Some(cat) = categories::ALL.iter().find(|c| c.en == rest)
            {
                managed_en.insert(cat.en);
                lr_present.insert(cat.id);
            }
        }
    }
    if let Some(dk) = &parsed.digikam_tags {
        for item in dk {
            if let Some(rest) = item.strip_prefix(HIER_PREFIX_DK) {
                let unescaped = rest.replace("\\/", "/");
                if let Some(cat) = categories::ALL.iter().find(|c| c.en == unescaped) {
                    managed_en.insert(cat.en);
                    dk_present.insert(cat.id);
                }
            }
        }
    }
    if let Some(dc) = &parsed.dc_subject {
        for item in dc {
            if let Some(cat) = categories::ALL.iter().find(|c| c.en == item.as_str()) {
                dc_present.insert(cat.id);
            }
        }
    }

    let mut rejected_categories = Vec::new();
    if nyra_wrote {
        let has_dc = parsed.dc_subject.is_some();
        let has_lr = parsed.lr_hierarchical.is_some();
        let has_dk = parsed.digikam_tags.is_some();
        let any_container = has_dc || has_lr || has_dk;
        for &cat_id in active_category_ids {
            let Some(cat) = categories::by_id(cat_id) else {
                continue;
            };
            managed_en.insert(cat.en);
            let kept = any_container
                && (!has_dc || dc_present.contains(cat.id))
                && (!has_lr || lr_present.contains(cat.id))
                && (!has_dk || dk_present.contains(cat.id));
            if !kept {
                rejected_categories.push(cat.id);
            }
        }
    }

    let mut keywords = BTreeSet::new();
    if let Some(dc) = &parsed.dc_subject {
        for kw in dc {
            let k = kw.trim();
            if !k.is_empty() && !managed_en.contains(k) {
                keywords.insert(k.to_string());
            }
        }
    }
    if let Some(lr) = &parsed.lr_hierarchical {
        for kw in lr {
            let k = kw.trim();
            if !k.is_empty() && !k.starts_with(HIER_PREFIX_LR) && !k.starts_with("Nyra|") {
                keywords.insert(k.to_string());
            }
        }
    }
    if let Some(dk) = &parsed.digikam_tags {
        for kw in dk {
            let k = kw.trim();
            if !k.is_empty() && !k.starts_with(HIER_PREFIX_DK) && !k.starts_with("Nyra/") {
                keywords.insert(k.to_string());
            }
        }
    }

    Imported {
        keywords: keywords.into_iter().collect(),
        rejected_categories,
    }
}

/// Reads `nyra:AssetId` from an existing sidecar on disk (returns `None` on missing/invalid).
pub fn asset_id_from_file(sidecar: &Path) -> Option<String> {
    let f = File::open(sidecar).ok()?;
    let meta = f.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_SIDECAR_BYTES {
        return None;
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    f.take(MAX_SIDECAR_BYTES).read_to_end(&mut buf).ok()?;
    parse(&buf).ok()?.asset_id
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
