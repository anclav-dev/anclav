//! Minimal pure-Rust XML element scrubber for OOXML `docProps/core.xml` and
//! `docProps/app.xml`. Empties identity text elements (`creator`,
//! `lastModifiedBy`, `Company`, `Manager`) and removes optional W3CDTF date
//! elements (`created`, `modified`, `lastPrinted`) so the resulting XML stays
//! schema-valid.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetDocProp {
    Core,
    App,
}

#[derive(Clone, Copy)]
enum ScrubAction {
    EmptyText,
    RemoveElement,
}

pub(super) enum XmlScrub {
    Changed(String),
    Clean,
    Malformed,
}

enum SpecialSkip {
    Found(usize),
    Malformed,
    NotSpecial,
}

/// Scrubs metadata elements from `docProps/core.xml` or `docProps/app.xml`.
pub(super) fn scrub_xml(xml: &str, kind: TargetDocProp) -> XmlScrub {
    let mut out = String::with_capacity(xml.len());
    let mut pos = 0usize;
    let mut changed = false;

    while pos < xml.len() {
        let Some(rel) = xml[pos..].find('<') else {
            out.push_str(&xml[pos..]);
            break;
        };
        let lt = pos + rel;
        out.push_str(&xml[pos..lt]);
        let rest = &xml[lt..];

        match skip_special_markup(rest) {
            SpecialSkip::Found(len) => {
                let end = lt + len;
                out.push_str(&xml[lt..end]);
                pos = end;
                continue;
            }
            SpecialSkip::Malformed => return XmlScrub::Malformed,
            SpecialSkip::NotSpecial => {}
        }
        if rest.starts_with("</") || rest.starts_with("<!") {
            out.push('<');
            pos = lt + 1;
            continue;
        }

        let Some(tag_end_rel) = find_tag_end(rest) else {
            return XmlScrub::Malformed;
        };
        let open_end = lt + tag_end_rel + 1;
        let open_tag = &xml[lt..open_end];
        if open_tag[..open_tag.len() - 1].trim_end().ends_with('/') {
            out.push_str(open_tag);
            pos = open_end;
            continue;
        }

        let Some(tag_name) = parse_tag_name(&open_tag[1..open_tag.len() - 1]) else {
            return XmlScrub::Malformed;
        };
        let local = tag_name.rsplit_once(':').map_or(tag_name, |(_, l)| l);
        let Some(action) = action_for_element(kind, local) else {
            out.push_str(open_tag);
            pos = open_end;
            continue;
        };

        let Some((close_lt, close_end)) = find_closing_tag(xml, open_end, tag_name) else {
            return XmlScrub::Malformed;
        };
        let body = &xml[open_end..close_lt];

        match action {
            ScrubAction::EmptyText => {
                out.push_str(open_tag);
                out.push_str(&xml[close_lt..close_end]);
                if !body.is_empty() {
                    changed = true;
                }
            }
            ScrubAction::RemoveElement => {
                changed = true;
            }
        }
        pos = close_end;
    }

    if changed {
        XmlScrub::Changed(out)
    } else {
        XmlScrub::Clean
    }
}

fn action_for_element(kind: TargetDocProp, local: &str) -> Option<ScrubAction> {
    match kind {
        TargetDocProp::Core => match local {
            "creator" | "lastModifiedBy" => Some(ScrubAction::EmptyText),
            // Removing optional W3CDTF date elements keeps core.xml schema-valid.
            "created" | "modified" | "lastPrinted" => Some(ScrubAction::RemoveElement),
            _ => None,
        },
        TargetDocProp::App => match local {
            "Company" | "Manager" => Some(ScrubAction::EmptyText),
            _ => None,
        },
    }
}

fn skip_special_markup(rest: &str) -> SpecialSkip {
    let end = if let Some(after) = rest.strip_prefix("<!--") {
        after.find("-->").map(|i| i + 4 + 3)
    } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
        after.find("]]>").map(|i| i + 9 + 3)
    } else if let Some(after) = rest.strip_prefix("<?") {
        after.find("?>").map(|i| i + 2 + 2)
    } else {
        return SpecialSkip::NotSpecial;
    };
    end.map_or(SpecialSkip::Malformed, SpecialSkip::Found)
}

fn find_tag_end(rest: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, b) in rest.bytes().enumerate().skip(1) {
        match quote {
            Some(q) if b == q => quote = None,
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None if b == b'<' => return None,
            Some(_) | None => {}
        }
    }
    None
}

fn parse_tag_name(inside: &str) -> Option<&str> {
    let end = inside
        .bytes()
        .position(|b| b.is_ascii_whitespace() || b == b'/')
        .unwrap_or(inside.len());
    let name = &inside[..end];
    (!name.is_empty()).then_some(name)
}

/// Scans from `open_end` until the matching `</tag_name>`, tolerating XML
/// comments, CDATA sections, and processing instructions inside the element body.
fn find_closing_tag(xml: &str, open_end: usize, tag_name: &str) -> Option<(usize, usize)> {
    let mut cursor = open_end;
    while cursor < xml.len() {
        let rel = xml[cursor..].find('<')?;
        let lt = cursor + rel;
        let rest = &xml[lt..];
        match skip_special_markup(rest) {
            SpecialSkip::Found(len) => {
                cursor = lt + len;
                continue;
            }
            SpecialSkip::Malformed => return None,
            SpecialSkip::NotSpecial => {}
        }
        let close_end_rel = match_closing_tag(rest, tag_name)?;
        return Some((lt, lt + close_end_rel + 1));
    }
    None
}

fn match_closing_tag(rest: &str, expected_name: &str) -> Option<usize> {
    let after_prefix = rest.strip_prefix("</")?;
    let after_name = after_prefix.strip_prefix(expected_name)?;
    let trimmed = after_name.trim_start_matches(|c: char| c.is_ascii_whitespace());
    if !trimmed.starts_with('>') {
        return None;
    }
    let ws_len = after_name.len() - trimmed.len();
    Some(2 + expected_name.len() + ws_len)
}
