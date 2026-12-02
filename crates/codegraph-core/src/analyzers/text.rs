//! Language-agnostic text position helpers.

use super::SourcePos;

/// 0-based line and UTF-16 column of a byte offset in `source`.
pub fn pos_of(source: &str, byte_offset: usize) -> SourcePos {
    let before = &source[..byte_offset];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    SourcePos {
        line: before.matches('\n').count() as u32,
        column: before[line_start..].encode_utf16().count() as u32,
    }
}
