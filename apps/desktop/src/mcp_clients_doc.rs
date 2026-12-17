//! A JSON object as it is written in a person's config file: its members in
//! their order, each value's text as it was. Only a member anclav changes is
//! written anew, so the rest of the file (the person's other settings, Claude
//! Code's history) keeps its order and its form.

use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;
use serde_json::value::RawValue;

const INDENT: &str = "  ";

#[derive(Debug, Default)]
pub(super) struct Doc {
    members: Vec<(String, String)>,
}

/// Not a JSON object.
#[derive(Debug)]
pub(super) struct NotAnObject(String);

impl fmt::Display for NotAnObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Doc {
    /// An object's members as written; blank text is an empty object.
    pub(super) fn parse(text: &str) -> Result<Self, NotAnObject> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let Members(members) = serde_json::from_str(text).map_err(|e| NotAnObject(e.to_string()))?;
        Ok(Self {
            members: members
                .into_iter()
                .map(|(k, v)| (k, v.get().to_owned()))
                .collect(),
        })
    }

    /// The text of the last member named `key` (as a JSON reader takes it).
    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.members
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Puts `text` in the place of the member named `key` (its repeats go),
    /// else at the end.
    pub(super) fn set(&mut self, key: &str, text: String) {
        let Some(at) = self.members.iter().position(|(k, _)| k == key) else {
            self.members.push((key.to_owned(), text));
            return;
        };
        self.members[at].1 = text;
        let mut index = 0;
        self.members.retain(|(k, _)| {
            index += 1;
            index - 1 <= at || k != key
        });
    }

    pub(super) fn remove(&mut self, key: &str) -> bool {
        let before = self.members.len();
        self.members.retain(|(k, _)| k != key);
        self.members.len() != before
    }

    /// The object as text for a place `depth` levels deep (two spaces a level).
    pub(super) fn render(&self, depth: usize) -> String {
        if self.members.is_empty() {
            return "{}".to_owned();
        }
        let pad = INDENT.repeat(depth + 1);
        let lines: Vec<String> = self
            .members
            .iter()
            .map(|(k, v)| format!("{pad}{}: {v}", Value::String(k.clone())))
            .collect();
        format!("{{\n{}\n{}}}", lines.join(",\n"), INDENT.repeat(depth))
    }
}

/// `value` as text for a place `depth` levels deep.
pub(super) fn render_value(value: &Value, depth: usize) -> String {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    text.replace('\n', &format!("\n{}", INDENT.repeat(depth)))
}

struct Members(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Members {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Members;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Members, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry::<String, Box<RawValue>>()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }
        d.deserialize_map(InOrder)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn untouched_members_keep_their_order_and_form() {
        let text =
            "{\n  \"z\": 1,\n  \"projects\": {\n    \"/b\": [1, 2],\n    \"/a\": {}\n  },\n  \"a\": \"x\"\n}";
        let mut doc = Doc::parse(text).unwrap();
        assert_eq!(doc.render(0), text, "nothing changed: the same text");
        doc.set("projects", doc.get("projects").unwrap().to_owned());
        assert_eq!(doc.render(0), text);

        doc.set("z", render_value(&json!({ "k": [true] }), 1));
        doc.set("new", "null".to_owned());
        assert!(doc.remove("a"));
        assert!(!doc.remove("a"));
        let out = doc.render(0);
        assert!(
            out.starts_with("{\n  \"z\": {\n    \"k\": [\n      true\n    ]\n  },\n  \"projects\""),
            "{out}"
        );
        assert!(out.ends_with("  \"new\": null\n}"), "{out}");
        let back: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(back["projects"]["/b"], json!([1, 2]));
    }

    #[test]
    fn only_an_object_is_a_doc() {
        assert!(Doc::parse("[1]").is_err());
        assert!(Doc::parse("{").is_err());
        assert_eq!(Doc::parse(" \n").unwrap().render(0), "{}");
    }
}
