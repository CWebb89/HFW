//! One expansion policy for model, settings and whole-project reads.

use std::io::{Read, Seek};
use zip::ZipArchive;

use super::directory;
use crate::MeshError;
use crate::MeshError::InvalidThreeMf;

const MIB: u64 = 1024 * 1024;
const TOTAL_MIB: u64 = 256;
const METADATA_MIB: u64 = 32;

pub(super) struct Budget {
    total: u64,
    metadata: u64,
}

impl Budget {
    pub(super) fn new() -> Self {
        Self {
            total: TOTAL_MIB * MIB,
            metadata: METADATA_MIB * MIB,
        }
    }

    pub(super) fn include(&mut self, name: &str, size: u64) -> Result<(), MeshError> {
        self.total = self.total.checked_sub(size).ok_or_else(|| {
            InvalidThreeMf(format!(
                "expanded archive exceeds {TOTAL_MIB} MiB at {name}"
            ))
        })?;
        if name.starts_with("Metadata/") {
            self.metadata = self.metadata.checked_sub(size).ok_or_else(|| {
                InvalidThreeMf(format!(
                    "expanded metadata exceeds {METADATA_MIB} MiB at {name}"
                ))
            })?;
        }
        Ok(())
    }
}

pub(super) fn unreadable(error: zip::result::ZipError) -> MeshError {
    InvalidThreeMf(format!("unreadable archive: {error}"))
}

type Archive<R> = ZipArchive<directory::Source<R>>;

pub(super) fn open<R: Read + Seek>(reader: R) -> Result<Archive<R>, MeshError> {
    probe(reader)?.ok_or_else(|| InvalidThreeMf("missing ZIP signature".into()))
}

fn probe<R: Read + Seek>(mut reader: R) -> Result<Option<Archive<R>>, MeshError> {
    let mut signature = Vec::new();
    reader
        .rewind()
        .and_then(|()| reader.by_ref().take(2).read_to_end(&mut signature))
        .map_err(|io| MeshError::Io(io.to_string()))?;
    if signature != b"PK" {
        return Ok(None);
    }
    let mut archive = directory::open(reader)?;
    let mut budget = Budget::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(unreadable)?;
        budget.include(entry.name(), entry.size())?;
    }
    Ok(Some(archive))
}

pub(super) fn part<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
) -> Result<(String, Vec<u8>), MeshError> {
    let entry = archive.by_index(index).map_err(unreadable)?;
    let name = entry.name().to_owned();
    let expected = entry.size();
    let mut bytes = Vec::new();
    let actual = entry
        .take(expected + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| InvalidThreeMf(format!("cannot read {name}: {error}")))?;
    if actual as u64 != expected {
        return Err(InvalidThreeMf(format!(
            "expanded size of {name} does not match the declared {expected} bytes"
        )));
    }
    Ok((name, bytes))
}

pub(super) fn parts<R: Read + Seek>(
    reader: R,
    metadata_only: bool,
) -> Result<Vec<(String, Vec<u8>)>, MeshError> {
    let mut archive = if metadata_only {
        let Some(archive) = probe(reader)? else {
            return Ok(Vec::new());
        };
        archive
    } else {
        open(reader)?
    };
    let mut parts = Vec::new();
    for index in 0..archive.len() {
        let Some(name) = archive.name_for_index(index) else {
            return Err(InvalidThreeMf(format!("missing archive entry {index}")));
        };
        if name.ends_with(['/', '\\']) || (metadata_only && !name.starts_with("Metadata/")) {
            continue;
        }
        parts.push(part(&mut archive, index)?);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_include_the_boundary_without_wrapping() {
        let mut budget = Budget::new();
        budget.include("Metadata/a", 1).unwrap();
        budget
            .include("Metadata/b", METADATA_MIB * MIB - 1)
            .unwrap();
        assert!(budget.include("Metadata/c", 1).is_err());

        let mut budget = Budget::new();
        budget.include("Metadata/config", 1).unwrap();
        budget
            .include("3D/main.model", TOTAL_MIB * MIB - 1)
            .unwrap();
        assert!(budget.include("other", 1).is_err());
        assert!(Budget::new().include("giant", u64::MAX).is_err());
    }
}
