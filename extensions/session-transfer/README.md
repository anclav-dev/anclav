# anclav session transfer extension

Transfer the active tab's signed-in session (cookies for the current site and its top-level login redirect chain, including `HttpOnly` cookies, plus optional basic language/timezone/screen alignment) into an `anclav` profile over local Native Messaging on this computer: zero network traffic, zero third-party trackers.

## Highlights

- **Per-domain cookie preview**: shows the cookie count next to each domain in the active tab's sign-in chain so you can uncheck noise domains before transferring.
- **Review or quick import**: open the staged snapshot in `anclav` to compare IP, country and fingerprint, or quick-import directly into a running profile.
- **Remembered preferences**: stores your last target profile and fingerprint-alignment toggle locally in `storage.local`.
- **In-popup refresh**: re-queries profiles and active-tab domains without closing the popup after starting a profile or installing the helper.
- **6 built-in locales**: English (`en`), Russian (`ru`), Spanish (`es`), Simplified Chinese (`zh_CN`), Japanese (`ja`), and Korean (`ko`) via native WebExtension `_locales`.

## Setup (4 steps)

### Chrome / Brave / Chromium

1. Open `chrome://extensions` (or `brave://extensions`) and turn on **Developer mode**.
2. Click **Load unpacked** and select this `extensions/session-transfer` directory.
3. Copy the 32-character extension ID shown on the card, then register the local native host:
   ```sh
   anclav native-host install --chrome-id <32-char-extension-id>
   ```
4. Open any signed-in site, click the **anclav** toolbar icon, verify the checked domains and target profile, and click **Transfer to anclav**.

### Firefox

1. Copy `manifest.firefox.json` over `manifest.json` (in a copy of this folder) so Firefox uses its `gecko.id` (`transfer@anclav.dev`).
2. Open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on…**, and pick the Firefox `manifest.json`.
3. Register the local native host (uses `transfer@anclav.dev` by default):
   ```sh
   anclav native-host install
   ```
4. Open any signed-in site, click the **anclav** toolbar icon, and click **Transfer to anclav**.

## Removing the native host

```sh
anclav native-host uninstall
```

## Running unit tests

```sh
node --check extensions/session-transfer/helpers.js extensions/session-transfer/background.js extensions/session-transfer/popup-icons.js extensions/session-transfer/popup-ui.js extensions/session-transfer/popup.js
node --test extensions/session-transfer/test/*.test.*
```
