pub mod bml;

use std::collections::HashSet;
use std::io::{Read, Write};

use flate2::Compression;
use flate2::bufread::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sha1::{Digest, Sha1};

use crate::error::{ErrorCode, LauncherError};
use bml::{BmlDocument, parse_bml, serialize_bml};

pub const MIX_HEADER_SIZE: usize = 32;
pub const MIX_TAIL_SIZE: usize = 20;
pub const MIX_TOC_META_SIZE: usize = 22;
pub const MAX_MIX_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_MIX_ENTRIES: usize = 65_536;
pub const MAX_DECOMPRESSED_ENTRY_BYTES: usize = 16 * 1024 * 1024;

pub const EFLAGS_UNCOMPRESSED: u16 = 0x0;
pub const EFLAGS_DEFLATE: u16 = 0x1;
pub const EFLAGS_EXTERNAL: u16 = 0x100;

/// Parsed Milestone `.MIX` v1 archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixArchive {
    pub version: u32,
    pub flags: u32,
    pub entries: Vec<MixEntry>,
}

/// Single entry inside a `.MIX` v1 archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixEntry {
    pub name: String,
    pub data_off: u32,
    pub comp_size: u32,
    pub uncomp_size: u32,
    pub eflags: u16,
    pub ft_hi: u32,
    pub ft_lo: u32,
    pub payload: Vec<u8>,
}

fn mix_err(msg: impl Into<String>) -> LauncherError {
    LauncherError::new(ErrorCode::MixPatchFailed, msg)
}

fn align32(n: usize) -> usize {
    (n + 31) & !31
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, LauncherError> {
    let end = off
        .checked_add(4)
        .ok_or_else(|| mix_err("MIX offset overflow"))?;
    let slice = buf
        .get(off..end)
        .ok_or_else(|| mix_err("Unexpected end of MIX buffer while reading u32"))?;
    let bytes: [u8; 4] = slice
        .try_into()
        .map_err(|_| mix_err("Invalid u32 slice length in MIX"))?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, LauncherError> {
    let end = off
        .checked_add(2)
        .ok_or_else(|| mix_err("MIX offset overflow"))?;
    let slice = buf
        .get(off..end)
        .ok_or_else(|| mix_err("Unexpected end of MIX buffer while reading u16"))?;
    let bytes: [u8; 2] = slice
        .try_into()
        .map_err(|_| mix_err("Invalid u16 slice length in MIX"))?;
    Ok(u16::from_le_bytes(bytes))
}

/// Computes the 20-byte `.MIX` v1 integrity tail: `SHA1(body)` with each 32-bit word stored little-endian.
pub fn compute_mix_tail(body: &[u8]) -> [u8; MIX_TAIL_SIZE] {
    let digest: [u8; 20] = Sha1::digest(body).into();
    let mut out = [0u8; 20];
    for i in 0..5 {
        let word = u32::from_be_bytes([
            digest[i * 4],
            digest[i * 4 + 1],
            digest[i * 4 + 2],
            digest[i * 4 + 3],
        ]);
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

/// Parses and validates a Milestone `.MIX` v1 archive buffer.
pub fn parse_mix(raw: &[u8]) -> Result<MixArchive, LauncherError> {
    if raw.len() < MIX_HEADER_SIZE + MIX_TAIL_SIZE {
        return Err(mix_err("MIX archive is smaller than minimum header + tail"));
    }
    if raw.len() > MAX_MIX_ARCHIVE_BYTES {
        return Err(mix_err(format!(
            "MIX archive size {} exceeds maximum of {MAX_MIX_ARCHIVE_BYTES} bytes",
            raw.len()
        )));
    }

    let version = read_u32_le(raw, 0)?;
    let count = read_u32_le(raw, 4)? as usize;
    let table_off = read_u32_le(raw, 8)? as usize;
    let flags = read_u32_le(raw, 12)?;

    if version != 1 || flags != 1 {
        return Err(mix_err(format!(
            "Unsupported MIX header: version={version}, flags={flags}"
        )));
    }
    if count > MAX_MIX_ENTRIES {
        return Err(mix_err(format!(
            "MIX entry count {count} exceeds maximum of {MAX_MIX_ENTRIES}"
        )));
    }

    let body_end = raw.len() - MIX_TAIL_SIZE;
    let expected_tail = compute_mix_tail(&raw[..body_end]);
    if raw[body_end..] != expected_tail {
        return Err(mix_err("MIX 20-byte LE-word SHA-1 integrity tail mismatch"));
    }
    if table_off < MIX_HEADER_SIZE || table_off > body_end {
        return Err(mix_err(format!("Invalid MIX table_off {table_off}")));
    }

    let payload_budget = table_off - MIX_HEADER_SIZE;
    let mut total_payload_bytes: usize = 0;
    let mut off = table_off;
    let mut entries = Vec::with_capacity(count.min(1024));
    let mut seen_names = HashSet::with_capacity(count.min(1024));
    for _ in 0..count {
        let nlen = read_u32_le(raw, off)? as usize;
        if nlen == 0 || nlen > 4096 {
            return Err(mix_err(format!("Invalid MIX TOC name length {nlen}")));
        }
        let name_start = off
            .checked_add(4)
            .ok_or_else(|| mix_err("MIX TOC name offset overflow"))?;
        let meta_start = name_start
            .checked_add(nlen)
            .ok_or_else(|| mix_err("MIX TOC meta offset overflow"))?;
        let next_off = meta_start
            .checked_add(MIX_TOC_META_SIZE)
            .ok_or_else(|| mix_err("MIX TOC entry end overflow"))?;
        if next_off > body_end {
            return Err(mix_err("MIX TOC entry extends past archive body"));
        }

        let mut decoded = Vec::with_capacity(nlen);
        for (j, &b) in raw[name_start..meta_start].iter().enumerate() {
            decoded.push(b ^ (((j.wrapping_mul(0x3A)) & 0xFF) as u8));
        }
        while decoded.last() == Some(&0) {
            decoded.pop();
        }
        let name: String = decoded.into_iter().map(char::from).collect();
        if !seen_names.insert(name.to_ascii_lowercase()) {
            return Err(mix_err(format!("Duplicate MIX TOC entry `{name}`")));
        }

        let data_off = read_u32_le(raw, meta_start)?;
        let comp_size = read_u32_le(raw, meta_start + 4)?;
        let uncomp_size = read_u32_le(raw, meta_start + 8)?;
        let eflags = read_u16_le(raw, meta_start + 12)?;
        let ft_hi = read_u32_le(raw, meta_start + 14)?;
        let ft_lo = read_u32_le(raw, meta_start + 18)?;

        let payload = if eflags == EFLAGS_EXTERNAL {
            Vec::new()
        } else {
            let p_start = data_off as usize;
            let p_end = p_start
                .checked_add(comp_size as usize)
                .ok_or_else(|| mix_err("MIX payload end overflow"))?;
            if p_start < MIX_HEADER_SIZE || p_end > table_off {
                return Err(mix_err(format!(
                    "MIX entry `{name}` payload range {p_start}..{p_end} outside 32..{table_off}"
                )));
            }
            total_payload_bytes = total_payload_bytes
                .checked_add(comp_size as usize)
                .ok_or_else(|| mix_err("MIX total payload size overflow"))?;
            if total_payload_bytes > payload_budget {
                return Err(mix_err(format!(
                    "MIX total payload bytes {total_payload_bytes} exceeds payload region {payload_budget}"
                )));
            }
            raw[p_start..p_end].to_vec()
        };

        entries.push(MixEntry {
            name,
            data_off,
            comp_size,
            uncomp_size,
            eflags,
            ft_hi,
            ft_lo,
            payload,
        });
        off = next_off;
    }

    if off != body_end {
        return Err(mix_err(format!(
            "MIX TOC ends at {off} instead of {body_end}"
        )));
    }

    Ok(MixArchive {
        version,
        flags,
        entries,
    })
}

/// Serializes a [`MixArchive`] with 32-byte alignment and a fresh 20-byte LE-word SHA-1 tail.
pub fn serialize_mix(archive: &MixArchive) -> Result<Vec<u8>, LauncherError> {
    if archive.version != 1 || archive.flags != 1 {
        return Err(mix_err("Only MIX v1 (flags=1) archives can be serialized"));
    }
    if archive.entries.len() > MAX_MIX_ENTRIES {
        return Err(mix_err(format!(
            "MIX entry count {} exceeds maximum of {MAX_MIX_ENTRIES}",
            archive.entries.len()
        )));
    }
    for entry in &archive.entries {
        if entry.name.is_empty() || entry.name.len() > 4096 {
            return Err(mix_err(format!(
                "Invalid MIX entry name length {}",
                entry.name.len()
            )));
        }
    }

    let max_body_bytes = MAX_MIX_ARCHIVE_BYTES - MIX_TAIL_SIZE;
    let mut buf = vec![0u8; MIX_HEADER_SIZE];
    let mut toc_meta = Vec::with_capacity(archive.entries.len());

    for entry in &archive.entries {
        if entry.eflags == EFLAGS_EXTERNAL {
            toc_meta.push((
                entry.name.as_str(),
                entry.data_off,
                entry.comp_size,
                entry.uncomp_size,
                entry.eflags,
                entry.ft_hi,
                entry.ft_lo,
            ));
        } else {
            let aligned = align32(buf.len());
            let next_end = aligned
                .checked_add(entry.payload.len())
                .ok_or_else(|| mix_err("MIX serialized payload size overflow"))?;
            if next_end > max_body_bytes {
                return Err(mix_err("Serialized MIX archive exceeds maximum size bound"));
            }
            buf.resize(aligned, 0u8);
            let data_off =
                u32::try_from(buf.len()).map_err(|_| mix_err("MIX data_off exceeds u32 range"))?;
            let comp_size = u32::try_from(entry.payload.len())
                .map_err(|_| mix_err("MIX payload exceeds u32 range"))?;
            buf.extend_from_slice(&entry.payload);
            toc_meta.push((
                entry.name.as_str(),
                data_off,
                comp_size,
                entry.uncomp_size,
                entry.eflags,
                entry.ft_hi,
                entry.ft_lo,
            ));
        }
    }

    let aligned_toc = align32(buf.len());
    if aligned_toc > max_body_bytes {
        return Err(mix_err("Serialized MIX archive exceeds maximum size bound"));
    }
    buf.resize(aligned_toc, 0u8);
    let table_off =
        u32::try_from(buf.len()).map_err(|_| mix_err("MIX table_off exceeds u32 range"))?;

    for (name, data_off, comp_size, uncomp_size, eflags, ft_hi, ft_lo) in toc_meta {
        let mut plain = Vec::with_capacity(name.len() + 1);
        for ch in name.chars() {
            let b = u8::try_from(ch as u32)
                .map_err(|_| mix_err(format!("MIX entry `{name}` contains non-Latin-1 char")))?;
            plain.push(b);
        }
        plain.push(0u8);
        let nlen =
            u32::try_from(plain.len()).map_err(|_| mix_err("MIX TOC name exceeds u32 length"))?;
        let toc_entry_bytes = 4usize
            .checked_add(plain.len())
            .and_then(|n| n.checked_add(MIX_TOC_META_SIZE))
            .ok_or_else(|| mix_err("MIX TOC entry size overflow"))?;
        let next_end = buf
            .len()
            .checked_add(toc_entry_bytes)
            .ok_or_else(|| mix_err("MIX serialized TOC size overflow"))?;
        if next_end > max_body_bytes {
            return Err(mix_err("Serialized MIX archive exceeds maximum size bound"));
        }
        buf.extend_from_slice(&nlen.to_le_bytes());
        for (j, b) in plain.into_iter().enumerate() {
            buf.push(b ^ (((j.wrapping_mul(0x3A)) & 0xFF) as u8));
        }
        buf.extend_from_slice(&data_off.to_le_bytes());
        buf.extend_from_slice(&comp_size.to_le_bytes());
        buf.extend_from_slice(&uncomp_size.to_le_bytes());
        buf.extend_from_slice(&eflags.to_le_bytes());
        buf.extend_from_slice(&ft_hi.to_le_bytes());
        buf.extend_from_slice(&ft_lo.to_le_bytes());
    }

    let count_u32 =
        u32::try_from(archive.entries.len()).map_err(|_| mix_err("MIX entry count exceeds u32"))?;
    buf[0..4].copy_from_slice(&archive.version.to_le_bytes());
    buf[4..8].copy_from_slice(&count_u32.to_le_bytes());
    buf[8..12].copy_from_slice(&table_off.to_le_bytes());
    buf[12..16].copy_from_slice(&archive.flags.to_le_bytes());

    let tail = compute_mix_tail(&buf);
    buf.extend_from_slice(&tail);
    Ok(buf)
}

/// Decompresses a `.MIX` entry using bounded raw RFC 1951 deflate (`eflags == 0x1`) or raw bytes (`0x0`).
pub fn decompress_entry(entry: &MixEntry) -> Result<Vec<u8>, LauncherError> {
    if (entry.uncomp_size as usize) > MAX_DECOMPRESSED_ENTRY_BYTES {
        return Err(mix_err(format!(
            "MIX entry `{}` declares uncompressed size {} exceeding {MAX_DECOMPRESSED_ENTRY_BYTES}",
            entry.name, entry.uncomp_size
        )));
    }
    match entry.eflags {
        EFLAGS_UNCOMPRESSED => {
            if entry.payload.len() != entry.uncomp_size as usize {
                return Err(mix_err(format!(
                    "Uncompressed MIX entry `{}` size mismatch: payload={} header={}",
                    entry.name,
                    entry.payload.len(),
                    entry.uncomp_size
                )));
            }
            Ok(entry.payload.clone())
        }
        EFLAGS_DEFLATE => {
            let decoder = DeflateDecoder::new(entry.payload.as_slice());
            let mut out = Vec::with_capacity(entry.uncomp_size as usize);
            decoder
                .take((MAX_DECOMPRESSED_ENTRY_BYTES as u64) + 1)
                .read_to_end(&mut out)
                .map_err(|err| {
                    mix_err(format!(
                        "Failed to deflate-decompress `{}`: {err}",
                        entry.name
                    ))
                })?;
            if out.len() > MAX_DECOMPRESSED_ENTRY_BYTES {
                return Err(mix_err(format!(
                    "MIX entry `{}` exceeded decompressed limit of {MAX_DECOMPRESSED_ENTRY_BYTES} bytes",
                    entry.name
                )));
            }
            if out.len() != entry.uncomp_size as usize {
                return Err(mix_err(format!(
                    "MIX entry `{}` decompressed size {} != header uncomp_size {}",
                    entry.name,
                    out.len(),
                    entry.uncomp_size
                )));
            }
            Ok(out)
        }
        other => Err(mix_err(format!(
            "Unsupported MIX entry `{}` eflags 0x{other:x}",
            entry.name
        ))),
    }
}

/// Compresses bytes using raw RFC 1951 deflate (no zlib/gzip header).
pub fn compress_raw_deflate(data: &[u8]) -> Result<Vec<u8>, LauncherError> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(data)
        .map_err(|err| mix_err(format!("Failed to deflate-compress BML payload: {err}")))?;
    encoder
        .finish()
        .map_err(|err| mix_err(format!("Failed to finish deflate stream: {err}")))
}

/// Decompresses, mutates, re-serializes, re-validates, and re-compresses a `.BML` entry inside `archive`.
pub fn patch_bml_entry<F>(
    archive: &mut MixArchive,
    target_path: &str,
    mutator: F,
) -> Result<(), LauncherError>
where
    F: FnOnce(&mut BmlDocument) -> Result<(), LauncherError>,
{
    let entry = archive
        .entries
        .iter_mut()
        .find(|e| e.name.eq_ignore_ascii_case(target_path))
        .ok_or_else(|| mix_err(format!("Entry `{target_path}` not found in MIX archive")))?;

    let raw_bml = decompress_entry(entry)?;
    let mut doc = parse_bml(&raw_bml)?;
    mutator(&mut doc)?;
    let new_bml = serialize_bml(&doc)?;
    let _recheck = parse_bml(&new_bml)?;

    let compressed = compress_raw_deflate(&new_bml)?;
    entry.comp_size = u32::try_from(compressed.len())
        .map_err(|_| mix_err("Compressed BML payload exceeds u32"))?;
    entry.uncomp_size =
        u32::try_from(new_bml.len()).map_err(|_| mix_err("Uncompressed BML exceeds u32"))?;
    entry.eflags = EFLAGS_DEFLATE;
    entry.payload = compressed;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bml::{BmlAttr, BmlNode};

    fn make_test_bml(label: &str) -> Vec<u8> {
        let doc = BmlDocument {
            version: 0,
            root: BmlNode {
                unk0: 0,
                node_type: 1,
                name: "Root".to_string(),
                val: None,
                attrs: vec![BmlAttr {
                    key: "Label".to_string(),
                    value: label.to_string(),
                    unk: 0,
                }],
                children: vec![],
            },
        };
        serialize_bml(&doc).expect("serialize test bml")
    }

    #[test]
    fn mix_round_trip_handles_deflate_raw_and_external_entries() {
        let raw_bml = make_test_bml("Vanilla");
        let comp_payload = compress_raw_deflate(&raw_bml).expect("compress");
        let archive = MixArchive {
            version: 1,
            flags: 1,
            entries: vec![
                MixEntry {
                    name: r"DATA\TEST.BML".to_string(),
                    data_off: 0,
                    comp_size: comp_payload.len() as u32,
                    uncomp_size: raw_bml.len() as u32,
                    eflags: EFLAGS_DEFLATE,
                    ft_hi: 1,
                    ft_lo: 2,
                    payload: comp_payload,
                },
                MixEntry {
                    name: r"DATA\RAW.BIN".to_string(),
                    data_off: 0,
                    comp_size: 5,
                    uncomp_size: 5,
                    eflags: EFLAGS_UNCOMPRESSED,
                    ft_hi: 3,
                    ft_lo: 4,
                    payload: b"hello".to_vec(),
                },
                MixEntry {
                    name: r"MOVIES\EXT.WMV".to_string(),
                    data_off: 0,
                    comp_size: 0,
                    uncomp_size: 1234,
                    eflags: EFLAGS_EXTERNAL,
                    ft_hi: 5,
                    ft_lo: 6,
                    payload: Vec::new(),
                },
            ],
        };

        let serialized = serialize_mix(&archive).expect("serialize mix");
        let reparsed = parse_mix(&serialized).expect("parse mix");
        assert_eq!(reparsed.entries.len(), 3);
        assert_eq!(reparsed.entries[0].data_off % 32, 0);
        assert_eq!(reparsed.entries[1].data_off % 32, 0);
        assert_eq!(
            decompress_entry(&reparsed.entries[0]).expect("decomp bml"),
            raw_bml
        );
        assert_eq!(
            decompress_entry(&reparsed.entries[1]).expect("decomp raw"),
            b"hello"
        );
        assert_eq!(
            decompress_entry(&reparsed.entries[2])
                .expect_err("external entry not decompressible")
                .code,
            ErrorCode::MixPatchFailed
        );

        let mut patched = reparsed;
        patch_bml_entry(&mut patched, r"data\test.bml", |doc| {
            doc.root.set_attr("Label", "Tweaked")
        })
        .expect("patch bml");
        let re_bytes = serialize_mix(&patched).expect("re-serialize");
        let final_parsed = parse_mix(&re_bytes).expect("re-parse");
        let final_bml =
            parse_bml(&decompress_entry(&final_parsed.entries[0]).expect("decomp")).expect("bml");
        assert_eq!(final_bml.root.get_attr("Label"), Some("Tweaked"));
    }

    #[test]
    fn mix_rejects_corrupt_tail_header_and_zip_bomb() {
        let raw_bml = make_test_bml("Ok");
        let comp = compress_raw_deflate(&raw_bml).expect("compress");
        let archive = MixArchive {
            version: 1,
            flags: 1,
            entries: vec![MixEntry {
                name: r"DATA\A.BML".to_string(),
                data_off: 0,
                comp_size: comp.len() as u32,
                uncomp_size: raw_bml.len() as u32,
                eflags: EFLAGS_DEFLATE,
                ft_hi: 0,
                ft_lo: 0,
                payload: comp,
            }],
        };
        let bytes = serialize_mix(&archive).expect("serialize");

        let mut bad_tail = bytes.clone();
        let last = bad_tail.len() - 1;
        bad_tail[last] ^= 0xFF;
        assert_eq!(
            parse_mix(&bad_tail).expect_err("tail mismatch").code,
            ErrorCode::MixPatchFailed
        );

        let mut bad_ver = bytes.clone();
        bad_ver[0..4].copy_from_slice(&2u32.to_le_bytes());
        let len_body = bad_ver.len() - MIX_TAIL_SIZE;
        let t = compute_mix_tail(&bad_ver[..len_body]);
        bad_ver[len_body..].copy_from_slice(&t);
        assert_eq!(
            parse_mix(&bad_ver).expect_err("bad ver").code,
            ErrorCode::MixPatchFailed
        );

        let bomb_entry = MixEntry {
            name: "BOMB".to_string(),
            data_off: 32,
            comp_size: 4,
            uncomp_size: (MAX_DECOMPRESSED_ENTRY_BYTES + 1) as u32,
            eflags: EFLAGS_DEFLATE,
            ft_hi: 0,
            ft_lo: 0,
            payload: vec![0u8; 4],
        };
        assert_eq!(
            decompress_entry(&bomb_entry)
                .expect_err("oversized entry")
                .code,
            ErrorCode::MixPatchFailed
        );
    }

    #[test]
    fn parse_mix_rejects_overlapping_toc_payloads_exceeding_region() {
        let payload_len = 64 * 1024usize;
        let overlap_count = 4usize; // 4 * 64 KiB = 256 KiB > 64 KiB region
        let table_off = MIX_HEADER_SIZE + payload_len;
        let mut buf = vec![0u8; table_off];
        buf[0..4].copy_from_slice(&1u32.to_le_bytes());
        buf[4..8].copy_from_slice(&(overlap_count as u32).to_le_bytes());
        buf[8..12].copy_from_slice(&(table_off as u32).to_le_bytes());
        buf[12..16].copy_from_slice(&1u32.to_le_bytes());
        for i in 0..overlap_count {
            let name = format!("O{i}.BIN\0");
            buf.extend_from_slice(&(name.len() as u32).to_le_bytes());
            for (j, b) in name.bytes().enumerate() {
                buf.push(b ^ (((j.wrapping_mul(0x3A)) & 0xFF) as u8));
            }
            buf.extend_from_slice(&(MIX_HEADER_SIZE as u32).to_le_bytes());
            buf.extend_from_slice(&(payload_len as u32).to_le_bytes());
            buf.extend_from_slice(&(payload_len as u32).to_le_bytes());
            buf.extend_from_slice(&EFLAGS_UNCOMPRESSED.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
        }
        let tail = compute_mix_tail(&buf);
        buf.extend_from_slice(&tail);

        let err = parse_mix(&buf).expect_err("overlapping payloads exceeding region must fail");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
    }

    #[test]
    fn serialize_mix_rejects_excess_entries_and_oversized_name_upfront() {
        let many_entries = (0..=MAX_MIX_ENTRIES)
            .map(|i| MixEntry {
                name: format!("E{i}"),
                data_off: 0,
                comp_size: 0,
                uncomp_size: 0,
                eflags: EFLAGS_EXTERNAL,
                ft_hi: 0,
                ft_lo: 0,
                payload: Vec::new(),
            })
            .collect();
        let archive = MixArchive {
            version: 1,
            flags: 1,
            entries: many_entries,
        };
        assert_eq!(
            serialize_mix(&archive)
                .expect_err("MAX_MIX_ENTRIES + 1 must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        let bad_name_archive = MixArchive {
            version: 1,
            flags: 1,
            entries: vec![MixEntry {
                name: "A".repeat(4097),
                data_off: 0,
                comp_size: 0,
                uncomp_size: 0,
                eflags: EFLAGS_EXTERNAL,
                ft_hi: 0,
                ft_lo: 0,
                payload: Vec::new(),
            }],
        };
        assert_eq!(
            serialize_mix(&bad_name_archive)
                .expect_err("oversized entry name must fail")
                .code,
            ErrorCode::MixPatchFailed
        );
    }

    #[test]
    fn parse_mix_rejects_duplicate_case_insensitive_toc_names() {
        let raw_bml = make_test_bml("Dup");
        let comp1 = compress_raw_deflate(&raw_bml).expect("compress 1");
        let comp2 = compress_raw_deflate(&raw_bml).expect("compress 2");
        let dup_archive = MixArchive {
            version: 1,
            flags: 1,
            entries: vec![
                MixEntry {
                    name: r"DATA\CAMERAS\CAMERAS.BML".to_string(),
                    data_off: 0,
                    comp_size: comp1.len() as u32,
                    uncomp_size: raw_bml.len() as u32,
                    eflags: EFLAGS_DEFLATE,
                    ft_hi: 0,
                    ft_lo: 0,
                    payload: comp1,
                },
                MixEntry {
                    name: r"data\cameras\cameras.bml".to_string(),
                    data_off: 0,
                    comp_size: comp2.len() as u32,
                    uncomp_size: raw_bml.len() as u32,
                    eflags: EFLAGS_DEFLATE,
                    ft_hi: 0,
                    ft_lo: 0,
                    payload: comp2,
                },
            ],
        };
        let bytes = serialize_mix(&dup_archive).expect("serialize duplicate archive");
        let err = parse_mix(&bytes).expect_err("duplicate case-insensitive TOC names must fail");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
    }
}
