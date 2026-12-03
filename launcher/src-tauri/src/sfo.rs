//! Reader for `sce_sys/param.sfo`, the key/value table with a game's title
//! and title ID. Layout (little endian):
//!
//! ```text
//! header, 20 bytes: magic "\0PSF", version u32, key table offset u32,
//!                   data table offset u32, entry count u32
//! entry,  16 bytes: key offset u16, format u16, length u32,
//!                   max length u32, data offset u32
//! ```
//!
//! Formats: 0x0004 UTF-8 without terminator, 0x0204 NUL-terminated UTF-8,
//! 0x0404 u32. Files come from users' game folders, so every offset is
//! checked and nothing here may panic.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

const MAGIC: &[u8; 4] = b"\0PSF";
const HEADER_LEN: usize = 20;
const ENTRY_LEN: usize = 16;
/// Real files have a few dozen entries; anything far beyond is corrupt.
const MAX_ENTRIES: usize = 1024;
/// Real files are a few KiB.
pub const MAX_FILE_LEN: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(u32),
}

#[derive(Debug, Default)]
pub struct Sfo(HashMap<String, Value>);

impl Sfo {
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.0.get(key)? {
            Value::Text(text) => Some(text.as_str()).filter(|text| !text.trim().is_empty()),
            Value::Number(_) => None,
        }
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
        if len > MAX_FILE_LEN {
            return Err(format!("{} is too large for a param.sfo", path.display()));
        }
        parse(&fs::read(path).map_err(|e| e.to_string())?)
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn usize_at(data: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(data, at)?).ok()
}

/// Bytes up to the first NUL (or the end).
fn until_nul(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}

pub fn parse(data: &[u8]) -> Result<Sfo, String> {
    let bad = |what: &str| format!("param.sfo: {what}");
    if data.len() < HEADER_LEN || &data[..4] != MAGIC {
        return Err(bad("not a param.sfo file"));
    }
    let key_table = usize_at(data, 8).ok_or_else(|| bad("truncated header"))?;
    let data_table = usize_at(data, 12).ok_or_else(|| bad("truncated header"))?;
    let count = usize_at(data, 16).ok_or_else(|| bad("truncated header"))?;
    if count > MAX_ENTRIES {
        return Err(bad("implausible entry count"));
    }

    let mut values = HashMap::new();
    for index in 0..count {
        let entry = HEADER_LEN + index * ENTRY_LEN;
        let (Some(key_offset), Some(format), Some(len), Some(data_offset)) = (
            u16_at(data, entry),
            u16_at(data, entry + 2),
            usize_at(data, entry + 4),
            usize_at(data, entry + 12),
        ) else {
            return Err(bad("truncated entry table"));
        };
        let key_start = key_table
            .checked_add(usize::from(key_offset))
            .filter(|&at| at < data.len())
            .ok_or_else(|| bad("key outside the file"))?;
        let key = String::from_utf8_lossy(until_nul(&data[key_start..])).into_owned();
        let value_bytes = data_table
            .checked_add(data_offset)
            .and_then(|start| Some(start..start.checked_add(len)?))
            .and_then(|range| data.get(range))
            .ok_or_else(|| bad("value outside the file"))?;
        let value = match format {
            0x0004 | 0x0204 => {
                Value::Text(String::from_utf8_lossy(until_nul(value_bytes)).into_owned())
            }
            0x0404 => match value_bytes.get(..4) {
                Some(bytes) => {
                    Value::Number(u32::from_le_bytes(bytes.try_into().unwrap_or_default()))
                }
                None => continue,
            },
            _ => continue,
        };
        values.insert(key, value);
    }
    Ok(Sfo(values))
}

/// Builds a param.sfo; for tests here and in other modules.
#[cfg(test)]
pub fn build(entries: &[(&str, Value)]) -> Vec<u8> {
    let mut keys = Vec::new();
    let mut values = Vec::new();
    let mut table = Vec::new();
    for (key, value) in entries {
        let key_offset = keys.len() as u16;
        keys.extend_from_slice(key.as_bytes());
        keys.push(0);
        let (format, bytes) = match value {
            Value::Text(text) => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                (0x0204u16, bytes)
            }
            Value::Number(number) => (0x0404, number.to_le_bytes().to_vec()),
        };
        let max_len = bytes.len().next_multiple_of(4);
        table.extend_from_slice(&key_offset.to_le_bytes());
        table.extend_from_slice(&format.to_le_bytes());
        table.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        table.extend_from_slice(&(max_len as u32).to_le_bytes());
        table.extend_from_slice(&(values.len() as u32).to_le_bytes());
        values.extend_from_slice(&bytes);
        values.resize(values.len() + max_len - bytes.len(), 0);
    }
    while keys.len() % 4 != 0 {
        keys.push(0);
    }
    let key_table = HEADER_LEN + table.len();
    let data_table = key_table + keys.len();
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&0x0101u32.to_le_bytes());
    out.extend_from_slice(&(key_table as u32).to_le_bytes());
    out.extend_from_slice(&(data_table as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend(table);
    out.extend(keys);
    out.extend(values);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        build(&[
            ("APP_VER", Value::Text("01.00".into())),
            ("CATEGORY", Value::Text("gd".into())),
            ("PARENTAL_LEVEL", Value::Number(1)),
            ("TITLE", Value::Text("Paper Tides ™".into())),
            ("TITLE_ID", Value::Text("CUSA00001".into())),
        ])
    }

    #[test]
    fn reads_text_and_numbers() {
        let sfo = parse(&sample()).unwrap();
        assert_eq!(sfo.text("TITLE"), Some("Paper Tides ™"));
        assert_eq!(sfo.text("TITLE_ID"), Some("CUSA00001"));
        assert_eq!(sfo.0.get("PARENTAL_LEVEL"), Some(&Value::Number(1)));
        assert_eq!(sfo.text("PARENTAL_LEVEL"), None);
        assert_eq!(sfo.text("MISSING"), None);
    }

    #[test]
    fn rejects_other_files() {
        assert!(parse(b"").is_err());
        assert!(parse(b"\x89PNG\r\n\x1a\n000000000000").is_err());
    }

    #[test]
    fn never_panics_on_damaged_files() {
        let good = sample();
        // Every truncation, and every single byte set to extreme values.
        for len in 0..good.len() {
            let _ = parse(&good[..len]);
        }
        for at in 0..good.len() {
            for byte in [0x00, 0x7f, 0xff] {
                let mut damaged = good.clone();
                damaged[at] = byte;
                let _ = parse(&damaged);
            }
        }
    }

    #[test]
    fn rejects_huge_entry_counts() {
        let mut data = sample();
        data[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&data).is_err());
    }
}
