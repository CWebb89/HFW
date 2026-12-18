use super::*;
use std::io::Cursor;

fn with_declared_sizes(parts: &[(&str, u32)]) -> Vec<u8> {
    let contents: Vec<_> = parts.iter().map(|(name, _)| (*name, vec![42; 4])).collect();
    let mut zip = write_archive(&contents).unwrap();
    let entries: Vec<_> = zip
        .windows(4)
        .enumerate()
        .filter_map(|(i, signature)| (signature == b"PK\x01\x02").then_some(i))
        .collect();
    assert_eq!(entries.len(), parts.len());
    for (entry, (_, size)) in entries.into_iter().zip(parts) {
        zip[entry + 24..entry + 28].copy_from_slice(&size.to_le_bytes());
    }
    zip
}

#[test]
fn reject_a_combined_excess_before_reading_the_first_part() {
    let bytes = with_declared_sizes(&[
        ("thumbnail", 128 << 20),
        ("3D/3dmodel.model", (128 << 20) + 1),
    ]);
    for error in [
        archive_parts(Cursor::new(&bytes)).unwrap_err(),
        from_3mf_reader(Cursor::new(&bytes)).unwrap_err(),
    ] {
        let reason = error.to_string();
        assert!(reason.contains("256 MiB"), "{reason}");
    }
}

#[test]
fn metadata_cannot_hide_a_size_mismatch() {
    for size in [0, 3, 5] {
        let bytes = with_declared_sizes(&[("Metadata/config", size)]);
        for error in [
            metadata_from_reader(Cursor::new(&bytes)).unwrap_err(),
            archive_parts(Cursor::new(&bytes)).unwrap_err(),
        ] {
            let reason = error.to_string();
            assert!(reason.contains("Metadata/config"), "{reason}");
        }
    }
}

#[test]
fn metadata_distinguishes_unrelated_input_from_a_truncated_zip() {
    assert!(metadata_from_reader(Cursor::new(b"solid cube"))
        .unwrap()
        .is_empty());
    let mut bytes = write_archive(&[("Metadata/config", vec![42])]).unwrap();
    bytes.truncate(bytes.len() - 12);
    assert!(metadata_from_reader(Cursor::new(bytes)).is_err());
}

fn refused_by_all(bytes: &[u8], why: &str) {
    for error in [
        from_3mf_reader(Cursor::new(bytes)).map(drop),
        metadata_from_reader(Cursor::new(bytes)).map(drop),
        archive_parts(Cursor::new(bytes)).map(drop),
    ] {
        let reason = error.unwrap_err().to_string();
        assert!(reason.contains(why), "{reason}");
    }
}

#[test]
fn directory_limits_precede_indexing() {
    let mut zip = write_archive(&[("a", vec![])]).unwrap();
    let footer = zip.len() - 22;
    let start = u32::from_le_bytes(zip[footer + 16..footer + 20].try_into().unwrap());
    zip[start as usize] = 0;
    zip[footer + 8..footer + 12].copy_from_slice(&[1, 16, 1, 16]);
    refused_by_all(&zip, "4097 entries");
    zip[footer + 8..footer + 12].copy_from_slice(&[1, 0, 1, 0]);
    zip[footer + 12..footer + 16].copy_from_slice(&((4_u32 << 20) + 1).to_le_bytes());
    refused_by_all(&zip, "directory exceeds 4 MiB");
}

#[test]
fn duplicate_names_are_not_collapsed() {
    let mut zip = write_archive(&[("Metadata/a", vec![1]), ("Metadata/b", vec![2])]).unwrap();
    while let Some(i) = zip.windows(10).position(|w| w == b"Metadata/b") {
        zip[i + 9] = b'a';
    }
    refused_by_all(&zip, "duplicate");
    assert!(write_archive(&[("a", vec![]), ("a", vec![])]).is_err());
}

#[test]
fn directory_must_match_its_footer() {
    let mut zip = write_archive(&[("a", vec![]), ("b", vec![])]).unwrap();
    let footer = zip.len() - 22;
    zip[footer + 8..footer + 12].copy_from_slice(&[1, 0, 1, 0]);
    refused_by_all(&zip, "directory");
    zip[footer + 8..footer + 12].fill(255);
    refused_by_all(&zip, "ZIP64");
}

#[test]
fn comments_are_allowed_but_two_footers_are_ambiguous() {
    let mut zip = write_archive(&[("a", vec![42])]).unwrap();
    let end = zip.len();
    zip[end - 2..].copy_from_slice(&22_u16.to_le_bytes());
    zip.extend_from_slice(&[b'x'; 22]);
    assert_eq!(archive_parts(Cursor::new(&zip)).unwrap()[0].1, [42]);
    zip[end..].fill(0);
    zip[end..end + 4].copy_from_slice(b"PK\x05\x06");
    refused_by_all(&zip, "ambiguous");
}

#[test]
fn a_bad_index_cannot_fall_back_to_an_embedded_archive() {
    let inner = write_archive(&[("Metadata/inner", vec![42])]).unwrap();
    let mut outer = write_archive(&[("outer", vec![])]).unwrap();
    let footer = outer.len() - 22;
    let start = u32::from_le_bytes(outer[footer + 16..footer + 20].try_into().unwrap()) as usize;
    outer[start + 42..start + 46].copy_from_slice(&u32::MAX.to_le_bytes());
    outer.splice(start..start, inner.iter().copied());
    let offset = (start + inner.len()) as u32;
    let end = outer.len();
    outer[end - 6..end - 2].copy_from_slice(&offset.to_le_bytes());
    assert!(archive_parts(Cursor::new(outer)).is_err());
}

#[test]
fn writer_obeys_the_same_directory_byte_limit() {
    let prefix = "x".repeat(4096 - 46 - 4);
    let names: Vec<_> = (0..1024).map(|i| format!("{prefix}{i:04}")).collect();
    let mut parts: Vec<_> = names.iter().map(|name| (name.as_str(), vec![])).collect();
    let bytes = write_archive(&parts).unwrap();
    assert_eq!(
        archive_parts(Cursor::new(bytes)).unwrap().len(),
        names.len()
    );
    let longer = format!("{}y", names[0]);
    parts[0].0 = &longer;
    let error = write_archive(&parts).unwrap_err().to_string();
    assert!(error.contains("directory exceeds 4 MiB"), "{error}");
}

#[test]
fn duplicate_decoded_names_are_rejected_too() {
    let mut zip = write_archive(&[("a", vec![]), ("b", vec![])]).unwrap();
    let entries: Vec<_> = zip
        .windows(4)
        .enumerate()
        .filter_map(|(i, w)| (w == b"PK\x01\x02").then_some(i))
        .collect();
    assert_eq!(entries.len(), 2);
    for (i, entry) in entries.into_iter().enumerate() {
        zip[entry + 9] |= 8;
        zip[entry + 46] = 0xfe + i as u8;
    }
    refused_by_all(&zip, "duplicate decoded");
}
