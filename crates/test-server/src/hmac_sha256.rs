//! HMAC-SHA256 (RFC 2104).

use hmac::digest::InvalidLength;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// The authentication code of `message` under `key`, of any length.
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> Result<[u8; 32], InvalidLength> {
    let mut code = <Hmac<Sha256>>::new_from_slice(key)?;
    code.update(message);

    Ok(code.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").unwrap();

            text
        })
    }

    #[test]
    fn the_codes_match_the_rfc_4231_vectors() {
        let long_key = [0xaa_u8; 131];
        let cases: [(&[u8], &[u8], &str); 2] = [
            (
                b"Jefe",
                b"what do ya want for nothing?",
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
            (
                &long_key,
                b"Test Using Larger Than Block-Size Key - Hash Key First",
                "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
            ),
        ];

        for (key, message, expected) in cases {
            assert_eq!(hex(&hmac_sha256(key, message).unwrap()), expected);
        }
    }
}
