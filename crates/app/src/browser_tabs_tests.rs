use anclav_domain::{BrowserTab, BrowserTabs};

use super::*;
use crate::browser::tests::made;
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};

fn docs() -> BrowserTabs {
    BrowserTabs {
        tabs: vec![BrowserTab {
            title: "Docs".into(),
            url: "https://docs.example/".into(),
            icon: None,
            active: true,
            sleeping: false,
        }],
        total: 1,
    }
}

fn open_with(tabs: u32) -> BrowserStatus {
    BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs,
    }
}

#[test]
fn the_tabs_of_a_running_browser_are_asked_for_once_it_told_them() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    *runtime.tabs.borrow_mut() = docs();
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    runtime.set_browser(Some(open_with(0)));
    assert_eq!(svc.tabs(&p.id).unwrap(), BrowserTabs::default(), "never told yet");
    assert!(runtime.calls.borrow().is_empty(), "the machine was not asked");
    runtime.set_browser(Some(open_with(2)));
    assert_eq!(svc.tabs(&p.id).unwrap(), docs());
}

#[test]
fn a_closed_browser_a_stopped_or_an_older_machine_has_no_tabs_and_no_error() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    *runtime.tabs.borrow_mut() = docs();
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    assert_eq!(svc.tabs(&p.id).unwrap(), BrowserTabs::default(), "stopped");
    runtime.set_ready(&p.id);
    runtime.set_browser(Some(BrowserStatus::Stopped {
        closed_unused: Some(std::time::Duration::from_secs(600)),
    }));
    assert_eq!(svc.tabs(&p.id).unwrap(), BrowserTabs::default(), "closed");
    runtime.set_browser(Some(open_with(3)));
    *runtime.outdated.borrow_mut() = true;
    assert_eq!(svc.tabs(&p.id).unwrap(), BrowserTabs::default(), "older VMM");
    assert!(runtime.calls.borrow().is_empty(), "none of them was asked");
}
