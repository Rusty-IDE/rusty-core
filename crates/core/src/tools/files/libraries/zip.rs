//! Reads zip archives, as far as the sources of Java libraries need it.
//!
//! We did not take a crate for it: the usual one brings encryption and five ways to compress, and these archives use one.
//!
//! Known weakness: archives of more than 4 GB or 65,535 files are refused.

use std::io::{self, Read};

use flate2::read::DeflateDecoder;

/// How the parts of an archive begin: the end of the list of files, a file in that list, and a file itself.
const END: &[u8] = b"PK\x05\x06";
const LISTED: &[u8] = b"PK\x01\x02";
const FILE: &[u8] = b"PK\x03\x04";

/// How long these parts are without the names.
const END_LENGTH: usize = 22;
const LISTED_LENGTH: usize = 46;
const FILE_LENGTH: usize = 30;

/// The ways a file can be stored.
const PLAIN: usize = 0;
const DEFLATED: usize = 8;

/// A file in an archive.
pub struct Packed<'a> {
    /// Its path. It can be anything, also one that leads outside.
    pub name: String,
    method: usize,
    content: &'a [u8],
}

/// The files of an archive.
pub fn files(archive: &[u8]) -> io::Result<Vec<Packed<'_>>> {
    let ends = archive.windows(END.len()).rposition(|bytes| bytes == END);
    let end = part(archive, ends.ok_or_else(broken)?, END_LENGTH)?;
    let (count, mut at) = (number(end, 10, 2), number(end, 16, 4));
    let mut files = Vec::new();
    for _ in 0..count {
        let listed = part(archive, at, LISTED_LENGTH)?;
        if !listed.starts_with(LISTED) {
            return Err(broken());
        }
        let length = number(listed, 28, 2);
        let name = part(archive, at + LISTED_LENGTH, length)?;
        files.push(Packed {
            name: String::from_utf8_lossy(name).into_owned(),
            method: number(listed, 10, 2),
            content: content(archive, number(listed, 42, 4), number(listed, 20, 4))?,
        });
        at += LISTED_LENGTH + length + number(listed, 30, 2) + number(listed, 32, 2);
    }
    Ok(files)
}

impl Packed<'_> {
    /// What is in it, at most so many bytes.
    pub fn unpack(&self, most: u64) -> io::Result<Vec<u8>> {
        let mut text = Vec::new();
        match self.method {
            PLAIN => self.content.take(most).read_to_end(&mut text)?,
            DEFLATED => DeflateDecoder::new(self.content)
                .take(most)
                .read_to_end(&mut text)?,
            _ => return Err(broken()),
        };
        Ok(text)
    }
}

/// The bytes of a file that begins here. Its name and more stand in front of them.
fn content(archive: &[u8], at: usize, length: usize) -> io::Result<&[u8]> {
    let file = part(archive, at, FILE_LENGTH)?;
    if !file.starts_with(FILE) {
        return Err(broken());
    }
    let before = FILE_LENGTH + number(file, 26, 2) + number(file, 28, 2);
    part(archive, at + before, length)
}

fn part(archive: &[u8], at: usize, length: usize) -> io::Result<&[u8]> {
    archive.get(at..at + length).ok_or_else(broken)
}

/// A number in `length` bytes, the lowest first.
fn number(bytes: &[u8], at: usize, length: usize) -> usize {
    let bytes = bytes.iter().skip(at).take(length).rev();
    bytes.fold(0, |number, byte| number << 8 | usize::from(*byte))
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the archive cannot be read")
}
