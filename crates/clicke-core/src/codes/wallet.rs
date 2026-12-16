//! Wallet secrets in codes: private keys (WIF, extended, hex, Nostr) and recovery phrases.

/// Prefixes of extended private keys (BIP 32, 49, 84; main and test networks).
const EXTENDED_PRIVATE_KEY_PREFIXES: [&str; 8] = ["xprv", "yprv", "zprv", "Yprv", "Zprv", "tprv", "uprv", "vprv"];

/// A Bitcoin private key (WIF, checksum verified), an extended private key, a 64-digit hex key
/// (Ethereum and others) or a Nostr secret key (`nsec1…`).
pub fn is_wallet_key(text: &str) -> bool {
    let hex = text.strip_prefix("0x").unwrap_or(text);
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    if text.to_lowercase().starts_with("nsec1") && text.chars().count() == 63 {
        return true;
    }
    let Some(payload) = base58_check_payload(text) else { return false };
    if EXTENDED_PRIVATE_KEY_PREFIXES.iter().any(|p| text.starts_with(p)) {
        return payload.len() == 78;
    }
    // Wallet Import Format: version 0x80 (main network) or 0xEF (test network), 32-byte key,
    // plus 0x01 for a compressed public key.
    match payload.first() {
        Some(0x80 | 0xEF) => payload.len() == 33 || (payload.len() == 34 && payload.last() == Some(&0x01)),
        _ => false,
    }
}

/// 12, 15, 18, 21 or 24 words of 3 to 8 lowercase letters (the BIP 39 word lists): a wallet
/// recovery phrase. Sentences almost always have a shorter word or punctuation.
pub fn is_recovery_phrase(words: &[&str]) -> bool {
    if ![12, 15, 18, 21, 24].contains(&words.len()) {
        return false;
    }
    words.iter().all(|word| {
        let count = word.chars().count();
        (3..=8).contains(&count) && word.chars().all(|c| c.is_alphabetic() && c.is_lowercase())
    })
}

const BASE58_DIGITS: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// The payload of a Base58Check string (its last 4 bytes are a double SHA-256 checksum), or
/// `None` if it isn't one.
pub fn base58_check_payload(text: &str) -> Option<Vec<u8>> {
    if !(26..=120).contains(&text.chars().count()) {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::new();
    for c in text.chars() {
        let mut carry = BASE58_DIGITS.find(c)? as u32;
        for byte in bytes.iter_mut().rev() {
            let value = u32::from(*byte) * 58 + carry;
            *byte = (value & 0xFF) as u8;
            carry = value >> 8;
        }
        while carry > 0 {
            bytes.insert(0, (carry & 0xFF) as u8);
            carry >>= 8;
        }
    }
    let zeros = text.chars().take_while(|&c| c == '1').count();
    bytes.splice(0..0, std::iter::repeat_n(0u8, zeros));
    if bytes.len() <= 4 {
        return None;
    }
    let (payload, checksum) = bytes.split_at(bytes.len() - 4);
    let hash = sha256(&sha256(payload));
    (hash[..4] == *checksum).then(|| payload.to_vec())
}

/// SHA-256 (FIPS 180-4), for Base58Check checksums.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
        0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
        0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
        0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut message = data.to_vec();
    let bit_length = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(value);
        }
    }
    let mut out = [0u8; 32];
    for (chunk, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *chunk = value.to_be_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

    #[test]
    fn sha256_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = vec![b'a'; 1000];
        assert_eq!(hex(&sha256(&long)), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn base58_check() {
        // A public address decodes (version 0) but isn't a key.
        let address = base58_check_payload("1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2").unwrap();
        assert_eq!(address.first(), Some(&0));
        assert_eq!(address.len(), 21);
        assert!(base58_check_payload("1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN3").is_none());
        assert!(base58_check_payload("0OIl").is_none());
    }

    #[test]
    fn recovery_phrases() {
        let words: Vec<&str> = "abandon ability able about above absent absorb abstract absurd abuse access accident".split(' ').collect();
        assert!(is_recovery_phrase(&words));
        assert!(!is_recovery_phrase(&words[..11]));
        let sentence: Vec<&str> = "the meeting is moved to room four on the second floor today".split(' ').collect();
        assert!(!is_recovery_phrase(&sentence));
    }
}
