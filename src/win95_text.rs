//! Win95 `DATA\TEXT_USA.{DAT,IDX}` records, read by PE `0x42c5a0("TEXT", id)`.
//!
//! The index is little-endian `(id, offset)` rows; a record runs to the next
//! row's offset (or the end of the data file).

use anyhow::{Context, Result, ensure};
use std::path::Path;

/// `About SimCity 2000` credits (`0x4076e0` loads `TEXT` record `0x80`).
pub(crate) const PE_ABOUT_CREDITS_RECORD: u32 = 0x80;

/// Power plant INFO `0x41dd60` shows `TEXT` `1000 + plant`; the arcology INFO
/// handlers (`0x47c814`...) show `0x3f1..=0x3f4`.
pub(crate) const PICKER_HELP_RECORDS: std::ops::RangeInclusive<u32> = 1000..=1012;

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

/// Select Bridge INFO (`0x427020`...) shows `TEXT` `2000 + type` for the
/// DIALOG 153 types 0..=6 (Raised Wires through Reinforced).
pub(crate) const BRIDGE_HELP_RECORDS: std::ops::RangeInclusive<u32> = 2000..=2006;

/// Picker help paragraphs, with CR/LF breaks as `\n` and no trailing break.
pub(crate) fn load_pe_picker_help(data: &Path, index: &Path) -> Result<Vec<String>> {
    load_pe_help_records(data, index, PICKER_HELP_RECORDS)
}

pub(crate) fn load_pe_bridge_help(data: &Path, index: &Path) -> Result<Vec<String>> {
    load_pe_help_records(data, index, BRIDGE_HELP_RECORDS)
}

fn load_pe_help_records(
    data: &Path,
    index: &Path,
    records: std::ops::RangeInclusive<u32>,
) -> Result<Vec<String>> {
    let bytes = std::fs::read(data).with_context(|| format!("reading {}", data.display()))?;
    let rows = std::fs::read(index).with_context(|| format!("reading {}", index.display()))?;
    records
        .map(|id| Ok(pe_text_lines(pe_text_record(&bytes, &rows, id)?).join("\n")))
        .collect()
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
    fn picker_help_reads_records_1000_through_1012() {
        let mut data = Vec::new();
        let mut index = Vec::new();
        for id in PICKER_HELP_RECORDS {
            index.extend_from_slice(&id.to_le_bytes());
            index.extend_from_slice(&(data.len() as u32).to_le_bytes());
            data.extend_from_slice(format!("T{id}.\r\nP2\r\n").as_bytes());
        }
        let dir = std::env::temp_dir().join(format!("citygame-pe-help-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("d"), &data).unwrap();
        std::fs::write(dir.join("i"), &index).unwrap();
        let texts = load_pe_picker_help(&dir.join("d"), &dir.join("i")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(texts.len(), 13);
        assert_eq!(texts[0], "T1000.\nP2");
        assert_eq!(texts[12], "T1012.\nP2");
    }

    #[test]
    #[ignore = "requires user-supplied Win95 TEXT_USA archive"]
    fn original_picker_help_matches_the_mac_text_records() {
        let dir = std::path::PathBuf::from(std::env::var_os("CITYGAME_WIN95_DATA_DIR").unwrap());
        let texts =
            load_pe_picker_help(&dir.join("TEXT_USA.DAT"), &dir.join("TEXT_USA.IDX")).unwrap();
        assert!(texts[5].starts_with("WIND POWER - very clean and relatively reliable"));
        assert!(texts[9].contains("pollution.Plymouth Arcos cost $100,000"));
    }

    #[test]
    #[ignore = "requires user-supplied Win95 TEXT_USA archive"]
    fn original_bridge_help_is_records_2000_through_2006() {
        let dir = std::path::PathBuf::from(std::env::var_os("CITYGAME_WIN95_DATA_DIR").unwrap());
        let texts =
            load_pe_bridge_help(&dir.join("TEXT_USA.DAT"), &dir.join("TEXT_USA.IDX")).unwrap();
        assert_eq!(texts.len(), 7);
        assert!(texts[0].starts_with("Raised Wires are the only method"));
        assert!(texts[6].starts_with("Girder bridges are more expensive"));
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
