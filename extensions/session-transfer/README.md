# anclav session transfer extension

Transfer the active tab's signed-in session (cookies for the current site and its top-level login redirect chain, including `HttpOnly` cookies, plus optional basic language/timezone/screen alignment) into an `anclav` profile over local Native Messaging on this computer: zero network traffic, zero third-party trackers.

## Highlights

- **Per-domain cookie preview**: shows the cookie count next to each site the active tab went through in the last 10 minutes. Only the current site and the sites of its sign-in flow where a form was sent (the identity provider you typed your password into, for example) start ticked. Every other site is listed unticked: sites you only passed through on a redirect (link wrappers such as `google.com/url`, Outlook Safe Links or `l.facebook.com`), and sites you typed, opened from a link or a bookmark, or went back to, which start a new flow. Tick them yourself if you need them.
- **Sites as browsers see them**: domains are grouped into sites with a bundled snapshot of the [Public Suffix List](https://publicsuffix.org/) (`psl.js`), so tenants of shared hosting (`store-a.myshopify.com`, `name.github.io`) are separate sites and never take each other's cookies. Refresh it with `node scripts/extension-psl.mjs <public_suffix_list.dat> "<source and date>"`.
- **Review or quick import**: open the staged snapshot in `anclav` to compare IP, country and fingerprint, or quick-import directly into a running profile.
- **Remembered preferences**: stores your last target profile and fingerprint-alignment toggle locally in `storage.local`.
- **In-popup refresh**: re-queries profiles and active-tab domains without closing the popup after starting a profile or installing the helper.
- **6 built-in locales**: English (`en`), Russian (`ru`), Spanish (`es`), Simplified Chinese (`zh_CN`), Japanese (`ja`), and Korean (`ko`) via native WebExtension `_locales`.

## Setup

In the anclav app, open **Settings → Browser extension** and click **Add to …** on your browser's row. Every browser installed on this computer that can reach the app has its row, with its own icon: Chrome (Beta, Dev, Canary), Chromium, Brave, Edge, Vivaldi, Opera, Opera GX, Arc, Thorium, Firefox (Developer Edition, Nightly), Zen, LibreWolf, Waterfox and Tor Browser (the table is `crates/store-fs/src/native_host_browsers.rs`). The app sets up the local helper, opens the browser at its extensions page, copies the path to load and shows the browser's steps:

- **Chromium-based browsers:** turn on **Developer mode**, click **Load unpacked**, paste the path in the folder picker and click **Select**.
- **Firefox-based browsers:** click **Load Temporary Add-on…**, paste the path (it names `firefox/manifest.json`) and click **Open**. Firefox keeps an add-on loaded this way only until it closes; add it again after a restart.

The row turns to **Works** once the extension talks to the app. Open any signed-in site, click the **anclav** toolbar icon, and click **Transfer to anclav**.

### Updates

The app keeps the extension it gives the browser in its data directory (`browser-extension`) and updates that folder in place, never removing or moving it: a browser keeps an unpacked extension by its folder's path and drops it when the folder is missing at a reload. Every manifest of that copy carries a version drawn from the shipped files. The native host names that version in its replies; when it differs from the running one, the extension reloads itself from the folder (once per version, never during a transfer). It checks when it is added, when the browser starts, every hour (`alarms`) and when the popup opens. A copy loaded from elsewhere (this checkout, an older app's bundle) is not updated by the app; Settings asks to add it again.

### Firefox ids

A Firefox add-on id is a free string that anyone can register on addons.mozilla.org, so the local native host never lets in the fixed id shipped in `manifest.firefox.json`. Each computer draws its own random id instead (kept in the data directory as `firefox-addon-id`), and the app's copy carries it.

### Without the app

Load this folder unpacked in a Chromium browser and run `anclav native-host install --chrome-id <32-char-extension-id>` (the id on the extension's card). For Firefox, run `anclav native-host install`, which registers this computer's id and prints it; set it as `browser_specific_settings.gecko.id` in the Firefox `manifest.json` you load. To let in an add-on you installed under another id, pass that id explicitly with `--firefox-id <id>`. Each install lets in exactly the ids it is given plus the ones anclav's own copy carries (the default Chrome id and this computer's Firefox id); an id from an earlier install that is not given again is no longer let in.

## Removing the native host

```sh
anclav native-host uninstall
```

## Running unit tests

```sh
node --check extensions/session-transfer/psl.js extensions/session-transfer/helpers.js extensions/session-transfer/chain.js extensions/session-transfer/update.js extensions/session-transfer/background.js extensions/session-transfer/popup-icons.js extensions/session-transfer/popup-ui.js extensions/session-transfer/popup.js
node --test extensions/session-transfer/test/*.test.*
```
