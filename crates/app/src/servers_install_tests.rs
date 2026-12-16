use std::num::NonZeroU16;

use anclav_domain::{KeyName, Location, ServerHost, ServerKey, ServerName, ServerProblem, ServerUser};

use super::*;
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::fakes::{
    FAKE_FOLDER, FAKE_PART_SHA, FakeHost, FakeParts, FakeRemote, FakeSecrets, FakeServers, FakeStore,
    FakeVault,
};
use crate::profiles::ProfileService;

const GOOD: &str = "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\nfree_kib=209715200\n\
                    systemd_user=yes\ngocryptfs=no\nlinger=no\n";

#[derive(Default)]
struct World {
    profiles: FakeStore,
    servers: FakeServers,
    remote: FakeRemote,
    secrets: FakeSecrets,
    parts: FakeParts,
}

impl World {
    fn svc(&self) -> ServersService<'_, FakeStore, FakeServers, FakeRemote, FakeSecrets> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.secrets,
        }
    }

    fn server(&self, probe: &str) -> ServerId {
        let s = Server::new(
            ServerId::try_from("00112233aabbccdd").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            NonZeroU16::new(22).unwrap(),
            ServerUser::try_from("deploy").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        self.servers.save(&s).unwrap();
        *self.remote.probe.borrow_mut() = probe.to_owned();
        s.id
    }

    fn install(&self, id: &ServerId) -> (Result<Server, AppError>, Vec<InstallStep>) {
        let mut steps = Vec::new();
        let done = self.svc().install(id, &self.parts, &mut |s| steps.push(s));
        (done, steps)
    }
}

#[test]
fn a_first_install_uploads_the_checked_tarball_unpacks_and_puts_it_in_place() {
    let w = World::default();
    let id = w.server(GOOD);
    let (done, steps) = w.install(&id);
    done.unwrap();
    assert_eq!(
        steps,
        vec![
            InstallStep::Checking,
            InstallStep::Uploading { sent: 0, total: 1000 },
            InstallStep::Uploading { sent: 1, total: 1000 },
            InstallStep::Unpacking,
            InstallStep::Installing,
        ]
    );
    let to = format!("{FAKE_FOLDER}/versions/0.1.0.tar.gz");
    assert_eq!(*w.remote.uploads.borrow(), vec![(to, FAKE_PART_SHA.to_owned())]);
    let scripts = w.remote.scripts.borrow();
    assert_eq!(scripts.len(), 3, "{scripts:?}");
    assert!(scripts[0].contains("pwd -P"));
    assert!(scripts[1].contains(&format!("echo {FAKE_PART_SHA} > 0.1.0.new/.sha256")));
    assert!(scripts[2].contains(&format!("{FAKE_FOLDER}/versions/0.1.0/anclav-remote install")));
}

#[test]
fn a_version_already_unpacked_is_not_sent_again() {
    let w = World::default();
    let id = w.server(GOOD);
    *w.remote.unpacked.borrow_mut() = Some(FAKE_PART_SHA.to_owned());
    let (done, steps) = w.install(&id);
    done.unwrap();
    assert_eq!(steps, vec![InstallStep::Checking, InstallStep::Installing]);
    assert!(w.remote.uploads.borrow().is_empty());
    // Another build of the same version is sent and unpacked again.
    *w.remote.unpacked.borrow_mut() = Some("b".repeat(64));
    let (_, steps) = w.install(&id);
    assert!(steps.contains(&InstallStep::Unpacking));
}

#[test]
fn a_server_machines_cannot_run_on_gets_nothing() {
    let w = World::default();
    let id = w.server(&GOOD.replace("systemd_user=yes", "systemd_user=no"));
    let (done, _) = w.install(&id);
    assert!(matches!(done, Err(AppError::ServerUnusable(name)) if name == "box"));
    assert!(w.remote.scripts.borrow().is_empty());
    assert!(w.remote.uploads.borrow().is_empty());
}

#[test]
fn an_architecture_this_build_has_no_part_for_is_said_so() {
    let w = World::default();
    let id = w.server(&GOOD.replace("aarch64", "x86_64"));
    let (done, _) = w.install(&id);
    assert!(matches!(done, Err(AppError::NoServerPart { arch: "x86_64" })));
}

#[test]
fn the_helpers_words_reach_the_page_when_it_cannot_finish() {
    let w = World::default();
    let id = w.server(GOOD);
    *w.remote.fails.borrow_mut() = Some(("install --data".into(), "lingering is off\n".into()));
    let (done, _) = w.install(&id);
    assert!(
        matches!(&done, Err(AppError::ServerPartFailed { server, step, said })
            if server == "box" && *step == "installing" && said == "lingering is off"),
        "{done:?}"
    );
}

#[test]
fn uninstalling_waits_for_the_profiles_there_to_go() {
    let w = World::default();
    let id = w.server(&GOOD.replace("linger=no", "linger=yes"));
    let vault = FakeVault::default();
    let profiles = ProfileService::new(&w.profiles, &FakeHost, &vault);
    let device = profiles.draw(&mut StdRng::seed_from_u64(1));
    let p = profiles
        .create_with(
            "Night",
            device,
            profiles.new_resources(),
            Location::Server(id.clone()),
        )
        .unwrap();
    assert!(matches!(
        w.svc().uninstall(&id),
        Err(AppError::ServerInUse { .. })
    ));
    assert!(w.remote.scripts.borrow().is_empty());
    w.profiles.delete(&p.id).unwrap();
    let after = w.svc().uninstall(&id).unwrap();
    assert!(after.usable());
    assert!(w.remote.scripts.borrow()[0].contains("anclav-remote\" uninstall --data"));
    let ServerHealth::Checked { facts } = after.health else {
        unreachable!()
    };
    assert!(!facts.problems().contains(&ServerProblem::NoLinger));
}

#[test]
fn a_root_server_can_install_the_remote_part() {
    let w = World::default();
    let s = Server::new(
        ServerId::try_from("00112233aabbccde").unwrap(),
        ServerName::try_from("root-box").unwrap(),
        ServerHost::try_from("root.example.com").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("root").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    w.servers.save(&s).unwrap();
    *w.remote.probe.borrow_mut() = GOOD.to_owned();
    let (done, steps) = w.install(&s.id);
    let installed = done.unwrap();
    assert!(installed.is_root());
    assert!(steps.contains(&InstallStep::Installing));
}
