//! Only the global record can span blocks. Keep the original
//! one-stream layout byte-for-byte when it fits. Format 2 stores the same
//! JSON and checksum, split into consecutive 16 MiB DEFLATE streams. Each
//! has a little-endian u32 compressed length. Only the last page can be short.
//! Neither the per-block budget nor the file size limit depends on population.
use super::{
    BINARY_FORMAT_VERSION, Cursor, MAX_BINARY_SAVE_BYTES, MAX_BLOCK_UNCOMPRESSED_BYTES as PAGE,
    SaveError, decompress_deflate,
};
use flate2::{Compression, write::DeflateEncoder};
use std::io::{self, Write};

pub(super) const PAGED: u32 = 2;

pub(super) struct Record {
    pub format: u32,
    pub raw_len: usize,
    pub checksum: [u8; 32],
    pub bytes: Vec<u8>,
}

// Release the transient JSON one page at a time. Histories can dominate a
// mature world's working set even though their compressed footprint is small.
#[derive(Default)]
struct Writer {
    raw_len: usize,
    checksum: blake3::Hasher,
    page: Vec<u8>,
    bytes: Vec<u8>,
}

impl Writer {
    fn emit(&mut self, framed: bool) -> io::Result<()> {
        self.checksum.update(&self.page);
        let start = self.bytes.len();
        if framed {
            self.bytes.extend_from_slice(&[0; 4]);
        }
        let mut encoder = DeflateEncoder::new(&mut self.bytes, Compression::fast());
        encoder.write_all(&self.page)?;
        encoder.finish()?;
        if framed {
            let size = (self.bytes.len() - start - 4) as u32;
            self.bytes[start..start + 4].copy_from_slice(&size.to_le_bytes());
        }
        self.page.clear();
        Ok(())
    }
}

impl Write for Writer {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len();
        if n > MAX_BINARY_SAVE_BYTES - self.raw_len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "global state exceeds the load limit",
            ));
        }
        self.raw_len += n;
        while !bytes.is_empty() {
            if self.page.len() == PAGE {
                self.emit(true)?;
            }
            let (head, tail) = bytes.split_at(bytes.len().min(PAGE - self.page.len()));
            self.page.extend_from_slice(head);
            bytes = tail;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn encode(value: &impl serde::Serialize) -> Result<Record, SaveError> {
    let mut out = Writer::default();
    serde_json::to_writer(&mut out, value).map_err(|error| {
        if error.is_io() {
            SaveError::Binary(format!("global write failed: {error}"))
        } else {
            error.into()
        }
    })?;
    let paged = out.raw_len > PAGE;
    out.emit(paged)
        .map_err(|e| SaveError::Binary(format!("global compression failed: {e}")))?;
    Ok(Record {
        format: if paged { PAGED } else { BINARY_FORMAT_VERSION },
        raw_len: out.raw_len,
        checksum: *out.checksum.finalize().as_bytes(),
        bytes: out.bytes,
    })
}

pub(super) fn decode(format: u32, bytes: &[u8], raw_len: usize) -> Result<Vec<u8>, SaveError> {
    if format == BINARY_FORMAT_VERSION {
        return decompress_deflate(bytes, raw_len);
    }
    if format != PAGED || raw_len <= PAGE || raw_len > MAX_BINARY_SAVE_BYTES {
        return Err(SaveError::Binary("invalid paged global length".into()));
    }
    // Check each stream ends exactly where declared. An extra output
    // byte distinguishes an overlong stream from a full last page.
    let mut parts = Cursor::new(bytes);
    let mut raw = Vec::with_capacity(raw_len + 1);
    while raw.len() < raw_len {
        let length = parts.read_u32()? as usize;
        let block = parts.take(length)?;
        let size = (raw_len - raw.len()).min(PAGE);
        let start = raw.len();
        raw.resize(start + size + 1, 0);
        let mut decoder = flate2::Decompress::new(false);
        let status = decoder
            .decompress(block, &mut raw[start..], flate2::FlushDecompress::Finish)
            .map_err(|e| SaveError::Binary(format!("global page decode failed: {e}")))?;
        if status != flate2::Status::StreamEnd
            || decoder.total_in() != length as u64
            || decoder.total_out() != size as u64
        {
            return Err(SaveError::Binary("invalid global page framing".into()));
        }
        raw.truncate(start + size);
    }
    if parts.pos != bytes.len() {
        return Err(SaveError::Binary("trailing global page data".into()));
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_record_crossing_the_boundary_needs_frames() {
        // With JSON quotes this exactly fills the first page.
        let mut value = "x".repeat(PAGE - 2);
        let single = encode(&value).expect("one page");
        assert_eq!(single.format, BINARY_FORMAT_VERSION);
        let raw = serde_json::to_vec(&value).expect("original JSON");
        assert_eq!(raw.len(), PAGE);
        let mut legacy = DeflateEncoder::new(Vec::new(), Compression::fast());
        legacy.write_all(&raw).expect("original encoder");
        assert_eq!(legacy.finish().expect("one stream"), single.bytes);
        assert_eq!(single.checksum, *blake3::hash(&raw).as_bytes());

        // A multibyte character may straddle the page break.
        value.push('棉');
        let record = encode(&value).expect("two pages");
        assert_eq!(record.format, PAGED);
        let expected = serde_json::to_vec(&value).expect("complete JSON");
        let actual = decode(record.format, &record.bytes, record.raw_len).expect("join");
        assert_eq!(actual, expected);
        assert_eq!(record.checksum, *blake3::hash(&actual).as_bytes());

        let mut bytes = record.bytes;
        let len = record.raw_len;
        assert!(decode(PAGED, &bytes, len - 1).is_err());
        assert!(decode(PAGED, &bytes, len + 1).is_err());
        assert!(decode(PAGED, &bytes[..bytes.len() - 1], len).is_err());
        bytes.push(0);
        assert!(decode(PAGED, &bytes, len).is_err());
        let end = u32::from_le_bytes(bytes[..4].try_into().expect("length"));
        bytes[..4].copy_from_slice(&(end + 1).to_le_bytes());
        assert!(decode(PAGED, &bytes, len).is_err());
    }

    #[test]
    fn reject_bad_declarations_before_allocating_or_inflating() {
        for size in [0, PAGE, MAX_BINARY_SAVE_BYTES + 1, usize::MAX] {
            assert!(decode(PAGED, &[], size).is_err());
        }
        assert!(decode(BINARY_FORMAT_VERSION, &[], PAGE + 1).is_err());
        assert!(decode(PAGED, &u32::MAX.to_le_bytes(), PAGE + 1).is_err());
        let mut writer = Writer {
            raw_len: MAX_BINARY_SAVE_BYTES - 1,
            ..Default::default()
        };
        assert!(writer.write_all(b"xx").is_err());
        assert!(writer.bytes.is_empty());
        assert!(writer.page.is_empty());
    }
}
