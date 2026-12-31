//! Minimal bencode reader — just enough to preview a `.torrent` file (name, per-file
//! list, total size) and compute its infohash locally, before ever handing it to aria2.
//! Magnet links carry their infohash directly in the URI, so no parsing is needed there.

use serde::Serialize;
use sha1::{Digest, Sha1};

#[derive(Debug)]
enum BValue<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<BValue<'a>>),
    Dict(Vec<(&'a [u8], BValue<'a>)>),
}

fn parse_value<'a>(data: &'a [u8], pos: &mut usize) -> Result<BValue<'a>, String> {
    match data.get(*pos) {
        Some(b'i') => {
            *pos += 1;
            let start = *pos;
            while data.get(*pos).is_some_and(|b| *b != b'e') {
                *pos += 1;
            }
            let text = std::str::from_utf8(&data[start..*pos])
                .map_err(|_| "invalid bencode integer".to_string())?;
            let n = text
                .parse::<i64>()
                .map_err(|_| "invalid bencode integer".to_string())?;
            *pos += 1; // skip 'e'
            Ok(BValue::Int(n))
        }
        Some(b'l') => {
            *pos += 1;
            let mut items = Vec::new();
            while data.get(*pos).is_some_and(|b| *b != b'e') {
                items.push(parse_value(data, pos)?);
            }
            if data.get(*pos) != Some(&b'e') {
                return Err("unterminated bencode list".into());
            }
            *pos += 1;
            Ok(BValue::List(items))
        }
        Some(b'd') => {
            *pos += 1;
            let mut entries = Vec::new();
            while data.get(*pos).is_some_and(|b| *b != b'e') {
                let BValue::Bytes(key) = parse_value(data, pos)? else {
                    return Err("bencode dictionary key must be a byte string".into());
                };
                let value = parse_value(data, pos)?;
                entries.push((key, value));
            }
            if data.get(*pos) != Some(&b'e') {
                return Err("unterminated bencode dictionary".into());
            }
            *pos += 1;
            Ok(BValue::Dict(entries))
        }
        Some(b'0'..=b'9') => {
            let start = *pos;
            while data.get(*pos).is_some_and(|b| *b != b':') {
                *pos += 1;
            }
            let len_text = std::str::from_utf8(&data[start..*pos])
                .map_err(|_| "invalid bencode string length".to_string())?;
            let len: usize = len_text
                .parse()
                .map_err(|_| "invalid bencode string length".to_string())?;
            *pos += 1; // skip ':'
            let end = pos.checked_add(len).filter(|&end| end <= data.len());
            let end = end.ok_or("bencode string length exceeds file size")?;
            let bytes = &data[*pos..end];
            *pos = end;
            Ok(BValue::Bytes(bytes))
        }
        _ => Err("invalid bencode token".into()),
    }
}

fn dict_get<'a, 'b>(entries: &'b [(&'a [u8], BValue<'a>)], key: &[u8]) -> Option<&'b BValue<'a>> {
    entries.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TorrentFile {
    pub(crate) path: String,
    pub(crate) size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TorrentInfo {
    pub(crate) info_hash: String,
    pub(crate) name: String,
    pub(crate) files: Vec<TorrentFile>,
    pub(crate) total_size: u64,
}

/// Parses a raw `.torrent` file's bytes without ever handing them to aria2 — used to
/// preview name/files/size and compute the infohash before the user confirms anything.
pub(crate) fn parse_torrent_file(data: &[u8]) -> Result<TorrentInfo, String> {
    if data.first() != Some(&b'd') {
        return Err("Not a valid .torrent file (expected a bencoded dictionary).".into());
    }
    let mut pos = 1usize;
    let mut info_span: Option<(usize, usize)> = None;
    let mut info_entries: Option<Vec<(&[u8], BValue)>> = None;
    while data.get(pos).is_some_and(|b| *b != b'e') {
        let BValue::Bytes(key) = parse_value(data, &mut pos)? else {
            return Err("torrent dictionary key must be a byte string".into());
        };
        let value_start = pos;
        let value = parse_value(data, &mut pos)?;
        if key == b"info" {
            info_span = Some((value_start, pos));
            if let BValue::Dict(entries) = value {
                info_entries = Some(entries);
            }
        }
    }
    let (start, end) = info_span.ok_or("This .torrent file has no \"info\" dictionary.")?;
    let info_entries = info_entries.ok_or("This .torrent file's \"info\" is not a dictionary.")?;

    let mut hasher = Sha1::new();
    hasher.update(&data[start..end]);
    let info_hash = to_hex(&hasher.finalize());

    let name = dict_get(&info_entries, b"name")
        .and_then(|value| match value {
            BValue::Bytes(bytes) => Some(bytes_to_string(bytes)),
            _ => None,
        })
        .unwrap_or_else(|| "torrent".to_string());

    let mut files = Vec::new();
    if let Some(BValue::List(entries)) = dict_get(&info_entries, b"files") {
        for entry in entries {
            let BValue::Dict(file_entries) = entry else {
                continue;
            };
            let size = dict_get(file_entries, b"length")
                .and_then(|value| match value {
                    BValue::Int(n) => Some((*n).max(0) as u64),
                    _ => None,
                })
                .unwrap_or(0);
            let parts: Vec<String> = dict_get(file_entries, b"path")
                .and_then(|value| match value {
                    BValue::List(parts) => Some(parts),
                    _ => None,
                })
                .into_iter()
                .flatten()
                .filter_map(|part| match part {
                    BValue::Bytes(bytes) => Some(bytes_to_string(bytes)),
                    _ => None,
                })
                .collect();
            files.push(TorrentFile {
                path: parts.join("/"),
                size,
            });
        }
    } else if let Some(BValue::Int(length)) = dict_get(&info_entries, b"length") {
        files.push(TorrentFile {
            path: name.clone(),
            size: (*length).max(0) as u64,
        });
    }
    let total_size = files.iter().map(|file| file.size).sum();
    Ok(TorrentInfo {
        info_hash,
        name,
        files,
        total_size,
    })
}

/// Extracts the infohash from a magnet URI's `xt=urn:btih:<hash>` parameter. Only the
/// 40-char hex form is handled (the rare 32-char base32 form is skipped — the link still
/// works, it just won't get a pre-add duplicate check).
pub(crate) fn magnet_info_hash(magnet: &str) -> Option<String> {
    let query = magnet.split_once('?').map(|(_, q)| q).unwrap_or(magnet);
    query.split('&').find_map(|part| {
        let hash = part.strip_prefix("xt=urn:btih:")?;
        let hash = hash.split('&').next().unwrap_or(hash).to_ascii_lowercase();
        (hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bencode_torrent(name: &str, files: &[(&str, u64)]) -> Vec<u8> {
        let mut info = String::new();
        if files.len() == 1 && files[0].0 == name {
            info.push_str(&format!(
                "d6:lengthi{}e4:name{}:{}12:piece lengthi16384e6:pieces0:e",
                files[0].1,
                name.len(),
                name
            ));
        } else {
            let mut files_enc = String::new();
            for (path, size) in files {
                files_enc.push_str(&format!(
                    "d6:lengthi{}e4:pathl{}:{}ee",
                    size,
                    path.len(),
                    path
                ));
            }
            info.push_str(&format!(
                "d5:filesl{}e4:name{}:{}12:piece lengthi16384e6:pieces0:e",
                files_enc,
                name.len(),
                name
            ));
        }
        format!("d8:announce0:4:info{info}e").into_bytes()
    }

    #[test]
    fn parses_single_file_torrent() {
        let data = bencode_torrent("movie.mkv", &[("movie.mkv", 1234)]);
        let info = parse_torrent_file(&data).unwrap();
        assert_eq!(info.name, "movie.mkv");
        assert_eq!(info.total_size, 1234);
        assert_eq!(info.files.len(), 1);
        assert_eq!(info.info_hash.len(), 40);
    }

    #[test]
    fn parses_multi_file_torrent() {
        let data = bencode_torrent("Show S01", &[("e01.mkv", 100), ("e02.mkv", 200)]);
        let info = parse_torrent_file(&data).unwrap();
        assert_eq!(info.name, "Show S01");
        assert_eq!(info.total_size, 300);
        assert_eq!(info.files.len(), 2);
    }

    #[test]
    fn same_info_dict_yields_same_hash_regardless_of_outer_fields() {
        let a = format!(
            "d8:announce0:4:info{}e",
            "d6:lengthi5e4:name5:aaaaa12:piece lengthi16384e6:pieces0:e"
        )
        .into_bytes();
        let b = format!(
            "d8:announce15:http://tracker/4:info{}e",
            "d6:lengthi5e4:name5:aaaaa12:piece lengthi16384e6:pieces0:e"
        )
        .into_bytes();
        assert_eq!(
            parse_torrent_file(&a).unwrap().info_hash,
            parse_torrent_file(&b).unwrap().info_hash
        );
    }

    #[test]
    fn magnet_hash_extraction() {
        let magnet =
            "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa&dn=My+File&tr=udp://x";
        assert_eq!(
            magnet_info_hash(magnet),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string())
        );
    }

    #[test]
    fn rejects_non_dictionary() {
        assert!(parse_torrent_file(b"i42e").is_err());
    }
}
