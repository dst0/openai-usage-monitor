use super::ZstdFrameHeader;
use std::io::{self, Cursor, Read};

const MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

fn frame(after_magic: &[u8]) -> Vec<u8> {
    [&MAGIC[..], after_magic].concat()
}

#[test]
fn reads_the_header_codex_writes() {
    // First bytes of a rollout compressed by Codex 0.173: single segment,
    // four-byte content size, no dictionary, no checksum.
    let header = [
        0x28, 0xB5, 0x2F, 0xFD, 0xA0, 0x06, 0x83, 0x16, 0x00, 0x74, 0x87,
    ];
    assert_eq!(ZstdFrameHeader::content_size(&header), Some(1_475_334));
}

#[test]
fn every_content_size_width_is_decoded() {
    // One byte: only a single-segment frame stores it.
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x20, 0x05])),
        Some(5)
    );
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x20, 0x00])),
        Some(0)
    );
    // Two bytes are stored minus 256.
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x60, 0x00, 0x01])),
        Some(512)
    );
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x60, 0xFF, 0xFF])),
        Some(65_791)
    );
    // Four and eight bytes are little-endian.
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0xA0, 0x78, 0x56, 0x34, 0x12])),
        Some(0x1234_5678)
    );
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0xE0, 1, 2, 3, 4, 5, 6, 7, 8])),
        Some(0x0807_0605_0403_0201)
    );
}

#[test]
fn window_descriptor_and_dictionary_id_are_skipped() {
    // No single-segment flag: one window descriptor byte precedes the size.
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x40, 0x58, 0x00, 0x01])),
        Some(512)
    );
    // Dictionary IDs of one, two and four bytes.
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x21, 0xAA, 0x07])),
        Some(7)
    );
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x22, 0xAA, 0xBB, 0x07])),
        Some(7)
    );
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0x23, 0xAA, 0xBB, 0xCC, 0xDD, 0x07])),
        Some(7)
    );
    // The longest header: window descriptor, four-byte dictionary ID and an
    // eight-byte size. The checksum flag does not move anything.
    let longest = frame(&[0xC7, 0x58, 0xAA, 0xBB, 0xCC, 0xDD, 9, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(longest.len(), 18);
    assert_eq!(ZstdFrameHeader::content_size(&longest), Some(9));
}

#[test]
fn a_frame_without_a_recorded_size_has_none() {
    // A streamed frame: window descriptor, no content size, with and
    // without a checksum.
    assert_eq!(ZstdFrameHeader::content_size(&frame(&[0x00, 0x58])), None);
    assert_eq!(ZstdFrameHeader::content_size(&frame(&[0x04, 0x58])), None);
}

#[test]
fn truncated_headers_have_no_size() {
    let whole = frame(&[0xE3, 0xAA, 0xBB, 0xCC, 0xDD, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert!(ZstdFrameHeader::content_size(&whole).is_some());
    for len in 0..whole.len() {
        assert_eq!(
            ZstdFrameHeader::content_size(&whole[..len]),
            None,
            "{len} of {} bytes",
            whole.len()
        );
    }
}

#[test]
fn bytes_that_are_not_a_zstd_frame_have_no_size() {
    let cases: [&[u8]; 5] = [
        b"",
        b"{\"type\":\"session_meta\"}\n",
        // A skippable frame.
        &[0x50, 0x2A, 0x4D, 0x18, 0x04, 0, 0, 0, 1, 2, 3, 4],
        // The magic in big-endian order.
        &[0xFD, 0x2F, 0xB5, 0x28, 0x20, 0x05],
        // gzip.
        &[0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00],
    ];
    for bytes in cases {
        assert_eq!(ZstdFrameHeader::content_size(bytes), None, "{bytes:?}");
    }
}

#[test]
fn the_unused_bit_and_the_checksum_flag_do_not_move_the_size() {
    // Bit 4 is unused and bit 2 only announces a trailing checksum.
    for descriptor in [0x30, 0x24, 0x34] {
        assert_eq!(
            ZstdFrameHeader::content_size(&frame(&[descriptor, 0x05])),
            Some(5),
            "{descriptor:#x}"
        );
    }
}

#[test]
fn the_reserved_bit_is_refused_instead_of_guessed() {
    assert_eq!(ZstdFrameHeader::content_size(&frame(&[0x28, 0x05])), None);
    assert_eq!(
        ZstdFrameHeader::content_size(&frame(&[0xA8, 1, 0, 0, 0])),
        None
    );
}

/// Yields one byte per call, with an interrupted read before each.
struct Trickle<'a> {
    bytes: &'a [u8],
    interrupt_next: bool,
}

impl Read for Trickle<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.interrupt_next = !self.interrupt_next;
        if !self.interrupt_next {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let Some((first, rest)) = self.bytes.split_first() else {
            return Ok(0);
        };
        buffer[0] = *first;
        self.bytes = rest;
        Ok(1)
    }
}

#[test]
fn reading_survives_short_and_interrupted_reads_and_stops_at_the_header() {
    let mut file = frame(&[0xA0, 0x06, 0x83, 0x16, 0x00]);
    file.extend_from_slice(&[0xEE; 64]);
    let mut trickle = Trickle {
        bytes: &file,
        interrupt_next: true,
    };
    assert_eq!(
        ZstdFrameHeader::read_content_size(&mut trickle).unwrap(),
        Some(1_475_334)
    );
    assert_eq!(trickle.bytes.len(), file.len() - 18, "read past the header");

    assert_eq!(
        ZstdFrameHeader::read_content_size(&mut Cursor::new(b"")).unwrap(),
        None
    );
    assert_eq!(
        ZstdFrameHeader::read_content_size(&mut Cursor::new(&file[..6])).unwrap(),
        None
    );
}

struct Failing;

impl Read for Failing {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}

#[test]
fn a_read_failure_is_an_error_not_a_missing_size() {
    let error = ZstdFrameHeader::read_content_size(&mut Failing).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}
