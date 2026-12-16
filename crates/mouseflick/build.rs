//! Puts the icons and the version into `MouseFlick.exe`.
//!
//! Icon 1 is the program's, and the tray icon; icon 2 is the tray icon while
//! gestures are paused. Both are made from `assets/*.svg`.

use std::path::Path;
use std::{env, fs};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    // The resource compiler takes names relative to its script; copied next
    // to it, the icons are found whatever the checkout's folder is called.
    for icon in ["mouseflick.ico", "mouseflick-paused.ico"] {
        let source = Path::new("../../assets").join(icon);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, out.join(icon)).unwrap();
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = format!("{},0", version.split('-').next().unwrap().replace('.', ","));
    let script = format!(
        r#"1 ICON "mouseflick.ico"
2 ICON "mouseflick-paused.ico"

1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "MouseFlick"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "MouseFlick"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "MouseFlick.exe"
      VALUE "ProductName", "MouseFlick"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = out.join("mouseflick.rc");
    fs::write(&path, script).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_required().unwrap();
}
