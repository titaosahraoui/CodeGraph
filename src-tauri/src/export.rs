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
