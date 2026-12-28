//! Malformed files should result in an error instead of a panic.

use rbx_dom_weak::{InstanceBuilder, WeakDom};

use crate::{from_reader, CompressionType, Serializer};

/// The size of a chunk's name, compressed length, length, and reserved space.
const CHUNK_HEADER_LEN: usize = 16;

/// Serializes a Folder which contains another Folder.
fn serialize(compression: CompressionType) -> Vec<u8> {
    let dom = WeakDom::new(
        InstanceBuilder::new("DataModel")
            .with_child(InstanceBuilder::new("Folder").with_child(InstanceBuilder::new("Folder"))),
    );

    let mut buffer = Vec::new();
    Serializer::new()
        .compression_type(compression)
        .serialize(&mut buffer, &dom, dom.root().children())
        .unwrap();
    buffer
}

fn find_chunk(buffer: &[u8], name: &[u8; 4]) -> usize {
    buffer
        .windows(name.len())
        .position(|window| window == name)
        .unwrap()
}

/// Replaces the contents of the PRNT chunk, where each entry is the referent of
/// an instance and the referent of its parent.
fn with_parents(entries: &[(i32, i32)]) -> Vec<u8> {
    fn write_referents(buffer: &mut Vec<u8>, referents: impl Iterator<Item = i32>) {
        let mut last = 0;
        let encoded: Vec<[u8; 4]> = referents
            .map(|referent| {
                let delta = referent - last;
                last = referent;
                ((delta << 1) ^ (delta >> 31)).to_be_bytes()
            })
            .collect();

        for byte in 0..4 {
            buffer.extend(encoded.iter().map(|bytes| bytes[byte]));
        }
    }

    let mut data = vec![0];
    data.extend((entries.len() as u32).to_le_bytes());
    write_referents(&mut data, entries.iter().map(|entry| entry.0));
    write_referents(&mut data, entries.iter().map(|entry| entry.1));

    let mut buffer = serialize(CompressionType::None);
    let prnt = find_chunk(&buffer, b"PRNT");
    let end = find_chunk(&buffer, b"END\0");

    let mut chunk = b"PRNT".to_vec();
    chunk.extend(0u32.to_le_bytes());
    chunk.extend((data.len() as u32).to_le_bytes());
    chunk.extend(0u32.to_le_bytes());
    chunk.extend(data);

    buffer.splice(prnt..end, chunk);
    buffer
}

fn assert_error(buffer: &[u8], message: &str) {
    let error = from_reader(buffer).unwrap_err().to_string();
    assert!(error.contains(message), "unexpected error: {error}");
}

#[test]
fn valid_parents() {
    let dom = from_reader(&with_parents(&[(0, -1), (1, 0)])[..]).unwrap();
    assert_eq!(dom.root().children().len(), 1);
}

#[test]
fn unknown_parent() {
    assert_error(&with_parents(&[(0, -1), (1, 5)]), "referent 5");
}

#[test]
fn unknown_child() {
    assert_error(&with_parents(&[(0, -1), (5, 0)]), "referent 5");
}

#[test]
fn duplicate_parent() {
    assert_error(
        &with_parents(&[(0, -1), (1, 0), (1, -1)]),
        "Referent 1 has more than one parent",
    );
}

#[test]
fn reserved_space_not_zero() {
    let mut buffer = serialize(CompressionType::None);
    let prnt = find_chunk(&buffer, b"PRNT");
    buffer[prnt + 12] = 1;
    assert_error(&buffer, "reserved space was not zero");
}

#[test]
fn truncated_chunk() {
    let mut buffer = serialize(CompressionType::None);
    let prnt = find_chunk(&buffer, b"PRNT");
    buffer.truncate(prnt + CHUNK_HEADER_LEN + 2);
    assert_error(&buffer, "but it contained 2");
}

#[test]
fn truncated_compressed_chunk() {
    for compression in [CompressionType::Lz4, CompressionType::Zstd] {
        let mut buffer = serialize(compression);
        let prnt = find_chunk(&buffer, b"PRNT");
        buffer.truncate(prnt + CHUNK_HEADER_LEN + 2);
        assert!(from_reader(&buffer[..]).is_err());
    }
}
