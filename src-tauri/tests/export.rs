//! Export seam: writing what the front end exports to the file the user chose.

use codegraph_app_lib::commands::{self, ExportContents};
use tempfile::TempDir;

#[test]
fn text_exports_are_written_as_utf8() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    commands::write_export(&path, ExportContents::Text("{\"nodes\":[\"é\"]}".into())).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"nodes\":[\"é\"]}"
    );
}

#[test]
fn base64_exports_are_decoded_to_bytes() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.png");
    // The PNG signature.
    commands::write_export(&path, ExportContents::Base64("iVBORw0KGgo=".into())).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
    );
}

#[test]
fn invalid_base64_is_an_error_and_writes_nothing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.png");
    let err =
        commands::write_export(&path, ExportContents::Base64("not base64!".into())).unwrap_err();
    assert!(err.contains("base64"), "{err}");
    assert!(!path.exists());
}

#[test]
fn an_unwritable_path_is_an_error_naming_it() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("missing-dir").join("graph.svg");
    let err = commands::write_export(&path, ExportContents::Text("<svg/>".into())).unwrap_err();
    assert!(err.contains("graph.svg"), "{err}");
}

#[test]
fn contents_deserialize_from_the_front_end_shape() {
    let text: ExportContents = serde_json::from_str(r#"{ "text": "<svg/>" }"#).unwrap();
    assert!(matches!(text, ExportContents::Text(t) if t == "<svg/>"));
    let bytes: ExportContents = serde_json::from_str(r#"{ "base64": "AA==" }"#).unwrap();
    assert!(matches!(bytes, ExportContents::Base64(b) if b == "AA=="));
}

#[test]
fn the_save_dialog_offers_the_export_extension() {
    assert_eq!(
        commands::export_filter("shop-main.svg"),
        Some(("SVG".to_string(), "svg".to_string()))
    );
    assert_eq!(
        commands::export_filter("graph.json"),
        Some(("JSON".to_string(), "json".to_string()))
    );
    assert_eq!(commands::export_filter("graph"), None);
}
