//! Validate a single-disk ZIP directory before the ZIP library builds its index.

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::rc::Rc;

use zip::ZipArchive;

use super::archive::unreadable;
use crate::MeshError;
use crate::MeshError::InvalidThreeMf;

const MAX_ENTRIES: usize = 4096;
const DIRECTORY_MIB: usize = 4;
const MAX_BYTES: usize = DIRECTORY_MIB << 20;
const RECORD: usize = 46;
const FOOTER: usize = 22;
const MAX_TAIL: usize = FOOTER + u16::MAX as usize;
const END: &[u8] = b"PK\x05\x06";

fn invalid(reason: &str) -> MeshError {
    InvalidThreeMf(format!("invalid ZIP directory: {reason}"))
}

fn io_error(error: io::Error) -> MeshError {
    MeshError::Io(error.to_string())
}

fn short(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize
}

fn long(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn check_count(count: usize) -> Result<(), MeshError> {
    if count > MAX_ENTRIES {
        return Err(InvalidThreeMf(format!(
            "archive has {count} entries; limit is {MAX_ENTRIES}"
        )));
    }
    Ok(())
}

fn check_size(size: usize) -> Result<(), MeshError> {
    if size > MAX_BYTES {
        return Err(InvalidThreeMf(format!(
            "ZIP directory exceeds {DIRECTORY_MIB} MiB"
        )));
    }
    Ok(())
}

pub(super) fn check_names(parts: &[(&str, Vec<u8>)]) -> Result<(), MeshError> {
    check_count(parts.len())?;
    let mut size = 0;
    for (name, _) in parts {
        if name.len() > u16::MAX as usize {
            return Err(invalid("part name too long"));
        }
        size += RECORD + name.len();
        check_size(size)?;
    }
    Ok(())
}

fn footer(tail: &[u8]) -> Result<usize, MeshError> {
    let mut candidates = tail
        .windows(FOOTER)
        .enumerate()
        .filter(|(i, block)| block.starts_with(END) && i + FOOTER + short(block, 20) == tail.len());
    let (at, _) = candidates
        .next()
        .ok_or_else(|| invalid("missing end record"))?;
    if candidates.next().is_some() {
        return Err(invalid("ambiguous end records"));
    }
    Ok(at)
}

fn check_records(mut bytes: &[u8], count: usize) -> Result<(), MeshError> {
    let mut names = HashSet::new();
    for _ in 0..count {
        if bytes.len() < RECORD || !bytes.starts_with(b"PK\x01\x02") {
            return Err(invalid("missing file record"));
        }
        let name_end = RECORD + short(bytes, 28);
        let end = name_end + short(bytes, 30) + short(bytes, 32);
        if end > bytes.len() || short(bytes, 34) != 0 {
            return Err(invalid("truncated or multi-disk file record"));
        }
        if !names.insert(&bytes[RECORD..name_end]) {
            return Err(invalid("duplicate part name"));
        }
        bytes = &bytes[end..];
    }
    if !bytes.is_empty() {
        return Err(invalid("record count does not match directory size"));
    }
    Ok(())
}

/// Only this snapshot is visible during indexing. The ZIP reader can search
/// backwards for another end record if it fails to parse the first one.
struct Snapshot {
    base: u64,
    bytes: Cursor<Vec<u8>>,
}

impl Snapshot {
    fn read(reader: &mut (impl Read + Seek)) -> Result<(Self, usize), MeshError> {
        let length = reader.seek(SeekFrom::End(0)).map_err(io_error)?;
        let tail_len = length.min(MAX_TAIL as u64);
        let mut tail = vec![0; tail_len as usize];
        reader
            .seek(SeekFrom::End(-(tail_len as i64)))
            .map_err(io_error)?;
        reader.read_exact(&mut tail).map_err(io_error)?;
        let at = footer(&tail)?;
        let block = &tail[at..at + FOOTER];
        let count = short(block, 10);
        let size = long(block, 12);
        let start = long(block, 16);
        if count == u16::MAX as usize || size == u32::MAX || start == u32::MAX {
            return Err(invalid("ZIP64 directories are not supported"));
        }
        if long(block, 4) != 0 || short(block, 8) != count {
            return Err(invalid("multi-disk or inconsistent entry count"));
        }
        check_count(count)?;
        check_size(size as usize)?;
        let start = u64::from(start);
        if start + u64::from(size) != length - tail_len + at as u64 {
            return Err(invalid("offset and size do not meet the end record"));
        }

        let padding = start.min(MAX_TAIL as u64) as usize;
        let mut bytes = vec![0; padding + size as usize + FOOTER];
        let (prefix, end) = bytes.split_at_mut(padding + size as usize);
        let records = &mut prefix[padding..];
        reader.seek(SeekFrom::Start(start)).map_err(io_error)?;
        reader.read_exact(records).map_err(io_error)?;
        check_records(records, count)?;
        if records.windows(4).any(|w| w == END) {
            return Err(invalid("ambiguous embedded end record"));
        }
        end[..20].copy_from_slice(&block[..20]);
        Ok((
            Self {
                base: start - padding as u64,
                bytes: Cursor::new(bytes),
            },
            count,
        ))
    }

    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let relative = match pos {
            SeekFrom::Start(at) => SeekFrom::Start(at.checked_sub(self.base).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "outside ZIP directory")
            })?),
            other => other,
        };
        Ok(self.base + self.bytes.seek(relative)?)
    }
}

pub(super) struct Source<R> {
    reader: R,
    index: Rc<RefCell<Option<Snapshot>>>,
}

impl<R: Read> Read for Source<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.index.borrow_mut().as_mut() {
            Some(index) => index.bytes.read(buf),
            None => self.reader.read(buf),
        }
    }
}

impl<R: Seek> Seek for Source<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self.index.borrow_mut().as_mut() {
            Some(index) => index.seek(pos),
            None => self.reader.seek(pos),
        }
    }
}

pub(super) fn open<R: Read + Seek>(mut reader: R) -> Result<ZipArchive<Source<R>>, MeshError> {
    let (snapshot, count) = Snapshot::read(&mut reader)?;
    let index = Rc::new(RefCell::new(Some(snapshot)));
    let archive = ZipArchive::new(Source {
        reader,
        index: Rc::clone(&index),
    })
    .map_err(unreadable)?;
    index.take();
    if archive.len() != count {
        return Err(invalid("duplicate decoded part name"));
    }
    Ok(archive)
}

pub(super) fn check_written(bytes: &[u8]) -> Result<(), MeshError> {
    Snapshot::read(&mut Cursor::new(bytes)).map(drop)
}
