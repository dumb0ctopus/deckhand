//! Gives the program its icon, its version (the app's), and a manifest that asks for no admin rights.

use std::{env, fs, path::Path};

fn main() {
    // Load Windows' own libraries from System32 only, never from the folder the program sits in, which
    // for a download is one that anything else can be saved to.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // Without this, setup would need a runtime that a new PC may not have yet.
    static_vcruntime::metabuild();
    println!("cargo:rerun-if-changed=../Cargo.toml");
    println!("cargo:rerun-if-changed=../icons/icon.ico");
    let manifest = fs::read_to_string("../Cargo.toml").expect("the app's Cargo.toml");
    let version = manifest
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|l| l.split('"').next())
        .expect("the app's version");
    println!("cargo:rustc-env=APP_VERSION={version}");

    let mut parts: Vec<&str> = version.split(['.', '-']).filter(|p| p.parse::<u16>().is_ok()).collect();
    parts.resize(4, "0");
    let numbers = parts.join(",");
    let out = env::var("OUT_DIR").unwrap();
    let icon = fs::canonicalize("../icons/icon.ico").unwrap().display().to_string();
    let icon = icon.trim_start_matches(r"\\?\").replace('\\', "\\\\");
    fs::write(
        Path::new(&out).join("setup.manifest"),
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>"#,
    )
    .unwrap();
    let rc = Path::new(&out).join("setup.rc");
    fs::write(
        &rc,
        format!(
            r#"1 ICON "{icon}"
1 24 "setup.manifest"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "DeckHand Setup"
      VALUE "ProductName", "DeckHand"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE).manifest_required().unwrap();
}
