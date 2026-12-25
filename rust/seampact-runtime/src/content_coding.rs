//! The compression of a request body, undone within the route's limit.

use std::io::Read;

use flate2::read::MultiGzDecoder;
use flate2::{Decompress, FlushDecompress, Status};

/// How much room each step of the zlib decoder gets.
const INFLATE_STEP_BYTES: usize = 8 * 1024;

/// A `Content-Encoding` the boundary reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContentCoding {
    /// Sent as is.
    Identity,
    /// One or more gzip members.
    Gzip,
    /// A zlib stream, what HTTP names `deflate`.
    Deflate,
}

/// Why a body could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodeCodingError {
    /// The decoded body is over the limit.
    TooLarge,
    /// Corrupt or cut short, or followed by other bytes.
    Corrupt,
}

impl ContentCoding {
    /// The coding a header value names, whatever its case; none for one the boundary does not read.
    pub(crate) fn from_header(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "identity" => Some(Self::Identity),
            "gzip" => Some(Self::Gzip),
            "deflate" => Some(Self::Deflate),
            _ => None,
        }
    }

    /// The decoded bytes. It stops decoding at the limit, so a small body cannot fill the memory.
    pub(crate) fn decode(
        self,
        encoded: &[u8],
        limit_bytes: usize,
    ) -> Result<Vec<u8>, DecodeCodingError> {
        if encoded.len() > limit_bytes {
            return Err(DecodeCodingError::TooLarge);
        }

        match self {
            Self::Identity => Ok(encoded.to_vec()),
            Self::Gzip => gunzip(encoded, limit_bytes),
            Self::Deflate => inflate(encoded, limit_bytes),
        }
    }
}

fn gunzip(encoded: &[u8], limit_bytes: usize) -> Result<Vec<u8>, DecodeCodingError> {
    let one_past_limit = u64::try_from(limit_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut decoded = Vec::new();

    MultiGzDecoder::new(encoded)
        .take(one_past_limit)
        .read_to_end(&mut decoded)
        .map_err(|_| DecodeCodingError::Corrupt)?;

    if decoded.len() > limit_bytes {
        return Err(DecodeCodingError::TooLarge);
    }

    Ok(decoded)
}

/// Drives the decoder by hand: `flate2::read::ZlibDecoder` gives a stream cut short as if it were whole.
fn inflate(encoded: &[u8], limit_bytes: usize) -> Result<Vec<u8>, DecodeCodingError> {
    let mut inflater = Decompress::new(true);
    let mut decoded = Vec::new();
    let mut remaining = encoded;

    loop {
        decoded.reserve(INFLATE_STEP_BYTES);

        let read_before = inflater.total_in();
        let decoded_before = decoded.len();
        let status = inflater
            .decompress_vec(remaining, &mut decoded, FlushDecompress::None)
            .map_err(|_| DecodeCodingError::Corrupt)?;

        let read_bytes = usize::try_from(inflater.total_in() - read_before).unwrap_or(usize::MAX);
        remaining = remaining.get(read_bytes..).unwrap_or_default();

        if decoded.len() > limit_bytes {
            return Err(DecodeCodingError::TooLarge);
        }

        if status == Status::StreamEnd {
            break;
        }

        // With room to write and nothing left to read, no progress means the stream was cut.
        if read_bytes == 0 && decoded.len() == decoded_before {
            return Err(DecodeCodingError::Corrupt);
        }
    }

    if !remaining.is_empty() {
        return Err(DecodeCodingError::Corrupt);
    }

    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::{GzEncoder, ZlibEncoder};
    use proptest::collection::vec;
    use proptest::prelude::*;
    use std::io::Write;

    const LIMIT_BYTES: usize = 100_000;

    fn gzipped(body: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(body).unwrap();

        encoder.finish().unwrap()
    }

    fn deflated(body: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(body).unwrap();

        encoder.finish().unwrap()
    }

    /// Each compressed coding with the same body in it.
    fn compressed(body: &[u8]) -> [(ContentCoding, Vec<u8>); 2] {
        [
            (ContentCoding::Gzip, gzipped(body)),
            (ContentCoding::Deflate, deflated(body)),
        ]
    }

    #[test]
    fn a_header_names_one_known_coding() {
        let cases = [
            ("identity", Some(ContentCoding::Identity)),
            (" GZip ", Some(ContentCoding::Gzip)),
            ("deflate", Some(ContentCoding::Deflate)),
            ("br", None),
            ("x-gzip", None),
            ("gzip, gzip", None),
            ("", None),
        ];

        for (value, expected) in cases {
            assert_eq!(ContentCoding::from_header(value), expected, "{value:?}");
        }
    }

    #[test]
    fn both_sizes_stay_within_the_limit() {
        let body = vec![b'a'; LIMIT_BYTES];
        let longer_body = vec![b'a'; LIMIT_BYTES + 1];

        for (coding, encoded) in compressed(&body) {
            assert_eq!(coding.decode(&encoded, LIMIT_BYTES), Ok(body.clone()));
        }

        for (coding, encoded) in compressed(&longer_body) {
            assert_eq!(
                coding.decode(&encoded, LIMIT_BYTES),
                Err(DecodeCodingError::TooLarge),
                "{coding:?}"
            );
        }

        for (coding, encoded) in compressed(b"a") {
            assert_eq!(
                coding.decode(&encoded, encoded.len() - 1),
                Err(DecodeCodingError::TooLarge),
                "{coding:?}"
            );
        }

        assert_eq!(
            ContentCoding::Identity.decode(&longer_body, LIMIT_BYTES),
            Err(DecodeCodingError::TooLarge)
        );
    }

    #[test]
    fn a_stream_cut_anywhere_or_followed_by_bytes_is_corrupt() {
        for (coding, encoded) in compressed(b"{\"title\":\"a title\"}") {
            for length in 1..encoded.len() {
                assert_eq!(
                    coding.decode(&encoded[..length], LIMIT_BYTES),
                    Err(DecodeCodingError::Corrupt),
                    "{coding:?} cut at {length}"
                );
            }

            let followed = [encoded.as_slice(), b"x"].concat();

            assert_eq!(
                coding.decode(&followed, LIMIT_BYTES),
                Err(DecodeCodingError::Corrupt),
                "{coding:?} followed"
            );
        }
    }

    #[test]
    fn gzip_reads_every_member() {
        let members = [gzipped(b"one "), gzipped(b"two")].concat();

        assert_eq!(
            ContentCoding::Gzip.decode(&members, LIMIT_BYTES),
            Ok(b"one two".to_vec())
        );
    }

    proptest! {
        #[test]
        fn a_compressed_body_reads_back(body in vec(any::<u8>(), 0..30_000)) {
            for (coding, encoded) in compressed(&body) {
                prop_assert_eq!(coding.decode(&encoded, LIMIT_BYTES), Ok(body.clone()));
            }
        }

        #[test]
        fn any_bytes_decode_or_are_refused(encoded in vec(any::<u8>(), 0..256)) {
            for coding in [ContentCoding::Gzip, ContentCoding::Deflate] {
                if let Ok(decoded) = coding.decode(&encoded, LIMIT_BYTES) {
                    prop_assert!(decoded.len() <= LIMIT_BYTES);
                }
            }
        }
    }
}
