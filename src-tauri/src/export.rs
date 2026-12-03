//! Writing an export (graph image or JSON) to the file the user chose.

use base64::Engine;
use serde::Deserialize;
use std::path::Path;

/// An export as the front end sends it: text (SVG, JSON) or base64 bytes (PNG).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportContents {
    Text(String),
    Base64(String),
}

/// The save-dialog filter for `file_name`: its extension's label (`SVG`) and
/// the extension itself; `None` without an extension.
pub fn export_filter(file_name: &str) -> Option<(String, String)> {
    let ext = Path::new(file_name).extension()?.to_str()?;
    Some((ext.to_uppercase(), ext.to_string()))
}

/// Writes `contents` to `path`, decoding base64 first; nothing is written
/// if it does not decode.
pub fn write_export(path: &Path, contents: ExportContents) -> Result<(), String> {
    let bytes = match contents {
        ExportContents::Text(text) => text.into_bytes(),
        ExportContents::Base64(data) => base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| format!("the export is not valid base64: {e}"))?,
    };
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
