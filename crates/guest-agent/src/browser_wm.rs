//! The browser's window manager in its display (ADR 0009): its settings,
//! written into the screen's folder before each start.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, fchown};

/// Window manager config, in the screen's folder (memory, seen as `/run/view/openbox-rc.xml`).
pub const OPENBOX_RC: &str = "/run/browser/view/openbox-rc.xml";
/// Minimal window manager config: borderless maximized normal windows so the
/// browser fills `Xvnc` edge-to-edge on every dynamic resize while keeping
/// dialogs usable and `Alt+Tab` / `Alt+Shift+Tab` window switching active.
pub const OPENBOX_RC_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<openbox_config xmlns="http://openbox.org/3.4/rc">
  <resistance><strength>0</strength><screen_edge_strength>0</screen_edge_strength></resistance>
  <focus><focusNew>yes</focusNew><followMouse>no</followMouse></focus>
  <placement><policy>Smart</policy><center>yes</center><monitor>Primary</monitor></placement>
  <theme><keepBorder>no</keepBorder></theme>
  <desktops><number>1</number><firstdesk>1</firstdesk><popupTime>0</popupTime></desktops>
  <margins><top>0</top><bottom>0</bottom><left>0</left><right>0</right></margins>
  <keyboard>
    <keybind key="A-Tab">
      <action name="NextWindow"><dialog>none</dialog><bar>no</bar>
        <finalactions><action name="Focus"/><action name="Raise"/><action name="Unshade"/></finalactions>
      </action>
    </keybind>
    <keybind key="A-S-Tab">
      <action name="PreviousWindow"><dialog>none</dialog><bar>no</bar>
        <finalactions><action name="Focus"/><action name="Raise"/><action name="Unshade"/></finalactions>
      </action>
    </keybind>
  </keyboard>
  <mouse>
    <context name="Client">
      <mousebind button="Left" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
      <mousebind button="Middle" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
      <mousebind button="Right" action="Press"><action name="Focus"/><action name="Raise"/></mousebind>
    </context>
  </mouse>
  <applications>
    <application type="normal"><decor>no</decor><maximized>yes</maximized></application>
  </applications>
</openbox_config>
"#;

/// Writes [`OPENBOX_RC_XML`] at [`OPENBOX_RC`] afresh, owned by the user and
/// readable by all. The folder is the user's: whatever is there goes first,
/// and the file is made new, so a link put there is never followed.
pub fn write_config(uid: u32, gid: u32) -> std::io::Result<()> {
    match fs::remove_file(OPENBOX_RC) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(OPENBOX_RC)?;
    file.write_all(OPENBOX_RC_XML.as_bytes())?;
    fchown(&file, Some(uid), Some(gid))
}
