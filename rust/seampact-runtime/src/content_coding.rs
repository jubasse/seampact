//! The compression of a request body, undone within the route's limit.

use std::borrow::Cow;
use std::io::Read;

use flate2::bufread::GzDecoder;
use flate2::{Decompress, FlushDecompress, Status};

/// The most gzip members of one body. Each costs a new decoder, and twenty bytes are enough to send one.
///
/// The tools that write several put 64 KiB of the body in each.
const MAX_GZIP_MEMBERS: usize = 1024;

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
    /// Corrupt or cut short, followed by other bytes, or in too many gzip members.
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
    ) -> Result<Cow<'_, [u8]>, DecodeCodingError> {
        if encoded.len() > limit_bytes {
            return Err(DecodeCodingError::TooLarge);
        }

        match self {
            Self::Identity => Ok(Cow::Borrowed(encoded)),
            Self::Gzip => gunzip(encoded, limit_bytes).map(Cow::Owned),
            Self::Deflate => inflate(encoded, limit_bytes).map(Cow::Owned),
        }
    }
}

fn gunzip(encoded: &[u8], limit_bytes: usize) -> Result<Vec<u8>, DecodeCodingError> {
    let one_past_limit = u64::try_from(limit_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut decoded = Vec::new();
    let mut remaining = encoded;

    for _ in 0..MAX_GZIP_MEMBERS {
        let mut member = GzDecoder::new(remaining).take(one_past_limit);
        member
            .read_to_end(&mut decoded)
            .map_err(|_| DecodeCodingError::Corrupt)?;

        if decoded.len() > limit_bytes {
            return Err(DecodeCodingError::TooLarge);
        }

        remaining = member.into_inner().into_inner();

        if remaining.is_empty() {
            return Ok(decoded);
        }
    }

    Err(DecodeCodingError::Corrupt)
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
    use proptest::sample::Index;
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
            assert_eq!(
                coding.decode(&encoded, LIMIT_BYTES),
                Ok(Cow::Borrowed(body.as_slice()))
            );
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
            Ok(Cow::Borrowed(b"one two".as_slice()))
        );
    }

    #[test]
    fn gzip_members_are_read_to_their_limit_and_refused_past_it() {
        for member in [gzipped(b""), gzipped(b"a")] {
            let most = member.repeat(MAX_GZIP_MEMBERS);
            let too_many = member.repeat(MAX_GZIP_MEMBERS + 1);

            assert!(ContentCoding::Gzip.decode(&most, LIMIT_BYTES).is_ok());
            assert_eq!(
                ContentCoding::Gzip.decode(&too_many, LIMIT_BYTES),
                Err(DecodeCodingError::Corrupt)
            );
        }
    }

    #[test]
    fn the_limit_counts_every_gzip_member() {
        let member = gzipped(&vec![b'a'; LIMIT_BYTES / 2]);
        let within = member.repeat(2);
        let over = [within.clone(), gzipped(b"a")].concat();

        assert!(ContentCoding::Gzip.decode(&within, LIMIT_BYTES).is_ok());
        assert_eq!(
            ContentCoding::Gzip.decode(&over, LIMIT_BYTES),
            Err(DecodeCodingError::TooLarge)
        );
    }

    #[test]
    fn an_uncompressed_body_is_not_copied() {
        let decoded = ContentCoding::Identity.decode(b"{}", LIMIT_BYTES);

        assert!(matches!(decoded, Ok(Cow::Borrowed(b"{}"))));
    }

    proptest! {
        #[test]
        fn a_compressed_body_reads_back(body in vec(any::<u8>(), 0..30_000)) {
            for (coding, encoded) in compressed(&body) {
                prop_assert_eq!(
                    coding.decode(&encoded, LIMIT_BYTES),
                    Ok(Cow::Borrowed(body.as_slice()))
                );
            }
        }

        #[test]
        fn a_changed_byte_is_refused_or_changes_nothing(
            body in vec(any::<u8>(), 0..64),
            position in any::<Index>(),
            byte in any::<u8>(),
        ) {
            for (coding, mut encoded) in compressed(&body) {
                *position.get_mut(&mut encoded) = byte;

                // A gzip header holds bytes no decoder reads, such as a date.
                if let Ok(decoded) = coding.decode(&encoded, LIMIT_BYTES) {
                    prop_assert_eq!(decoded, body.as_slice(), "{:?}", coding);
                }
            }
        }
    }
}
