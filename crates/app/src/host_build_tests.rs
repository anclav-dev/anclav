use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use anclav_domain::{FolderGuard, Location, Profile, ProfileId, ProjectError, ServerId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeStore, FakeVault};
use crate::profiles::{ProfileService, ProjectOptions};

const VALID_DIGEST_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const VALID_DIGEST_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

#[derive(Default)]
struct FakeTrustStore {
    entries: RefCell<BTreeMap<(String, String), HostBuildApproval>>,
    locks_taken: Cell<usize>,
    held: Rc<Cell<bool>>,
}

struct LockGuard(Rc<Cell<bool>>);

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl HostBuildTrustStore for FakeTrustStore {
    fn get(&self, profile: &ProfileId, project: &str) -> PortResult<Option<HostBuildApproval>> {
        Ok(self
            .entries
            .borrow()
            .get(&(profile.as_str().to_owned(), project.to_owned()))
            .cloned())
    }

    fn set(&self, profile: &ProfileId, project: &str, approval: &HostBuildApproval) -> PortResult<()> {
        assert!(self.held.get(), "set must run while trust store lock is held");
        self.entries.borrow_mut().insert(
            (profile.as_str().to_owned(), project.to_owned()),
            approval.clone(),
        );
        Ok(())
    }

    fn revoke(&self, profile: &ProfileId, project: &str) -> PortResult<bool> {
        assert!(self.held.get(), "revoke must run while trust store lock is held");
        Ok(self
            .entries
            .borrow_mut()
            .remove(&(profile.as_str().to_owned(), project.to_owned()))
            .is_some())
    }

    fn revoke_profile(&self, profile: &ProfileId) -> PortResult<()> {
        assert!(
            self.held.get(),
            "revoke_profile must run while trust store lock is held"
        );
        self.entries
            .borrow_mut()
            .retain(|(p, _), _| p != profile.as_str());
        Ok(())
    }

    fn lock(&self) -> PortResult<HostBuildTrustLock> {
        assert!(!self.held.get(), "re-entrant trust store lock would deadlock");
        self.locks_taken.set(self.locks_taken.get() + 1);
        self.held.set(true);
        Ok(HostBuildTrustLock::new(LockGuard(self.held.clone())))
    }
}

struct FakeRunner {
    expected_digest: String,
    seen: RefCell<Vec<HostBuildRequest>>,
}

impl FakeRunner {
    fn new(expected_digest: &str) -> Self {
        Self {
            expected_digest: expected_digest.to_owned(),
            seen: RefCell::new(Vec::new()),
        }
    }
}

impl HostBuildRunner for FakeRunner {
    fn run(&self, request: &HostBuildRequest) -> PortResult<HostBuildOutcome> {
        self.seen.borrow_mut().push(request.clone());
        match &request.approved {
            Some(a) if a.digest == self.expected_digest => Ok(HostBuildOutcome::Completed {
                exit_code: 0,
                timed_out: false,
                redacted_stdout: "ok\n".into(),
                redacted_stderr: String::new(),
                duration_ms: 42,
                stdout_truncated: false,
                stderr_truncated: false,
            }),
            _ => Ok(HostBuildOutcome::NeedsApproval {
                changed_scripts: vec!["Cargo.toml".into(), "build.rs".into()],
                digest: self.expected_digest.clone(),
            }),
        }
    }
}

fn guard() -> FolderGuard {
    FolderGuard {
        home: PathBuf::from("/Users/dev"),
        data_dir: PathBuf::from("/Users/dev/Library/Application Support/Anclav"),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    }
}

fn make_local_profile_with_project(store: &FakeStore, name: &str, project_path: &str, seed: u64) -> Profile {
    let vault = FakeVault::default();
    let psvc = ProfileService::new(store, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(seed);
    let p = psvc.create(name, &mut rng).unwrap();
    let g = guard();
    psvc.add_project(
        &p.id,
        PathBuf::from(project_path),
        ProjectOptions {
            name: None,
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &g,
        },
        &mut rng,
    )
    .unwrap()
}

#[test]
fn script_gated_flow_pauses_then_runs_after_approval() {
    let profiles = FakeStore::default();
    let trust = FakeTrustStore::default();
    let runner = FakeRunner::new(VALID_DIGEST_A);
    let profile = make_local_profile_with_project(&profiles, "mac-dev", "/Users/dev/code/demo", 1);
    let svc = HostBuildService::new(&profiles, &trust, &runner);

    let first = svc
        .run(&profile.id, "demo", program("cargo"), vec!["check".into()])
        .unwrap();
    assert_eq!(
        first,
        HostBuildOutcome::NeedsApproval {
            changed_scripts: vec!["Cargo.toml".into(), "build.rs".into()],
            digest: VALID_DIGEST_A.to_owned(),
        }
    );

    let approval = svc
        .approve(
            &profile.id,
            "demo",
            VALID_DIGEST_A,
            BTreeMap::from([
                ("build.rs".into(), VALID_DIGEST_B.into()),
                ("Cargo.toml".into(), VALID_DIGEST_A.into()),
                (" ".into(), VALID_DIGEST_A.into()),
                ("bad.sh".into(), "not-a-sha256".into()),
            ]),
        )
        .unwrap();
    assert_eq!(approval.digest, VALID_DIGEST_A);
    assert_eq!(
        approval.scripts,
        BTreeMap::from([
            ("Cargo.toml".into(), VALID_DIGEST_A.into()),
            ("build.rs".into(), VALID_DIGEST_B.into()),
        ])
    );
    assert_eq!(trust.locks_taken.get(), 1);
    assert!(!trust.held.get());

    let second = svc
        .run(&profile.id, "demo", program("cargo"), vec!["check".into()])
        .unwrap();
    assert_eq!(
        second,
        HostBuildOutcome::Completed {
            exit_code: 0,
            timed_out: false,
            redacted_stdout: "ok\n".into(),
            redacted_stderr: String::new(),
            duration_ms: 42,
            stdout_truncated: false,
            stderr_truncated: false,
        }
    );
    let seen = runner.seen.borrow();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].host_project_dir, PathBuf::from("/Users/dev/code/demo"));
    assert_eq!(
        seen[1].approved.as_ref().map(|a| a.digest.as_str()),
        Some(VALID_DIGEST_A)
    );
}

#[test]
fn rejects_missing_profile_and_unbound_project_while_allowing_server_profiles() {
    let profiles = FakeStore::default();
    let trust = FakeTrustStore::default();
    let runner = FakeRunner::new(VALID_DIGEST_A);
    let svc = HostBuildService::new(&profiles, &trust, &runner);

    let missing = ProfileId::try_from("ghost").unwrap();
    assert!(matches!(
        svc.run(&missing, "demo", program("swift"), vec!["build".into()]),
        Err(AppError::NotFound(id)) if id == missing
    ));

    let vault = FakeVault::default();
    let psvc = ProfileService::new(&profiles, &FakeHost, &vault);
    let mut rng = StdRng::seed_from_u64(2);
    let server_profile = psvc
        .create_with(
            "remote-box",
            psvc.draw(&mut rng),
            psvc.new_resources(),
            Location::Server(ServerId::generate(&mut rng)),
        )
        .unwrap();
    assert!(matches!(
        svc.run(&server_profile.id, "demo", program("cargo"), vec!["check".into()]),
        Err(AppError::Project(ProjectError::NotFound(name))) if name == "demo"
    ));
    let g = guard();
    psvc.add_project(
        &server_profile.id,
        PathBuf::from("/Users/dev/code/remote-app"),
        ProjectOptions {
            name: Some("demo"),
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &g,
        },
        &mut rng,
    )
    .unwrap();
    let approved = svc
        .approve(&server_profile.id, "demo", VALID_DIGEST_A, BTreeMap::new())
        .unwrap();
    assert_eq!(approved.digest, VALID_DIGEST_A);
    assert!(matches!(
        svc.run(&server_profile.id, "demo", program("cargo"), vec!["check".into()]),
        Ok(HostBuildOutcome::Completed { exit_code: 0, .. })
    ));

    let local = make_local_profile_with_project(&profiles, "local-box", "/Users/dev/code/app", 3);
    assert!(matches!(
        svc.run(&local.id, "other", program("cargo"), vec!["check".into()]),
        Err(AppError::Project(ProjectError::NotFound(name))) if name == "other"
    ));
    assert!(matches!(
        svc.approve(&local.id, "other", VALID_DIGEST_A, BTreeMap::new()),
        Err(AppError::Project(ProjectError::NotFound(name))) if name == "other"
    ));
}

#[test]
fn strict_digest_validation_and_malformed_stored_digest_fail_closed() {
    let profiles = FakeStore::default();
    let trust = FakeTrustStore::default();
    let runner = FakeRunner::new(VALID_DIGEST_A);
    let profile = make_local_profile_with_project(&profiles, "dev", "/Users/dev/code/demo", 4);
    let svc = HostBuildService::new(&profiles, &trust, &runner);

    for bad in [
        "",
        "abcd",
        &VALID_DIGEST_A.to_ascii_uppercase(),
        &format!("{VALID_DIGEST_A}0"),
        &format!("{}g", &VALID_DIGEST_A[..63]),
        &format!(" {}", &VALID_DIGEST_A[..63]),
    ] {
        assert!(
            matches!(
                svc.approve(&profile.id, "demo", bad, BTreeMap::new()),
                Err(AppError::InvalidTrustDigest)
            ),
            "digest {bad:?} must be rejected"
        );
    }

    // Tampered on-disk digest must be ignored (fail closed -> NeedsApproval).
    trust.entries.borrow_mut().insert(
        (profile.id.as_str().to_owned(), "demo".to_owned()),
        HostBuildApproval {
            digest: "NOT-A-VALID-DIGEST".into(),
            approved_at: 1,
            scripts: BTreeMap::new(),
        },
    );
    let outcome = svc
        .run(&profile.id, "demo", program("cargo"), vec!["check".into()])
        .unwrap();
    assert!(matches!(outcome, HostBuildOutcome::NeedsApproval { .. }));
    assert!(runner.seen.borrow()[0].approved.is_none());
}

#[test]
fn revoke_and_revoke_profile_clear_only_targeted_entries_under_lock() {
    let profiles = FakeStore::default();
    let trust = FakeTrustStore::default();
    let runner = FakeRunner::new(VALID_DIGEST_A);
    let p1 = make_local_profile_with_project(&profiles, "one", "/Users/dev/code/a", 5);
    let p2 = make_local_profile_with_project(&profiles, "two", "/Users/dev/code/b", 6);
    let svc = HostBuildService::new(&profiles, &trust, &runner);

    svc.approve(
        &p1.id,
        "a",
        VALID_DIGEST_A,
        BTreeMap::from([("Cargo.toml".into(), VALID_DIGEST_A.into())]),
    )
    .unwrap();
    svc.approve(
        &p2.id,
        "b",
        VALID_DIGEST_B,
        BTreeMap::from([("Package.swift".into(), VALID_DIGEST_B.into())]),
    )
    .unwrap();

    assert!(svc.revoke(&p1.id, "a").unwrap());
    assert!(!svc.revoke(&p1.id, "a").unwrap());
    assert!(svc.approval(&p1.id, "a").unwrap().is_none());
    assert_eq!(
        svc.approval(&p2.id, "b").unwrap().map(|a| a.digest),
        Some(VALID_DIGEST_B.to_owned())
    );

    svc.revoke_profile(&p2.id).unwrap();
    assert!(svc.approval(&p2.id, "b").unwrap().is_none());
    assert!(!trust.held.get());
    assert_eq!(trust.locks_taken.get(), 5);
}

fn program(name: &str) -> HostBuildProgram {
    HostBuildProgram::try_from(name).unwrap()
}

#[test]
fn any_plain_program_name_is_a_program_and_paths_are_not() {
    for raw in ["cargo", "xcodebuild", "clang++", "swift-build", "python3.9"] {
        let parsed = program(raw);
        assert_eq!(parsed.as_str(), raw);
        assert_eq!(parsed.to_string(), raw);
    }
    for bad in ["", "/bin/sh", "../x", "-rf", ".x", "a b"] {
        assert!(
            matches!(HostBuildProgram::try_from(bad), Err(AppError::UnsupportedBuildTool(t)) if t == bad),
            "{bad}"
        );
    }
}
