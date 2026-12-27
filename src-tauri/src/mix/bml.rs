use crate::error::{ErrorCode, LauncherError};

pub const MAX_BML_DEPTH: usize = 64;
pub const MAX_BML_NODES: usize = 200_000;
const MAX_BML_DECODED_BYTES: usize = 16 * 1024 * 1024;
const BML_HEADER_SIZE: usize = 12;
const BML_NODE_HEADER_SIZE: usize = 36;
const BML_ATTR_HEADER_SIZE: usize = 8;

/// Parsed `.BML` binary XML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BmlDocument {
    pub version: u32,
    pub root: BmlNode,
}

/// Attribute entry inside a `.BML` element node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BmlAttr {
    pub key: String,
    pub value: String,
    pub unk: u32,
}

/// Element (`node_type == 1`) or text (`node_type == 3`) node inside a `.BML` tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BmlNode {
    pub unk0: u32,
    pub node_type: u32,
    pub name: String,
    pub val: Option<String>,
    pub attrs: Vec<BmlAttr>,
    pub children: Vec<BmlNode>,
}

impl BmlNode {
    /// Returns the attribute value for `key`, if present.
    pub fn get_attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|attr| attr.key == key)
            .map(|attr| attr.value.as_str())
    }

    /// Updates an existing attribute value for `key` in place.
    pub fn set_attr(&mut self, key: &str, value: &str) -> Result<(), LauncherError> {
        let Some(attr) = self.attrs.iter_mut().find(|attr| attr.key == key) else {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!("Attribute `{key}` not found on <{}>", self.name),
            ));
        };
        attr.value.clear();
        attr.value.push_str(value);
        Ok(())
    }

    /// Counts total nodes in this subtree (including `self`).
    pub fn count_nodes(&self) -> usize {
        let mut total = 1usize;
        for child in &self.children {
            total = total.saturating_add(child.count_nodes());
        }
        total
    }
}

fn align4(n: usize) -> usize {
    (n + 3) & !3
}

fn bml_err(msg: impl Into<String>) -> LauncherError {
    LauncherError::new(ErrorCode::MixPatchFailed, msg)
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, LauncherError> {
    let end = off
        .checked_add(4)
        .ok_or_else(|| bml_err("BML offset overflow"))?;
    let slice = buf
        .get(off..end)
        .ok_or_else(|| bml_err("Unexpected end of BML buffer while reading u32"))?;
    let bytes: [u8; 4] = slice
        .try_into()
        .map_err(|_| bml_err("Invalid u32 slice length in BML"))?;
    Ok(u32::from_le_bytes(bytes))
}

fn consume_budget(remaining: &mut usize, amount: usize) -> Result<(), LauncherError> {
    *remaining = remaining
        .checked_sub(amount)
        .ok_or_else(|| bml_err("BML decoded byte budget exhausted"))?;
    Ok(())
}

fn read_bml_str(
    buf: &[u8],
    off: usize,
    remaining_bytes: &mut usize,
) -> Result<(String, usize), LauncherError> {
    let slen = read_u32_le(buf, off)? as usize;
    if !slen.is_multiple_of(2) {
        return Err(bml_err(format!(
            "BML UTF-16LE string byte length {slen} is not even"
        )));
    }
    consume_budget(remaining_bytes, slen)?;
    let str_start = off
        .checked_add(4)
        .ok_or_else(|| bml_err("BML string offset overflow"))?;
    let str_end = str_start
        .checked_add(slen)
        .ok_or_else(|| bml_err("BML string end offset overflow"))?;
    let raw = buf
        .get(str_start..str_end)
        .ok_or_else(|| bml_err("BML string extends past node bounds"))?;

    let mut units = Vec::with_capacity(slen / 2);
    for &pair in raw.as_chunks::<2>().0 {
        units.push(u16::from_le_bytes(pair));
    }
    while units.last() == Some(&0) {
        units.pop();
    }
    let decoded = String::from_utf16(&units)
        .map_err(|err| bml_err(format!("Invalid UTF-16LE in BML string: {err}")))?;
    let next_off = str_start
        .checked_add(align4(slen))
        .ok_or_else(|| bml_err("BML aligned string offset overflow"))?;
    Ok((decoded, next_off))
}

fn encode_bml_str(s: &str) -> Result<Vec<u8>, LauncherError> {
    let mut raw = Vec::with_capacity((s.len() + 1) * 2);
    for unit in s.encode_utf16() {
        raw.extend_from_slice(&unit.to_le_bytes());
    }
    raw.extend_from_slice(&0u16.to_le_bytes());

    let padded_len = align4(raw.len());
    let len_u32 =
        u32::try_from(padded_len).map_err(|_| bml_err("BML string exceeds u32 length"))?;
    let mut out = Vec::with_capacity(4 + padded_len);
    out.extend_from_slice(&len_u32.to_le_bytes());
    out.extend_from_slice(&raw);
    out.resize(4 + padded_len, 0u8);
    Ok(out)
}

fn parse_bml_node(
    buf: &[u8],
    off: usize,
    depth: usize,
    seen_nodes: &mut usize,
    remaining_bytes: &mut usize,
) -> Result<(BmlNode, usize), LauncherError> {
    if depth > MAX_BML_DEPTH {
        return Err(bml_err(format!(
            "BML nesting depth exceeds maximum of {MAX_BML_DEPTH}"
        )));
    }
    *seen_nodes = seen_nodes.saturating_add(1);
    if *seen_nodes > MAX_BML_NODES {
        return Err(bml_err(format!(
            "BML node count exceeds maximum of {MAX_BML_NODES}"
        )));
    }
    if off
        .checked_add(BML_NODE_HEADER_SIZE)
        .is_none_or(|end| end > buf.len())
    {
        return Err(bml_err("BML node header extends past buffer"));
    }
    consume_budget(remaining_bytes, BML_NODE_HEADER_SIZE)?;

    let unk0 = read_u32_le(buf, off)?;
    let name_off = read_u32_le(buf, off + 4)? as usize;
    let node_size = read_u32_le(buf, off + 8)? as usize;
    let node_type = read_u32_le(buf, off + 12)?;
    let val_off = read_u32_le(buf, off + 16)? as usize;
    let attr_cnt = read_u32_le(buf, off + 20)? as usize;
    let attr_off = read_u32_le(buf, off + 24)? as usize;
    let child_cnt = read_u32_le(buf, off + 28)? as usize;
    let child_off = read_u32_le(buf, off + 32)? as usize;

    if node_size < BML_NODE_HEADER_SIZE {
        return Err(bml_err(format!("Invalid BML node_size {node_size}")));
    }
    if name_off < BML_NODE_HEADER_SIZE {
        return Err(bml_err(format!("Invalid BML name_off {name_off}")));
    }
    if val_off != 0 && val_off < BML_NODE_HEADER_SIZE {
        return Err(bml_err(format!("Invalid BML val_off {val_off}")));
    }
    if val_off != 0 && val_off == name_off {
        return Err(bml_err("BML val_off aliases name_off"));
    }
    if (attr_off != 0 || attr_cnt > 0) && attr_off < BML_NODE_HEADER_SIZE {
        return Err(bml_err(format!("Invalid BML attr_off {attr_off}")));
    }
    if (child_off != 0 || child_cnt > 0) && child_off < BML_NODE_HEADER_SIZE {
        return Err(bml_err(format!("Invalid BML child_off {child_off}")));
    }
    let node_end = off
        .checked_add(node_size)
        .ok_or_else(|| bml_err("BML node_end overflow"))?;
    let node_slice = buf
        .get(off..node_end)
        .ok_or_else(|| bml_err("BML node extends past parent bounds"))?;

    let (name, _) = read_bml_str(node_slice, name_off, remaining_bytes)?;
    let val = if val_off != 0 {
        Some(read_bml_str(node_slice, val_off, remaining_bytes)?.0)
    } else {
        None
    };

    let mut attrs = Vec::with_capacity(attr_cnt.min(1024));
    if attr_cnt > 0 {
        let mut aoff = attr_off;
        for _ in 0..attr_cnt {
            if aoff
                .checked_add(BML_ATTR_HEADER_SIZE)
                .is_none_or(|end| end > node_slice.len())
            {
                return Err(bml_err("BML attribute header extends past node bounds"));
            }
            consume_budget(remaining_bytes, BML_ATTR_HEADER_SIZE)?;
            let asize = read_u32_le(node_slice, aoff)? as usize;
            let aunk = read_u32_le(node_slice, aoff + 4)?;
            if asize < BML_ATTR_HEADER_SIZE {
                return Err(bml_err(format!("Invalid BML attribute size {asize}")));
            }
            let attr_end = aoff
                .checked_add(asize)
                .ok_or_else(|| bml_err("BML attribute end overflow"))?;
            let attr_slice = node_slice
                .get(aoff..attr_end)
                .ok_or_else(|| bml_err("BML attribute extends past node bounds"))?;
            let (key, next) = read_bml_str(attr_slice, BML_ATTR_HEADER_SIZE, remaining_bytes)?;
            let (value, _) = read_bml_str(attr_slice, next, remaining_bytes)?;
            attrs.push(BmlAttr {
                key,
                value,
                unk: aunk,
            });
            aoff = attr_end;
        }
    }

    let mut children = Vec::with_capacity(child_cnt.min(1024));
    if child_cnt > 0 {
        let mut coff = child_off;
        for _ in 0..child_cnt {
            let (child, csize) =
                parse_bml_node(node_slice, coff, depth + 1, seen_nodes, remaining_bytes)?;
            children.push(child);
            coff = coff
                .checked_add(csize)
                .ok_or_else(|| bml_err("BML child offset overflow"))?;
        }
    }

    Ok((
        BmlNode {
            unk0,
            node_type,
            name,
            val,
            attrs,
            children,
        },
        node_size,
    ))
}

/// Parses a Milestone `.BML` binary XML payload into a [`BmlDocument`].
pub fn parse_bml(buf: &[u8]) -> Result<BmlDocument, LauncherError> {
    if buf.len() < BML_HEADER_SIZE {
        return Err(bml_err("BML buffer shorter than 12-byte header"));
    }
    let version = read_u32_le(buf, 0)?;
    let root_off = read_u32_le(buf, 4)? as usize;
    let total_nodes = read_u32_le(buf, 8)? as usize;
    if root_off < BML_HEADER_SIZE || root_off >= buf.len() {
        return Err(bml_err(format!("Invalid BML root_off {root_off}")));
    }

    let mut seen_nodes = 0usize;
    let mut remaining_bytes = buf.len().min(MAX_BML_DECODED_BYTES);
    let (root, root_size) =
        parse_bml_node(buf, root_off, 0, &mut seen_nodes, &mut remaining_bytes)?;
    if root_off + root_size != buf.len() {
        return Err(bml_err(format!(
            "BML root node ends at {} but buffer length is {}",
            root_off + root_size,
            buf.len()
        )));
    }
    if root.count_nodes() != total_nodes {
        return Err(bml_err(format!(
            "BML total_nodes header mismatch: header={total_nodes}, parsed={}",
            root.count_nodes()
        )));
    }

    Ok(BmlDocument { version, root })
}

fn serialize_bml_node(node: &BmlNode) -> Result<Vec<u8>, LauncherError> {
    let name_bytes = encode_bml_str(&node.name)?;
    let name_off = BML_NODE_HEADER_SIZE;
    let mut cur = name_off + name_bytes.len();

    let (val_off, val_bytes) = if let Some(val) = &node.val {
        let bytes = encode_bml_str(val)?;
        let off = cur;
        cur += bytes.len();
        (off, bytes)
    } else {
        (0, Vec::new())
    };

    let mut attrs_bytes = Vec::new();
    let attr_off = if node.attrs.is_empty() {
        0
    } else {
        let off = cur;
        for attr in &node.attrs {
            let kb = encode_bml_str(&attr.key)?;
            let vb = encode_bml_str(&attr.value)?;
            let asize = BML_ATTR_HEADER_SIZE + kb.len() + vb.len();
            let asize_u32 =
                u32::try_from(asize).map_err(|_| bml_err("BML attribute exceeds u32 size"))?;
            attrs_bytes.extend_from_slice(&asize_u32.to_le_bytes());
            attrs_bytes.extend_from_slice(&attr.unk.to_le_bytes());
            attrs_bytes.extend_from_slice(&kb);
            attrs_bytes.extend_from_slice(&vb);
        }
        cur += attrs_bytes.len();
        off
    };

    let mut children_bytes = Vec::new();
    let child_off = if node.children.is_empty() {
        0
    } else {
        let off = cur;
        for child in &node.children {
            children_bytes.extend_from_slice(&serialize_bml_node(child)?);
        }
        cur += children_bytes.len();
        off
    };

    let node_size_u32 = u32::try_from(cur).map_err(|_| bml_err("BML node exceeds u32 size"))?;
    let name_off_u32 = u32::try_from(name_off).map_err(|_| bml_err("BML name_off overflow"))?;
    let val_off_u32 = u32::try_from(val_off).map_err(|_| bml_err("BML val_off overflow"))?;
    let attr_cnt_u32 =
        u32::try_from(node.attrs.len()).map_err(|_| bml_err("BML attr_cnt overflow"))?;
    let attr_off_u32 = u32::try_from(attr_off).map_err(|_| bml_err("BML attr_off overflow"))?;
    let child_cnt_u32 =
        u32::try_from(node.children.len()).map_err(|_| bml_err("BML child_cnt overflow"))?;
    let child_off_u32 = u32::try_from(child_off).map_err(|_| bml_err("BML child_off overflow"))?;

    let mut out = Vec::with_capacity(cur);
    for field in [
        node.unk0,
        name_off_u32,
        node_size_u32,
        node.node_type,
        val_off_u32,
        attr_cnt_u32,
        attr_off_u32,
        child_cnt_u32,
        child_off_u32,
    ] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&name_bytes);
    out.extend_from_slice(&val_bytes);
    out.extend_from_slice(&attrs_bytes);
    out.extend_from_slice(&children_bytes);
    Ok(out)
}

/// Serializes a [`BmlDocument`] back into Milestone `.BML` binary format.
pub fn serialize_bml(doc: &BmlDocument) -> Result<Vec<u8>, LauncherError> {
    let total_nodes = u32::try_from(doc.root.count_nodes())
        .map_err(|_| bml_err("BML total_nodes exceeds u32"))?;
    let body = serialize_bml_node(&doc.root)?;
    let mut out = Vec::with_capacity(BML_HEADER_SIZE + body.len());
    out.extend_from_slice(&doc.version.to_le_bytes());
    out.extend_from_slice(&(BML_HEADER_SIZE as u32).to_le_bytes());
    out.extend_from_slice(&total_nodes.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> BmlDocument {
        BmlDocument {
            version: 0,
            root: BmlNode {
                unk0: 0,
                node_type: 1,
                name: "RenderPipeline".to_string(),
                val: None,
                attrs: vec![BmlAttr {
                    key: "Version".to_string(),
                    value: "1".to_string(),
                    unk: 7,
                }],
                children: vec![
                    BmlNode {
                        unk0: 0,
                        node_type: 1,
                        name: "Scene".to_string(),
                        val: None,
                        attrs: vec![
                            BmlAttr {
                                key: "Type".to_string(),
                                value: "Race".to_string(),
                                unk: 0,
                            },
                            BmlAttr {
                                key: "OddLen".to_string(),
                                value: "abc".to_string(),
                                unk: 1,
                            },
                        ],
                        children: vec![BmlNode {
                            unk0: 0,
                            node_type: 3,
                            name: "#text".to_string(),
                            val: Some("Hello".to_string()),
                            attrs: vec![],
                            children: vec![],
                        }],
                    },
                    BmlNode {
                        unk0: 0,
                        node_type: 1,
                        name: "Empty".to_string(),
                        val: None,
                        attrs: vec![],
                        children: vec![],
                    },
                ],
            },
        }
    }

    #[test]
    fn bml_round_trip_is_byte_exact_and_enforces_align4_strings() {
        let doc = sample_doc();
        let bytes = serialize_bml(&doc).expect("serialize");
        let reparsed = parse_bml(&bytes).expect("parse");
        assert_eq!(reparsed, doc);
        let bytes2 = serialize_bml(&reparsed).expect("re-serialize");
        assert_eq!(bytes2, bytes);

        // "abc\0" is 8 bytes UTF-16LE (already 4-byte aligned);
        // "ab\0" is 6 bytes UTF-16LE -> align4 prefix must be 8.
        let encoded_even = encode_bml_str("ab").expect("encode");
        assert_eq!(
            u32::from_le_bytes(encoded_even[0..4].try_into().unwrap()),
            8
        );
        assert_eq!(encoded_even.len(), 12);
    }

    #[test]
    fn bml_recounts_total_nodes_when_children_removed() {
        let mut doc = sample_doc();
        assert_eq!(doc.root.count_nodes(), 4);
        doc.root.children.pop();
        let bytes = serialize_bml(&doc).expect("serialize");
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 3);
        let parsed = parse_bml(&bytes).expect("parse");
        assert_eq!(parsed.root.count_nodes(), 3);
    }

    #[test]
    fn bml_rejects_malformed_inputs_and_excess_depth() {
        assert_eq!(
            parse_bml(&[0u8; 4]).expect_err("short header").code,
            ErrorCode::MixPatchFailed
        );

        let mut bad_root = serialize_bml(&sample_doc()).expect("serialize");
        bad_root[4..8].copy_from_slice(&9999u32.to_le_bytes());
        assert_eq!(
            parse_bml(&bad_root).expect_err("bad root_off").code,
            ErrorCode::MixPatchFailed
        );

        let mut bad_total = serialize_bml(&sample_doc()).expect("serialize");
        bad_total[8..12].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(
            parse_bml(&bad_total).expect_err("bad total_nodes").code,
            ErrorCode::MixPatchFailed
        );

        // Depth > MAX_BML_DEPTH
        let mut deep = BmlNode {
            unk0: 0,
            node_type: 1,
            name: "Leaf".to_string(),
            val: None,
            attrs: vec![],
            children: vec![],
        };
        for _ in 0..=MAX_BML_DEPTH {
            deep = BmlNode {
                unk0: 0,
                node_type: 1,
                name: "N".to_string(),
                val: None,
                attrs: vec![],
                children: vec![deep],
            };
        }
        let deep_bytes = serialize_bml(&BmlDocument {
            version: 0,
            root: deep,
        })
        .expect("serialize deep");
        assert_eq!(
            parse_bml(&deep_bytes).expect_err("excess depth").code,
            ErrorCode::MixPatchFailed
        );
    }

    #[test]
    fn bml_rejects_aliased_or_header_overlapping_offsets() {
        let base_doc = BmlDocument {
            version: 0,
            root: BmlNode {
                unk0: 0,
                node_type: 1,
                name: "Root".to_string(),
                val: Some("Val".to_string()),
                attrs: vec![],
                children: vec![],
            },
        };
        let valid = serialize_bml(&base_doc).expect("serialize");
        let root = BML_HEADER_SIZE;

        // 1. Aliased val_off == name_off
        let mut aliased = valid.clone();
        let name_off = u32::from_le_bytes(aliased[root + 4..root + 8].try_into().unwrap());
        aliased[root + 16..root + 20].copy_from_slice(&name_off.to_le_bytes());
        assert_eq!(
            parse_bml(&aliased)
                .expect_err("aliased val_off == name_off must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        // 2. Non-zero val_off < BML_NODE_HEADER_SIZE (36)
        let mut low_val = valid.clone();
        low_val[root + 16..root + 20].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(
            parse_bml(&low_val)
                .expect_err("val_off < BML_NODE_HEADER_SIZE must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        // 3. child_cnt = 1 with child_off = 0 (must fail with offset error, not recurse)
        let mut zero_child_off = valid.clone();
        zero_child_off[8..12].copy_from_slice(&2u32.to_le_bytes());
        zero_child_off[root + 28..root + 32].copy_from_slice(&1u32.to_le_bytes());
        zero_child_off[root + 32..root + 36].copy_from_slice(&0u32.to_le_bytes());
        let err =
            parse_bml(&zero_child_off).expect_err("child_off = 0 with child_cnt = 1 must fail");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
        assert!(
            !err.message.contains("depth"),
            "must reject invalid child_off before recursing: {}",
            err.message
        );
    }

    #[test]
    fn bml_set_attr_preserves_align4_and_rejects_missing_key() {
        let mut doc = sample_doc();
        let scene = &mut doc.root.children[0];

        scene.set_attr("OddLen", "0.75").expect("set OddLen");
        let missing_err = scene
            .set_attr("DoesNotExist", "1")
            .expect_err("missing key must fail");
        assert_eq!(missing_err.code, ErrorCode::MixPatchFailed);
        assert_eq!(scene.get_attr("OddLen"), Some("0.75"));

        for value in ["", "a", "ab", "abc", "70", "0.75"] {
            doc.root.children[0]
                .set_attr("OddLen", value)
                .expect("update OddLen");
            let bytes = serialize_bml(&doc).expect("serialize");
            assert_eq!(
                bytes.len() % 4,
                0,
                "serialized BML must remain 4-byte aligned"
            );
            let reparsed = parse_bml(&bytes).expect("reparse");
            assert_eq!(reparsed.root.children[0].get_attr("OddLen"), Some(value));
        }
    }

    #[test]
    fn bml_parse_enforces_budget_on_dense_empty_attributes() {
        // Craft a raw node with 0-byte name and 2 attributes whose key/value slen == 0.
        // Without debiting BML_ATTR_HEADER_SIZE per attribute, only BML_NODE_HEADER_SIZE is debited.
        let attr_cnt = 2u32;
        let name_off = BML_NODE_HEADER_SIZE as u32;
        let attr_off = name_off + 4; // 4-byte slen=0 for name
        let attr_size = (BML_ATTR_HEADER_SIZE + 8) as u32; // header + key(slen=0) + val(slen=0)
        let node_size = attr_off + attr_cnt * attr_size;

        let mut node_buf = Vec::with_capacity(node_size as usize);
        for field in [
            0u32,      // unk0
            name_off,  // name_off
            node_size, // node_size
            1u32,      // node_type
            0u32,      // val_off
            attr_cnt,  // attr_cnt
            attr_off,  // attr_off
            0u32,      // child_cnt
            0u32,      // child_off
        ] {
            node_buf.extend_from_slice(&field.to_le_bytes());
        }
        node_buf.extend_from_slice(&0u32.to_le_bytes()); // name slen = 0
        for _ in 0..attr_cnt {
            node_buf.extend_from_slice(&attr_size.to_le_bytes());
            node_buf.extend_from_slice(&0u32.to_le_bytes()); // unk
            node_buf.extend_from_slice(&0u32.to_le_bytes()); // key slen = 0
            node_buf.extend_from_slice(&0u32.to_le_bytes()); // val slen = 0
        }

        let mut seen = 0usize;
        let mut tight_budget = BML_NODE_HEADER_SIZE + BML_ATTR_HEADER_SIZE;
        let err = parse_bml_node(&node_buf, 0, 0, &mut seen, &mut tight_budget)
            .expect_err("dense empty attributes must exhaust decoded byte budget");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
        assert!(
            err.message.contains("budget"),
            "unexpected error: {}",
            err.message
        );
    }
}
