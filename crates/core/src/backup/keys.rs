// SPDX-License-Identifier: GPL-3.0-or-later
//! The one key of all backups, what is sealed with it, and the recovery key a person keeps.

use std::io::{Read, Write};

use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
/// What sealing adds at most: the nonce, the packing flag and the tag.
pub const SEAL_LEN: usize = NONCE_LEN + 1 + 16;

/// Crockford's: no I, L, O or U, which people take for 1, 0 and V.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 13 groups of 4.
const RECOVERY_LEN: usize = 52;

/// What a sealed thing is. It is part of what is checked when it is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Rows,
    List,
    Progress,
}

/// No `Debug`: it must not reach a log.
pub struct BackupKey {
    key: Zeroizing<[u8; KEY_LEN]>,
    cipher: XChaCha20Poly1305,
}

impl Default for BackupKey {
    fn default() -> Self {
        Self::new()
    }
}

impl BackupKey {
    pub fn new() -> Self {
        Self::from_bytes(&Zeroizing::new(<[u8; KEY_LEN]>::from(Key::generate()))[..])
            .expect("a key's length")
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let key: Zeroizing<[u8; KEY_LEN]> = Zeroizing::new(bytes.try_into().ok()?);
        let cipher = XChaCha20Poly1305::new(&Key::from(*key));
        Some(Self { key, cipher })
    }

    pub fn bytes(&self) -> &[u8] {
        self.key.as_slice()
    }

    /// Tells keys apart in plain text without giving anything away about them.
    pub fn id(&self) -> String {
        hex(&self.digest(b"wpshq backup key id")[..8])
    }

    fn digest(&self, what: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(what)
            .chain_update(self.key.as_slice())
            .finalize()
            .into()
    }

    /// nonce, then the packed bytes sealed together with what they are and are called.
    pub fn seal(&self, kind: Kind, name: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut packed = DeflateEncoder::new(vec![1], Compression::default());
        packed.write_all(plain).expect("a Vec takes everything");
        let mut msg = packed.finish().expect("a Vec takes everything");
        if msg.len() > plain.len() {
            msg = [&[0], plain].concat();
        }
        let nonce = XNonce::generate();
        let aad = &aad(kind, name);
        let sealed = self
            .cipher
            .encrypt(&nonce, Payload { msg: &msg, aad })
            .expect("encrypting into a Vec cannot fail");
        [nonce.as_slice(), &sealed].concat()
    }

    /// `None` when a byte differs, it is something else, or it would unpack to more than `most`.
    pub fn open(&self, kind: Kind, name: &[u8], sealed: &[u8], most: usize) -> Option<Vec<u8>> {
        let (nonce, msg) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = XNonce::try_from(nonce).ok()?;
        let aad = &aad(kind, name);
        let msg = self.cipher.decrypt(&nonce, Payload { msg, aad }).ok()?;
        let (packed, msg) = msg.split_first()?;
        let mut plain = Vec::new();
        if *packed == 1 {
            let mut unpack = DeflateDecoder::new(msg).take(most as u64 + 1);
            unpack.read_to_end(&mut plain).ok()?;
        } else {
            plain.extend_from_slice(msg);
        }
        (plain.len() <= most).then_some(plain)
    }

    /// The key as a person writes it down: "7K2M-…", 256 bits and 4 to catch slips.
    pub fn recovery(&self) -> Zeroizing<String> {
        let mut bits = Zeroizing::new([0u8; KEY_LEN + 1]);
        bits[..KEY_LEN].copy_from_slice(self.bytes());
        bits[KEY_LEN] = self.digest(b"wpshq recovery key")[0] & 0xf0;
        let mut text = Zeroizing::new(String::with_capacity(RECOVERY_LEN + 12));
        for i in 0..RECOVERY_LEN {
            if i > 0 && i % 4 == 0 {
                text.push('-');
            }
            let letter = (0..5).fold(0, |n, b| {
                let at = i * 5 + b;
                n << 1 | (bits[at / 8] >> (7 - at % 8) & 1)
            });
            text.push(LETTERS[letter as usize] as char);
        }
        text
    }

    pub fn from_recovery(text: &str) -> Result<Self, &'static str> {
        let mut bits = Zeroizing::new([0u8; KEY_LEN + 1]);
        let mut n = 0;
        for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let letter = LETTERS.iter().position(|l| *l as char == c);
            let letter = letter.ok_or("A recovery key has only letters and digits, and no U.")?;
            if n == RECOVERY_LEN {
                return Err("That is longer than a recovery key: 13 groups of 4.");
            }
            for b in 0..5 {
                let at = n * 5 + b;
                bits[at / 8] |= (letter as u8 >> (4 - b) & 1) << (7 - at % 8);
            }
            n += 1;
        }
        if n < RECOVERY_LEN {
            return Err("That is shorter than a recovery key: 13 groups of 4.");
        }
        let key = Self::from_bytes(&bits[..KEY_LEN]).expect("a key's length");
        if key.digest(b"wpshq recovery key")[0] & 0xf0 != bits[KEY_LEN] {
            return Err("A letter or digit isn't right. Compare it with what you saved.");
        }
        Ok(key)
    }
}

fn aad(kind: Kind, name: &[u8]) -> Vec<u8> {
    let kind: &[u8] = match kind {
        Kind::File => b"file",
        Kind::Rows => b"rows",
        Kind::List => b"list",
        Kind::Progress => b"progress",
    };
    [b"wpshq-backup-1\0", kind, b"\0", name].concat()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_thing_opens_only_whole_as_itself_and_with_its_key() {
        let key = BackupKey::new();
        let plain = b"<?php define( 'DB_PASSWORD', 'not a real one' );".repeat(9);
        let sealed = key.seal(Kind::File, b"name", &plain);
        assert_eq!(
            key.open(Kind::File, b"name", &sealed, plain.len()),
            Some(plain.clone())
        );
        assert!(!sealed.windows(11).any(|w| w == b"DB_PASSWORD"));
        // The same thing is never the same bytes twice.
        assert_ne!(sealed, key.seal(Kind::File, b"name", &plain));
        for i in 0..sealed.len() {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert_eq!(
                key.open(Kind::File, b"name", &bad, plain.len()),
                None,
                "byte {i} changed"
            );
            assert_eq!(
                key.open(Kind::File, b"name", &sealed[..i], plain.len()),
                None,
                "cut at {i}"
            );
        }
        assert_eq!(key.open(Kind::Rows, b"name", &sealed, plain.len()), None);
        assert_eq!(key.open(Kind::File, b"other", &sealed, plain.len()), None);
        let other = BackupKey::new();
        assert_ne!(other.id(), key.id());
        assert_eq!(other.open(Kind::File, b"name", &sealed, plain.len()), None);
    }

    #[test]
    fn unpacking_stops_at_the_promised_size() {
        let key = BackupKey::new();
        let sealed = key.seal(Kind::File, b"n", &vec![0; 9_000_000]);
        assert!(sealed.len() < 50_000, "it is packed: {}", sealed.len());
        assert_eq!(key.open(Kind::File, b"n", &sealed, 8_999_999), None);
        assert!(key.open(Kind::File, b"n", &sealed, 9_000_000).is_some());
        // What doesn't pack stays as it is, and nothing at all is fine too.
        for plain in [key.bytes().to_vec(), Vec::new()] {
            let sealed = key.seal(Kind::File, b"n", &plain);
            assert_eq!(key.open(Kind::File, b"n", &sealed, 32), Some(plain));
        }
    }

    #[test]
    fn the_recovery_key_is_the_key_and_forgives_how_it_is_typed() {
        for _ in 0..50 {
            let key = BackupKey::new();
            let text = key.recovery();
            let groups: Vec<&str> = text.split('-').collect();
            assert_eq!(groups.len(), 13, "{groups:?}");
            assert!(groups.iter().all(|g| {
                g.len() == 4
                    && g.bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            }));
            let same = |t: &str| BackupKey::from_recovery(t).unwrap().bytes() == key.bytes();
            assert!(same(&text));
            assert!(same(&format!(
                " {}\n",
                text.to_lowercase().replace('-', " ")
            )));
            assert!(same(&text.replace('0', "O").replace('1', "l")));
            assert!(BackupKey::from_recovery(&text[..text.len() - 1]).is_err());
            assert!(BackupKey::from_recovery(&text.replacen(groups[3], "U!U!", 1)).is_err());
        }
        // Four spare bits: they catch most slips. The rest shows when a backup doesn't open with it.
        let key = BackupKey::new();
        let text = key.recovery();
        let mut caught = 0;
        for at in (0..text.len()).filter(|i| i % 5 != 4) {
            let mut t = text.as_bytes().to_vec();
            t[at] = if t[at] == b'7' { b'8' } else { b'7' };
            match BackupKey::from_recovery(std::str::from_utf8(&t).unwrap()) {
                Err(_) => caught += 1,
                Ok(k) => assert_ne!(k.id(), key.id()),
            }
        }
        assert!(caught > 30, "{caught} of 52");
    }
}
