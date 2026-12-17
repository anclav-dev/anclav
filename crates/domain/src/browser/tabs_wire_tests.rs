use super::super::{TABS_MAX, TABS_TOTAL_MAX};
use super::*;

const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const SVG: &str = "data:image/svg+xml;base64,PHN2Zy8+";

fn tab(title: &str, icon: Option<&str>) -> BrowserTab {
    BrowserTab {
        title: title.into(),
        url: "https://docs.example/".into(),
        icon: icon.map(|i| TabIcon::try_from(i.to_owned()).unwrap()),
        active: false,
        sleeping: false,
    }
}

fn list(tabs: Vec<BrowserTab>) -> BrowserTabs {
    let total = u32::try_from(tabs.len()).unwrap();
    BrowserTabs { tabs, total }
}

/// Through the wire as the agent and the VMM see it.
fn wire(u: &TabsUpdate) -> TabsUpdate {
    serde_json::from_str(&serde_json::to_string(u).unwrap()).unwrap()
}

#[test]
fn each_picture_goes_once_and_a_title_change_carries_none() {
    let (mut out, mut into) = (TabsSender::default(), TabsReceiver::default());
    let first = list(vec![
        tab("a", Some(DOT)),
        tab("b", Some(DOT)),
        tab("c", Some(SVG)),
        tab("d", None),
    ]);
    let u = out.update(&first);
    assert_eq!(u.icons.len(), 2, "two pictures, each once");
    assert_eq!(into.take(wire(&u)), first);
    let renamed = list(vec![
        tab("a (1)", Some(DOT)),
        tab("b", Some(DOT)),
        tab("c", Some(SVG)),
        tab("d", None),
    ]);
    let u = out.update(&renamed);
    assert!(u.icons.is_empty(), "the other side has them");
    assert_eq!(into.take(wire(&u)), renamed);
    // A picture that left the list goes again when it comes back.
    let u = out.update(&list(vec![tab("a", Some(DOT))]));
    assert!(u.icons.is_empty());
    into.take(wire(&u));
    let back = list(vec![tab("a", Some(DOT)), tab("c", Some(SVG))]);
    let u = out.update(&back);
    assert_eq!(u.icons.len(), 1);
    assert_eq!(into.take(wire(&u)), back);
}

#[test]
fn a_key_the_receiver_lacks_leaves_its_tab_without_a_picture() {
    let mut out = TabsSender::default();
    let u = out.update(&list(vec![tab("a", Some(DOT))]));
    let mut fresh = TabsReceiver::default();
    let mut without = wire(&u);
    without.icons.clear();
    assert_eq!(fresh.take(without).tabs[0].icon, None);
    // A picture is known by its own key, whatever key it was sent for.
    let mut lying = wire(&u);
    lying.tabs[0].icon = Some(TabIcon::try_from(SVG.to_owned()).unwrap().key());
    assert_eq!(TabsReceiver::default().take(lying).tabs[0].icon, None);
}

#[test]
fn a_huge_list_is_read_without_keeping_it_and_its_count_is_capped() {
    let mut text = String::from(r#"{"total":4294967295,"tabs":["#);
    for i in 0..200_000 {
        if i > 0 {
            text.push(',');
        }
        text.push_str(r#"{"title":"t","url":"u"}"#);
    }
    text.push_str(r#"],"icons":[1,"x",{"a":1}]}"#);
    let u: TabsUpdate = serde_json::from_str(&text).unwrap();
    assert_eq!(u.tabs.len(), TABS_MAX);
    assert_eq!(u.total, TABS_TOTAL_MAX);
    assert!(
        u.icons.is_empty(),
        "what is not a picture is left out, not the list"
    );
}

#[test]
fn an_odd_icon_or_key_costs_only_itself() {
    let u: TabsUpdate = serde_json::from_value(serde_json::json!({
        "tabs": [{ "title": "a", "url": "u", "icon": 7 }, { "title": "b", "url": "u", "icon": "XYZ" }],
        "icons": [DOT, "https://x.example/i.png"],
        "total": 2,
    }))
    .unwrap();
    assert_eq!(u.tabs.len(), 2);
    assert!(u.tabs.iter().all(|t| t.icon.is_none()));
    assert_eq!(u.icons.len(), 1);
}
