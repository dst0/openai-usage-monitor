use std::io::{self, Read};

/// Reads the decoded size a zstd frame records in its header, without
/// decoding the frame (RFC 8878, section 3.1.1.1).
///
/// Codex writes each compressed rollout as one frame whose header carries the
/// original length, so a storage report needs only the first bytes of a file.
pub struct ZstdFrameHeader;

/// `0xFD2FB528`, little-endian.
const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// Magic, descriptor, window descriptor, dictionary ID and content size.
const MAX_HEADER_BYTES: usize = 4 + 1 + 1 + 4 + 8;
const SINGLE_SEGMENT: u8 = 0b0010_0000;
const RESERVED: u8 = 0b0000_1000;
const DICTIONARY_ID_FLAG: u8 = 0b0000_0011;
const DICTIONARY_ID_BYTES: [usize; 4] = [0, 1, 2, 4];
/// A two-byte content size is stored minus this offset.
const TWO_BYTE_SIZE_OFFSET: u64 = 256;

impl ZstdFrameHeader {
    /// The decoded size recorded at the start of `header`, or `None` when the
    /// bytes are not a zstd frame, are cut short, set the reserved bit, or
    /// record no size.
    pub fn content_size(header: &[u8]) -> Option<u64> {
        let rest = header.strip_prefix(&MAGIC)?;
        let (&descriptor, rest) = rest.split_first()?;
        if descriptor & RESERVED != 0 {
            return None;
        }
        let single_segment = descriptor & SINGLE_SEGMENT != 0;
        let size_bytes = match descriptor >> 6 {
            0 if single_segment => 1,
            0 => return None,
            1 => 2,
            2 => 4,
            _ => 8,
        };
        // A single-segment frame has no window descriptor byte.
        let skipped = usize::from(!single_segment)
            + DICTIONARY_ID_BYTES[usize::from(descriptor & DICTIONARY_ID_FLAG)];
        let field = rest.get(skipped..skipped + size_bytes)?;
        let mut little_endian = [0_u8; 8];
        little_endian[..size_bytes].copy_from_slice(field);
        let recorded = u64::from_le_bytes(little_endian);
        if size_bytes == 2 {
            Some(recorded + TWO_BYTE_SIZE_OFFSET)
        } else {
            Some(recorded)
        }
    }

    /// Reads at most one frame header from `input` and returns its recorded
    /// decoded size.
    pub fn read_content_size(input: &mut impl Read) -> io::Result<Option<u64>> {
        let mut header = [0_u8; MAX_HEADER_BYTES];
        let mut filled = 0;
        while filled < header.len() {
            match input.read(&mut header[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => return Err(err),
            }
        }
        Ok(Self::content_size(&header[..filled]))
    }
}

#[cfg(test)]
#[path = "zstd_frame_header.test.rs"]
mod tests;
