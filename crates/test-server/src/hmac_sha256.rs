//! HMAC-SHA256 (RFC 2104).

use sha2::{Digest, Sha256};

/// The block length of SHA-256, in bytes.
const BLOCK_LENGTH: usize = 64;
const INNER_PAD: u8 = 0x36;
const OUTER_PAD: u8 = 0x5c;

/// The authentication code of `message` under `key`.
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0_u8; BLOCK_LENGTH];
    let digested_key: [u8; 32];
    let short_key = if key.len() > BLOCK_LENGTH {
        digested_key = Sha256::digest(key).into();

        &digested_key[..]
    } else {
        key
    };

    for (slot, byte) in block.iter_mut().zip(short_key) {
        *slot = *byte;
    }

    let inner = Sha256::new()
        .chain_update(block.map(|byte| byte ^ INNER_PAD))
        .chain_update(message)
        .finalize();

    Sha256::new()
        .chain_update(block.map(|byte| byte ^ OUTER_PAD))
        .chain_update(inner)
        .finalize()
        .into()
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
            assert_eq!(hex(&hmac_sha256(key, message)), expected);
        }
    }
}
