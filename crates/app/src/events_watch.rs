//! What a machine's reported status says happened since the last look: the
//! machine came up or went down without the app's asking (an idle stop, a
//! crash, the command line), its exit went down or came back, its browser
//! opened or failed, its sync found conflicts, it gave memory back. The app
//! looks each time it reads a profile's row again (ADR 0008), so this needs no
//! timer and asks the machine nothing.

use std::collections::BTreeMap;

use anclav_domain::{BrowserFault, EventKind, Failure, MachineEvent};

use crate::browser::BrowserStatus;
use crate::ports::{MachinePhase, RuntimeStatus};

/// Where the machine is in its life, as far as events go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    Off,
    /// Booting, applying its device or stopping: on its way, no event yet.
    Moving,
    Up,
}

/// What of a machine's status the events follow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    life: Option<Life>,
    stopped_idle: bool,
    failure: Option<Failure>,
    exit_down: Option<String>,
    image_older: bool,
    browser_run: Option<u32>,
    browser_failed: Option<BrowserFault>,
    given_back: u32,
    /// Each project's conflict copies and files waiting for review.
    projects: BTreeMap<String, (usize, usize)>,
}

impl Glance {
    /// `image_older`: the running machine booted from an image other than the
    /// current one.
    pub fn of(status: &RuntimeStatus, image_older: bool) -> Self {
        match status {
            RuntimeStatus::Stopped { error, idle, .. } => Self {
                life: Some(Life::Off),
                stopped_idle: *idle,
                failure: error.clone(),
                ..Self::default()
            },
            RuntimeStatus::Running {
                phase,
                error,
                browser,
                projects,
                memory_given_back,
                ..
            } => Self {
                life: Some(match phase {
                    MachinePhase::Ready => Life::Up,
                    _ => Life::Moving,
                }),
                stopped_idle: false,
                failure: error.clone(),
                exit_down: status
                    .exit_down()
                    .filter(|&w| w != "exitPinPending")
                    .map(str::to_owned),
                image_older,
                browser_run: match browser {
                    Some(BrowserStatus::Running { run, .. }) => Some(*run),
                    _ => None,
                },
                browser_failed: match browser {
                    Some(BrowserStatus::Failed { why, .. }) => Some(*why),
                    _ => None,
                },
                given_back: *memory_given_back,
                projects: projects
                    .iter()
                    .filter_map(|p| {
                        let r = p.report.as_ref()?;
                        Some((p.name.clone(), (r.conflicts_total(), r.review_count)))
                    })
                    .collect(),
            },
        }
    }
}

/// What the journal remembers of a profile's machine between looks.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    /// Whether it was up at the last event of its life; `None`: not known.
    pub up: Option<bool>,
    glance: Option<Glance>,
    /// Sticky across stops: it ran on an older image last time it was up.
    older: bool,
    projects: BTreeMap<String, (usize, usize)>,
}

/// Whether the last lifecycle event in `events` left the machine up (`Some(true)`),
/// down (`Some(false)`), or unknown (`None`).
#[must_use]
pub fn latest_life(events: &[MachineEvent]) -> Option<bool> {
    events.iter().rev().find_map(|e| match e.kind {
        EventKind::Started | EventKind::Restarted => Some(true),
        EventKind::Stopped | EventKind::StartFailed => Some(false),
        _ => None,
    })
}

/// Normalizes an external start source to `"ssh"`, `"cli"`, or `"outside"`.
#[must_use]
pub fn normalize_outside_source(raw: Option<&str>) -> &'static str {
    match raw {
        Some("ssh") => "ssh",
        Some("cli") => "cli",
        _ => "outside",
    }
}

impl Seen {
    /// What the journal knows before its first look: whether the last event of
    /// the machine's life left it up.
    pub fn from_log(events: &[MachineEvent]) -> Self {
        Self {
            up: latest_life(events),
            ..Self::default()
        }
    }

    /// Whether `now` represents an outside start transition (`Some(false)` -> `Life::Up`)
    /// while the app itself is not starting or stopping the machine.
    #[must_use]
    pub fn is_outside_start(&self, now: &Glance, doing: bool) -> bool {
        !doing && now.life == Some(Life::Up) && self.up == Some(false)
    }

    /// The events between the last look and `now`. `doing`: the app itself is
    /// starting or stopping the machine, and records that as the person's.
    #[allow(dead_code, reason = "convenience wrapper kept for callers without a wake source")]
    pub fn look(&mut self, now: Glance, doing: bool) -> Vec<MachineEvent> {
        self.look_with_source(now, doing, None)
    }

    /// Like [`Self::look`], attributing any detected outside start to `outside_by`
    /// (`"ssh"`, `"cli"`, or `"outside"` when `None`/unknown).
    pub fn look_with_source(
        &mut self,
        now: Glance,
        doing: bool,
        outside_by: Option<&str>,
    ) -> Vec<MachineEvent> {
        let mut events = Vec::new();
        let first = self.glance.is_none();
        let before = self.glance.take().unwrap_or_default();
        if !doing {
            self.life(&now, outside_by, &mut events);
        }
        if !first {
            Self::changes(&before, &now, doing, &mut events);
        }
        self.image(&now, first, &mut events);
        self.projects(&now, first, &mut events);
        self.glance = Some(now);
        events
    }

    fn life(&mut self, now: &Glance, outside_by: Option<&str>, events: &mut Vec<MachineEvent>) {
        match (now.life, self.up) {
            (Some(Life::Up), Some(false)) => {
                let by = normalize_outside_source(outside_by);
                events.push(MachineEvent::new(EventKind::Started).fact("by", by));
                self.up = Some(true);
            }
            (Some(Life::Off), Some(true)) => {
                let event = MachineEvent::new(EventKind::Stopped);
                events.push(match &now.failure {
                    Some(f) => event.fact("by", "crash").detail(&f.detail),
                    None if now.stopped_idle => event.fact("by", "idle"),
                    None => event.fact("by", "outside"),
                });
                self.up = Some(false);
            }
            (Some(Life::Up), None) => self.up = Some(true),
            (Some(Life::Off), None) => self.up = Some(false),
            _ => {}
        }
    }

    /// What changed while the machine ran; nothing is said of what a stop reset.
    fn changes(before: &Glance, now: &Glance, doing: bool, events: &mut Vec<MachineEvent>) {
        if now.life == Some(Life::Off) {
            return;
        }
        // A failure while the app starts the machine is the start's, said as the person's.
        if !doing
            && let Some(f) = &now.failure
            && before.failure.as_ref() != Some(f)
        {
            events.push(MachineEvent::new(EventKind::Failed).detail(&f.detail));
        }
        match (&before.exit_down, &now.exit_down) {
            (None, Some(why)) => events.push(MachineEvent::new(EventKind::ExitDown).fact("why", why)),
            (Some(_), None) => events.push(MachineEvent::new(EventKind::ExitBack)),
            _ => {}
        }
        if let Some(run) = now.browser_run
            && before.browser_run != Some(run)
        {
            events.push(MachineEvent::new(EventKind::BrowserOpened));
        }
        if let Some(why) = now.browser_failed
            && before.browser_failed != Some(why)
        {
            events.push(MachineEvent::new(EventKind::BrowserFailed).fact("why", fault_code(why)));
        }
        let gave = now.given_back.saturating_sub(before.given_back);
        if gave > 0 {
            let mut event = MachineEvent::new(EventKind::MemoryReturned);
            event.count = gave;
            events.push(event);
        }
    }

    fn image(&mut self, now: &Glance, first: bool, events: &mut Vec<MachineEvent>) {
        if now.life != Some(Life::Up) || now.image_older == self.older {
            return;
        }
        if !first {
            let kind = if now.image_older {
                EventKind::ImageOlder
            } else {
                EventKind::ImageUpdated
            };
            events.push(MachineEvent::new(kind));
        }
        self.older = now.image_older;
    }

    /// Conflicts and reviews that grew; remembered across stops, so a machine
    /// that comes up again with the same copies says nothing new.
    fn projects(&mut self, now: &Glance, first: bool, events: &mut Vec<MachineEvent>) {
        for (name, &(conflicts, review)) in &now.projects {
            // A project's first report since the app looked only sets the mark.
            let Some(&(was_conflicts, was_review)) = self.projects.get(name).filter(|_| !first) else {
                self.projects.insert(name.clone(), (conflicts, review));
                continue;
            };
            if conflicts > was_conflicts {
                events.push(
                    MachineEvent::new(EventKind::SyncConflict)
                        .fact("project", name)
                        .fact("count", conflicts.to_string()),
                );
            }
            if review > was_review {
                events.push(
                    MachineEvent::new(EventKind::ReviewWaiting)
                        .fact("project", name)
                        .fact("count", review.to_string()),
                );
            }
            self.projects.insert(name.clone(), (conflicts, review));
        }
    }
}

const fn fault_code(why: BrowserFault) -> &'static str {
    match why {
        BrowserFault::Failed => "failed",
        BrowserFault::TimedOut => "timed_out",
        BrowserFault::NotInstalled => "not_installed",
    }
}
