//! Names the profile refuses (telemetry hosts of its presets, and its own list),
//! each with everything under it. Asked once per DNS query: a name of n labels costs
//! at most n lookups in a hash set, and nothing at all when the list is empty.

use std::collections::HashMap;

use crate::Why;

/// One refused name and why, as the log shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    /// Lowercase, without a trailing dot.
    pub name: String,
    pub why: Why,
}

#[derive(Debug, Default)]
pub struct Blocklist {
    by_name: HashMap<Box<str>, Why>,
}

impl Blocklist {
    pub fn new(entries: &[Blocked]) -> Self {
        let mut by_name = HashMap::with_capacity(entries.len());
        for b in entries {
            let name = b.name.trim_end_matches('.').to_ascii_lowercase();
            by_name
                .entry(name.into_boxed_str())
                .or_insert_with(|| b.why.clone());
        }
        Self { by_name }
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// Why `name` (lowercase, as the resolver has it) is refused: it or a name
    /// above it is on the list.
    pub fn check(&self, name: &str) -> Option<&Why> {
        if self.by_name.is_empty() {
            return None;
        }
        let mut rest = name;
        loop {
            if let Some(why) = self.by_name.get(rest) {
                return Some(why);
            }
            rest = rest.split_once('.')?.1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Blocklist {
        Blocklist::new(&[
            Blocked {
                name: "statsig.anthropic.com".into(),
                why: Why::BlockedByPreset("claude-code".into()),
            },
            Blocked {
                name: "Sentry.IO.".into(),
                why: Why::BlockedByList,
            },
        ])
    }

    #[test]
    fn a_name_and_names_under_it_are_refused_with_its_reason() {
        let l = list();
        assert_eq!(
            l.check("statsig.anthropic.com").and_then(Why::preset),
            Some("claude-code")
        );
        assert!(l.check("eu.statsig.anthropic.com").is_some());
        assert_eq!(l.check("o1.ingest.us.sentry.io"), Some(&Why::BlockedByList));
    }

    #[test]
    fn neighbours_and_parents_pass() {
        let l = list();
        for name in [
            "api.anthropic.com",
            "anthropic.com",
            "xstatsig.anthropic.com",
            "notsentry.io",
            "io",
            "sentry.io.example",
        ] {
            assert_eq!(l.check(name), None, "{name}");
        }
        assert_eq!(Blocklist::default().check("sentry.io"), None);
    }

    /// Cost of one check with a list of the presets' size (run in release with
    /// `--ignored --nocapture`).
    #[test]
    #[ignore = "a measurement, not a check"]
    fn measure_lookup_cost() {
        let entries: Vec<Blocked> = (0..30)
            .map(|i| Blocked {
                name: format!("telemetry{i}.vendor{i}.example"),
                why: Why::BlockedByPreset("x".into()),
            })
            .collect();
        let l = Blocklist::new(&entries);
        let names = [
            "api.anthropic.com",
            "o1158394.ingest.us.sentry.io",
            "telemetry3.vendor3.example",
        ];
        let rounds: u32 = 1_000_000;
        let t = std::time::Instant::now();
        let mut hits = 0;
        for i in 0..rounds {
            let name = names[usize::try_from(i).unwrap() % names.len()];
            hits += usize::from(l.check(std::hint::black_box(name)).is_some());
        }
        eprintln!("{:?} per check ({hits} hits)", t.elapsed() / rounds);
    }
}
