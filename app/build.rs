//! Bettet die mitgelieferten Beispieltexte ein, schon in Absätze zerlegt und mit Brotli komprimiert, und gibt der .exe unter
//! Windows Icon und Versionsangaben. So braucht die App zur Laufzeit keine Dateien neben sich.

use std::path::PathBuf;

/// Startet mit normalen Rechten, also ohne Administrator-Abfrage, und bleibt auf hochskalierten Bildschirmen scharf.
#[cfg(windows)]
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=../beispieltexte");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-env-changed=HUMANIZER_BUILD");

    for group in ["sachlich", "bericht", "locker"] {
        let texts = humanizer_core::store::load_texts(&root.join("beispieltexte").join(group));
        let pool = humanizer_core::text::paragraph_pool(&texts);
        let data =
            serde_json::to_vec(&serde_json::json!({"texte": texts.len(), "pool": pool})).unwrap();
        // Brotli mit großem Fenster: deutlich kleiner als Deflate, der Entpacker ist klein und ohne C-Code.
        let mut packed = Vec::new();
        let params = brotli::enc::BrotliEncoderParams {
            quality: 11,
            lgwin: 24,
            ..Default::default()
        };
        brotli::BrotliCompress(&mut &data[..], &mut packed, &params).unwrap();
        std::fs::write(out.join(format!("pool_{group}.bin")), packed).unwrap();
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(root.join("assets").join("icon.ico").to_str().unwrap());
            res.set("ProductName", "Humanizer");
            res.set(
                "FileDescription",
                "Humanizer: deutsche Texte lokal umschreiben",
            );
            res.set("LegalCopyright", "MIT-Lizenz");
            res.set("OriginalFilename", "Humanizer.exe");
            res.set_manifest(MANIFEST);
            res.compile().expect("Windows-Ressourcen");
        }
    }
}
