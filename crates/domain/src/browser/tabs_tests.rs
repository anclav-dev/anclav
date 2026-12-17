use super::*;

const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn icon_of(bytes: usize) -> String {
    let body = "A".repeat(bytes.div_ceil(4) * 4);
    format!("data:image/png;base64,{body}")
}

#[test]
fn only_small_base64_pictures_are_kept_as_icons() {
    assert!(TabIcon::try_from(DOT.to_owned()).is_ok());
    assert!(TabIcon::try_from("data:image/svg+xml;base64,PHN2Zy8+".to_owned()).is_ok());
    for bad in [
        "https://example.com/favicon.ico",
        "data:text/html;base64,PGI+",
        "data:image/png,plain",
        "data:image/png;base64,",
        "data:image/png;base64,***",
        "chrome://global/skin/icons/defaultFavicon.svg",
    ] {
        assert_eq!(TabIcon::try_from(bad.to_owned()), Err(TabIconError), "{bad}");
    }
    assert!(TabIcon::try_from(icon_of(TAB_ICON_MAX + 8)).is_err());
}

#[test]
fn a_tab_keeps_what_fits_and_drops_a_bad_icon() {
    let long_title = "é".repeat(TAB_TITLE_MAX + 50);
    let long_url = format!("https://x.example/{}", "ж".repeat(TAB_URL_MAX));
    let json = serde_json::json!({
        "title": long_title, "url": long_url, "icon": "https://x.example/i.png",
        "active": true, "sleeping": false, "extra": 1,
    });
    let tab: BrowserTab = serde_json::from_value(json).unwrap();
    assert_eq!(tab.title.chars().count(), TAB_TITLE_MAX);
    assert!(tab.url.len() <= TAB_URL_MAX && tab.url.starts_with("https://x.example/"));
    assert_eq!(tab.icon, None);
    assert!(tab.active && !tab.sleeping);
}

#[test]
fn a_list_keeps_at_most_its_cap_and_counts_every_tab() {
    let tabs: Vec<_> = (0..TABS_MAX + 7)
        .map(|i| serde_json::json!({ "title": format!("t{i}"), "url": "about:blank" }))
        .collect();
    let list: BrowserTabs = serde_json::from_value(serde_json::json!({ "tabs": tabs })).unwrap();
    assert_eq!(list.tabs.len(), TABS_MAX);
    assert_eq!(list.total, u32::try_from(TABS_MAX + 7).unwrap());
    let empty: BrowserTabs = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, BrowserTabs::default());
}

#[test]
fn icons_past_the_lists_budget_are_dropped() {
    let icon = icon_of(TAB_ICON_MAX - 64);
    let tabs: Vec<_> = (0..TABS_MAX)
        .map(|_| serde_json::json!({ "title": "t", "url": "u", "icon": icon }))
        .collect();
    let list: BrowserTabs = serde_json::from_value(serde_json::json!({ "tabs": tabs })).unwrap();
    let kept: usize = list
        .tabs
        .iter()
        .filter_map(|t| t.icon.as_ref())
        .map(|i| i.as_str().len())
        .sum();
    assert!(kept <= TAB_ICONS_MAX);
    assert!(list.tabs[0].icon.is_some() && list.tabs[TABS_MAX - 1].icon.is_none());
}

#[test]
fn a_list_reads_back_as_it_was_written() {
    let list = BrowserTabs {
        tabs: vec![BrowserTab {
            title: "Docs".into(),
            url: "https://docs.example/".into(),
            icon: Some(TabIcon::try_from(DOT.to_owned()).unwrap()),
            active: true,
            sleeping: false,
        }],
        total: 1,
    };
    let json = serde_json::to_string(&list).unwrap();
    assert_eq!(serde_json::from_str::<BrowserTabs>(&json).unwrap(), list);
}
