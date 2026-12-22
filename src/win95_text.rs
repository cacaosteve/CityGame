//! Win95 `DATA\TEXT_USA.{DAT,IDX}` records, read by PE `0x42c5a0("TEXT", id)`.
//!
//! The index is little-endian `(id, offset)` rows; a record runs to the next
//! row's offset (or the end of the data file).

use anyhow::{Context, Result, ensure};
use std::path::Path;

/// `About SimCity 2000` credits (`0x4076e0` loads `TEXT` record `0x80`).
pub(crate) const PE_ABOUT_CREDITS_RECORD: u32 = 0x80;

pub(crate) fn pe_text_record<'a>(data: &'a [u8], index: &[u8], id: u32) -> Result<&'a [u8]> {
    ensure!(
        !index.is_empty() && index.len().is_multiple_of(8),
        "invalid TEXT index length"
    );
    let rows: Vec<(u32, usize)> = index
        .as_chunks::<8>()
        .0
        .iter()
        .map(|row| {
            (
                u32::from_le_bytes(row[..4].try_into().unwrap()),
                u32::from_le_bytes(row[4..].try_into().unwrap()) as usize,
            )
        })
        .collect();
    let n = rows
        .iter()
        .position(|&(entry, _)| entry == id)
        .with_context(|| format!("missing TEXT record {id:#x}"))?;
    let start = rows[n].1;
    let end = rows.get(n + 1).map_or(data.len(), |&(_, offset)| offset);
    ensure!(
        start <= end && end <= data.len(),
        "TEXT record outside file"
    );
    Ok(&data[start..end])
}

/// `DrawText` lines of a CR/LF record; the trailing break adds no line.
pub(crate) fn pe_text_lines(record: &[u8]) -> Vec<String> {
    let text = crate::city::win1252::decode(record);
    let text = text.strip_suffix("\r\n").unwrap_or(&text);
    text.split("\r\n").map(str::to_owned).collect()
}

pub(crate) fn load_pe_about_credits(data: &Path, index: &Path) -> Result<Vec<String>> {
    let bytes = std::fs::read(data).with_context(|| format!("reading {}", data.display()))?;
    let rows = std::fs::read(index).with_context(|| format!("reading {}", index.display()))?;
    Ok(pe_text_lines(pe_text_record(
        &bytes,
        &rows,
        PE_ABOUT_CREDITS_RECORD,
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_records_run_to_the_next_index_row() {
        let data = b"\r\nAB\r\n\r\nC\r\nlast";
        let mut index = Vec::new();
        for (id, offset) in [(0x80u32, 0u32), (0x1f4, 11)] {
            index.extend_from_slice(&id.to_le_bytes());
            index.extend_from_slice(&offset.to_le_bytes());
        }
        let credits = pe_text_record(data, &index, PE_ABOUT_CREDITS_RECORD).unwrap();
        assert_eq!(credits, b"\r\nAB\r\n\r\nC\r\n");
        assert_eq!(pe_text_lines(credits), ["", "AB", "", "C"]);
        assert_eq!(pe_text_record(data, &index, 0x1f4).unwrap(), b"last");
        assert!(pe_text_record(data, &index, 0x81).is_err());
        assert!(pe_text_record(data, &index[..7], 0x80).is_err());
    }

    #[test]
    #[ignore = "requires user-supplied Win95 TEXT_USA archive"]
    fn original_about_credits_are_record_0x80() {
        let dir = std::path::PathBuf::from(std::env::var_os("CITYGAME_WIN95_DATA_DIR").unwrap());
        let lines =
            load_pe_about_credits(&dir.join("TEXT_USA.DAT"), &dir.join("TEXT_USA.IDX")).unwrap();
        assert_eq!(lines.len(), 305);
        assert_eq!(lines[12], "SimCity 2000");
    }
}
