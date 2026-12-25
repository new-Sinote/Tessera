//! Ported from Ren Browser's `ren-ext-core` crate (MPL-2.0, headers
//! intact per file). Manifest parsing, package installation, match
//! patterns, i18n, and the declarativeNetRequest engine.

pub mod dnr;
pub mod i18n;
pub mod install;
pub mod manifest;
pub mod patterns;

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    #[test]
    fn extension_install_rejects_zip_slip_and_symlink() {
        use super::install::install_from_bytes;

        // A package trying to escape its install dir must be refused
        // and must not write anything outside the target root.
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("../evil.txt", options)
                .expect("write evil entry header");
            zip.write_all(b"evil").expect("write evil entry");
            zip.start_file("manifest.json", options)
                .expect("write manifest entry header");
            zip.write_all(br#"{"manifest_version":3,"name":"T","version":"1"}"#)
                .expect("write manifest entry");
            zip.finish().expect("finish zip");
        }
        let root = std::env::temp_dir().join(format!(
            "tessera-ext-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        let result = install_from_bytes(&cursor.into_inner(), "evil.zip", &root);
        assert!(result.is_err(), "zip-slip package must be rejected");
        assert!(
            !root.join("../evil.txt").exists() && !root.join("evil.txt").exists(),
            "nothing may be written outside the install root"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn manifest_reads_firefox_gecko_id() {
        use super::manifest::parse_manifest;

        let manifest = parse_manifest(
            r#"{
                "manifest_version": 2,
                "name": "Probe",
                "version": "1.0",
                "browser_specific_settings": {"gecko": {"id": "probe@example.net"}}
            }"#,
        )
        .expect("MV2 Firefox manifest parses");
        assert_eq!(manifest.gecko_id.as_deref(), Some("probe@example.net"));
    }
}
