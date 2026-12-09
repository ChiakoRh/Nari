// SPDX-License-Identifier: GPL-3.0-or-later

//! Embeds the icon and version block into the executable. Without a resource
//! the shortcut, the taskbar and Explorer all fall back to the generic
//! application icon.

fn main() {
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/nari.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    #[cfg(windows)]
    {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let mut parts: Vec<String> = version.split('.').map(str::to_string).collect();
        while parts.len() < 4 {
            parts.push("0".to_string());
        }
        let numeric = parts.join(",");
        // rc.exe reads the path out of a C string, so every backslash is doubled.
        let icon = icon
            .canonicalize()
            .unwrap_or(icon)
            .display()
            .to_string()
            .replace('\\', "\\\\");

        let rc = format!(
            r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
{{
  BLOCK "StringFileInfo"
  {{
    BLOCK "040904B0"
    {{
      VALUE "FileDescription", "Nari"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "Nari"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
    }}
  }}
  BLOCK "VarFileInfo"
  {{
    VALUE "Translation", 0x409, 1200
  }}
}}
"#
        );

        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"))
            .join("nari.rc");
        std::fs::write(&out, rc).expect("write resource script");
        let _ = embed_resource::compile(&out, embed_resource::NONE);
    }
}
