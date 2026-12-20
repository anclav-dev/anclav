//! Embeds the `anclav` icon, Windows version metadata, and application manifest
//! (`asInvoker`, `PerMonitorV2` DPI awareness, Common-Controls v6, Win10/11
//! compatibility) into `anclav-win-setup.exe`.

#[cfg(windows)]
const APP_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="anclav.win.setup" type="win32"/>
  <description>anclav Setup</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#;

#[cfg(windows)]
#[allow(clippy::print_stdout)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::Path;

    let icon = Path::new("../../apps/desktop/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let mut res = tauri_winres::WindowsResource::new();
    if icon.is_file() {
        res.set_icon(&icon.to_string_lossy());
    }
    res.set_manifest(APP_MANIFEST);
    res.set("ProductName", "anclav");
    res.set("FileDescription", "anclav Setup");
    res.set("LegalCopyright", "AGPL-3.0-only");
    res.set("OriginalFilename", "anclav-setup.exe");
    res.compile()?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
