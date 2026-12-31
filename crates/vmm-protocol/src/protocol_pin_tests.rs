//! The control protocol's shape is pinned with its [`CONTROL_VERSION`]: a change
//! to a request, an answer, the spec or the status (or to any type they carry,
//! in this crate, `anclav-domain` or `anclav-guest-protocol`), or to a run-folder
//! name, without a new version lets an app talk to a VMM built before it, which
//! closes or silently drops what it does not know.
//!
//! The shape is the type definitions reached from the wire's roots (fields,
//! variants, their serde attributes, hand-written `Serialize`/`Deserialize`
//! impls and `pub type` aliases), followed name by name through the three crates'
//! sources, plus this crate's `pub const`s (the run folder's file names). Comments
//! and spacing are left out.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::CONTROL_VERSION;

/// Every version and the shape it had, oldest first. A change to the protocol
/// adds a row with the next version (and sets [`CONTROL_VERSION`] to it); a row
/// is never edited.
const PINNED: &[(u32, u64)] = &[
    (17, 0x7e31_64a0_0db2_7fcc),
    (18, 0xccb5_21fa_666c_69cd),
    (19, 0xd4f9_6130_8ed6_a9e0),
    (20, 0xd6db_6d4c_c3a9_21b6),
    (21, 0x7214_4e91_924a_8b73),
    (22, 0x8a86_6988_3112_59c1),
    (23, 0xe12c_1032_85f2_d394),
];

/// What crosses the control socket and the run folder.
const ROOTS: [&str; 6] = [
    "ControlRequest",
    "ControlResponse",
    "VmSpec",
    "VmStatus",
    "HostBuildSpec",
    "HostBuildLast",
];

/// The crates whose types the wire carries, from this crate's folder.
const CRATES: [&str; 3] = [".", "../domain", "../guest-protocol"];

/// Rust sources of `dir`, tests left out.
fn sources(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !name.ends_with("tests.rs") {
            out.push(fs::read_to_string(&path).unwrap_or_default());
        }
    }
}

/// `line` without a trailing `//` comment.
fn code(line: &str) -> &str {
    line.split("//").next().unwrap_or_default().trim()
}

/// The definitions in `source` by name: each public type with its attributes,
/// `pub type` aliases and hand-written serde impls, spacing left out.
fn definitions(source: &str, into: &mut BTreeMap<String, Vec<String>>) {
    let (mut attrs, mut block, mut name) = (String::new(), String::new(), None::<String>);
    let (mut depth, mut attr_depth) = (0usize, 0usize);
    for line in source.lines().map(code).filter(|l| !l.is_empty()) {
        if name.is_none() {
            if attr_depth > 0 || line.starts_with("#[") {
                attrs.push_str(line);
                attr_depth += line.matches('[').count();
                attr_depth = attr_depth.saturating_sub(line.matches(']').count());
                continue;
            }
            name = defined(line);
            if name.is_none() {
                attrs.clear();
                continue;
            }
            block = std::mem::take(&mut attrs);
        }
        block.push_str(&line.replace(char::is_whitespace, ""));
        depth += line.matches('{').count();
        depth = depth.saturating_sub(line.matches('}').count());
        if depth == 0
            && (line.ends_with('}') || line.ends_with(';'))
            && let Some(name) = name.take()
        {
            into.entry(name).or_default().push(std::mem::take(&mut block));
        }
    }
}

/// Keys and blocks of what macros define (`string_newtype!`, `checked_string!`).
const MACRO: &str = "macro:";

/// The types top-level invocations of `macros` in `source` define, by the first
/// capitalised word of their arguments, each with the invocation
/// (`macro:<name>!(…)`).
fn invocations(source: &str, macros: &BTreeSet<String>, into: &mut BTreeMap<String, Vec<String>>) {
    let (mut block, mut depth) = (String::new(), 0usize);
    for raw in source.lines() {
        let line = code(raw);
        if line.is_empty() {
            continue;
        }
        let starts = block.is_empty()
            && !raw.starts_with(char::is_whitespace)
            && line
                .split_once("!(")
                .is_some_and(|(name, _)| macros.contains(name));
        if !starts && block.is_empty() {
            continue;
        }
        block.push_str(&line.replace(char::is_whitespace, ""));
        depth += line.matches('(').count();
        depth = depth.saturating_sub(line.matches(')').count());
        if depth == 0 {
            let args = block.split_once("!(").map(|(_, a)| a).unwrap_or_default();
            if let Some(name) = args
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .find(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
            {
                into.entry(name.to_owned())
                    .or_default()
                    .push(format!("{MACRO}{block}"));
            }
            block.clear();
        }
    }
}

/// The name `line` starts defining: a public struct, enum or type alias, a
/// `macro_rules!` macro (`macro:<name>`), or a type a `Serialize`/`Deserialize`
/// impl is written for.
fn defined(line: &str) -> Option<String> {
    let ident = |rest: &str| {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        (!name.is_empty()).then_some(name)
    };
    if let Some(rest) = line.strip_prefix("macro_rules! ") {
        return ident(rest).map(|m| format!("{MACRO}{m}"));
    }
    for start in [
        "pub struct ",
        "pub enum ",
        "pub type ",
        "pub(crate) struct ",
        "pub(crate) enum ",
    ] {
        if let Some(rest) = line.strip_prefix(start) {
            return ident(rest);
        }
    }
    let serde_impl = line.starts_with("impl")
        && (line.contains("Serialize for ") || line.contains("Deserialize<'de> for "));
    if serde_impl {
        line.rsplit(" for ").next().and_then(ident)
    } else {
        None
    }
}

/// The capitalised words of `text`: the type names it mentions.
fn mentioned(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(str::to_owned)
        .collect()
}

/// The shape: every definition reached from [`ROOTS`], and this crate's constants.
fn shape() -> String {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut texts = Vec::new();
    for krate in CRATES {
        sources(&base.join(krate).join("src"), &mut texts);
    }
    let mut defs = BTreeMap::new();
    for text in &texts {
        definitions(text, &mut defs);
    }
    let macros: BTreeSet<String> = defs
        .keys()
        .filter_map(|k| k.strip_prefix(MACRO))
        .map(str::to_owned)
        .collect();
    for text in &texts {
        invocations(text, &macros, &mut defs);
    }
    let mut todo: Vec<String> = ROOTS.iter().map(|r| (*r).to_owned()).collect();
    let mut seen = BTreeSet::new();
    while let Some(name) = todo.pop() {
        if let Some(blocks) = defs.get(&name)
            && seen.insert(name.clone())
        {
            todo.extend(blocks.iter().flat_map(|b| mentioned(b)));
            // A type a macro defines brings the macro's body.
            todo.extend(
                blocks
                    .iter()
                    .filter_map(|b| b.strip_prefix(MACRO))
                    .filter_map(|b| b.split('!').next())
                    .map(|m| format!("{MACRO}{m}")),
            );
        }
    }
    let mut out: Vec<String> = seen.iter().flat_map(|n| defs[n].iter().cloned()).collect();
    let mut own = Vec::new();
    sources(&base.join("src"), &mut own);
    out.extend(
        own.iter()
            .flat_map(|s| s.lines().map(code))
            .filter(|l| l.starts_with("pub const "))
            .map(|l| l.replace(char::is_whitespace, "")),
    );
    out.sort();
    out.join("\n")
}

/// FNV-1a: stable across platforms and Rust versions.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_protocol_changes_only_with_a_new_control_version() {
    let shape = shape();
    for root in ROOTS {
        assert!(shape.contains(&format!("{root}{{")), "{root} found");
    }
    assert!(
        shape.contains("pubenumAddonAsk"),
        "nested domain types are followed"
    );
    let now = fnv(&shape);
    let &(version, pinned) = PINNED.last().expect("a pinned version");
    assert!(
        PINNED.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 != w[1].1),
        "PINNED: versions only grow, each with a shape of its own"
    );
    assert_eq!(
        version, CONTROL_VERSION,
        "CONTROL_VERSION must be the last pinned version"
    );
    assert_eq!(
        pinned,
        now,
        "the control protocol (requests, answers, spec, status, a type they carry or a run-folder \
         name) changed: set CONTROL_VERSION to {} and add `({}, {now:#018x})` to PINNED in \
         protocol_pin_tests.rs (never edit a row)",
        CONTROL_VERSION + 1,
        CONTROL_VERSION + 1,
    );
}

#[test]
fn comments_spacing_and_unrelated_code_are_not_the_shape_but_fields_and_attributes_are() {
    let defs = |src: &str| {
        let mut map = BTreeMap::new();
        definitions(src, &mut map);
        map
    };
    let a = defs("/// Doc.\n#[derive(Debug)]\npub struct A {\n    pub x: u32, // note\n}\nfn f() {}\n");
    assert_eq!(a, defs("#[derive(Debug)]\npub struct A { pub x: u32, }\n"));
    assert_ne!(
        a,
        defs("#[derive(Debug)]\npub struct A { pub x: u32, pub y: u8 }\n")
    );
    let spread = defs("#[serde(\n    default,\n    rename = \"z\"\n)]\npub struct A { pub x: u32, }\n");
    assert_ne!(a, spread, "an attribute over several lines counts whole");
    assert!(spread["A"][0].contains("rename"));
    let custom = defs("impl<'de> Deserialize<'de> for Name {\n    fn deserialize() {}\n}\n");
    assert!(custom.contains_key("Name"));
    let mut made = BTreeMap::new();
    let macros = ["string_newtype", "checked_string"].map(String::from).into();
    invocations(
        "format!(\"{Other}\");\nstring_newtype!(Hostname, check_hostname);\nchecked_string!(\n    /// Doc.\n    ServerId,\n    |s| s.len()\n);\n",
        &macros,
        &mut made,
    );
    assert!(!made.contains_key("Other"), "only the macros that define types");
    assert!(made["Hostname"][0].starts_with("macro:string_newtype!("));
    assert!(made["ServerId"][0].starts_with("macro:checked_string!("));
    let rules =
        defs("macro_rules! string_newtype {\n    ($name:ident) => { pub struct $name(String); };\n}\n");
    assert!(rules.contains_key("macro:string_newtype"));
    let named = mentioned("pub struct A { pub b: Vec<Bee>, c: u8 }");
    assert_eq!(named, ["A", "Bee", "Vec"].map(String::from).into());
}
