//! Reading a release: the signed `SHA256SUMS`, its version and the zip's name.
//!
//! Same rules as PhoeCord's own updater (`phoecord-installer/src/update.rs`): the owner signs
//! `SHA256SUMS` with minisign, the trusted comment is `phoecord <version>`, and the zip is
//! trusted only through its hash in that list.

use crate::{Failure, Result};
use semver::Version;
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;

/// PhoeCord's release key (`crates/phoecord-installer/update-key-2.pub` in `Nanda070/phoecord`).
pub const UPDATE_KEY_2: &str = include_str!("../update-key-2.pub");

/// Where the release files are, without the GitHub API (it is rate limited, these are not).
pub const LATEST: &str = "https://github.com/Nanda070/phoecord/releases/latest/download";
pub const RELEASES: &str = "https://github.com/Nanda070/phoecord/releases/download";
pub const SUMS: &str = "SHA256SUMS";
pub const SUMS_SIG: &str = "SHA256SUMS.minisig";

/// The trusted comment the owner signs `SHA256SUMS` of `version` with.
pub fn trusted_comment(version: &Version) -> String {
    format!("phoecord {version}")
}

/// The release tag of a version.
pub fn tag(version: &Version) -> String {
    format!("v{version}")
}

/// The zip of a release: `phoecord-v<version>-windows-x86_64.zip`.
pub fn zip_name(version: &Version) -> String {
    format!("phoecord-{}-windows-x86_64.zip", tag(version))
}

fn decode(sig: &[u8]) -> Result<minisign_verify::Signature> {
    let text =
        std::str::from_utf8(sig).map_err(|_| Failure::Refused("signature is not text".into()))?;
    minisign_verify::Signature::decode(text)
        .map_err(|e| Failure::Refused(format!("bad signature file: {e}")))
}

/// The version a signature file names in its trusted comment. Nothing is verified here: the
/// full check ([`verify_sums`]) comes before any file is used. Pre-releases are not offered.
pub fn version_of_signature(sig: &[u8]) -> Result<Version> {
    let sig = decode(sig)?;
    let comment = sig.trusted_comment().trim_end();
    comment
        .strip_prefix("phoecord ")
        .filter(|v| !v.contains('-'))
        .and_then(|v| Version::parse(v).ok())
        .ok_or_else(|| Failure::Refused(format!("unexpected release comment: {comment}")))
}

/// Checks the signature `sig` of `sums` with `key` (a `minisign.pub` text), and that its trusted
/// comment is [`trusted_comment`] of `version`. Only prehashed (current minisign) signatures count.
pub fn verify_sums(key: &str, sums: &[u8], sig: &[u8], version: &Version) -> Result<()> {
    let key = minisign_verify::PublicKey::decode(key)
        .map_err(|e| Failure::Refused(format!("bad public key: {e}")))?;
    let sig = decode(sig)?;
    key.verify(sums, &sig, false)
        .map_err(|_| Failure::Refused("bad signature of SHA256SUMS".into()))?;
    let comment = sig.trusted_comment().trim_end();
    if comment != trusted_comment(version) {
        return Err(Failure::Refused(format!(
            "SHA256SUMS is signed for another release: {comment}"
        )));
    }
    Ok(())
}

/// `name -> lower-case hex` from a `sha256sum` listing (`<hex>  <name>` or `<hex> *<name>`).
pub fn parse_sums(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (hash, name) = l.trim().split_once(char::is_whitespace)?;
            let name = name.trim_start().trim_start_matches('*');
            let ok = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
            (ok && !name.is_empty()).then(|| (name.to_string(), hash.to_ascii_lowercase()))
        })
        .collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The zip of `version` in a parsed list and its hash.
pub fn zip_entry(sums: &BTreeMap<String, String>, version: &Version) -> Result<(String, String)> {
    let name = zip_name(version);
    sums.get(&name)
        .map(|h| (name.clone(), h.clone()))
        .ok_or_else(|| Failure::Refused(format!("{name} is not listed in SHA256SUMS")))
}

/// `true` when `latest` is newer than what is installed (`None`: nothing, or unreadable).
pub fn is_newer(installed: Option<&Version>, latest: &Version) -> bool {
    installed.is_none_or(|v| latest > v)
}

#[cfg(test)]
pub(crate) mod testkey {
    //! A minisign key made the way `minisign -G` makes one, from a fixed seed.
    use base64::Engine as _;
    use blake2::Digest as _;
    use ed25519_dalek::Signer as _;

    pub struct TestKey {
        sk: ed25519_dalek::SigningKey,
        id: [u8; 8],
    }

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    impl TestKey {
        pub fn new(seed: u8) -> TestKey {
            TestKey {
                sk: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]),
                id: [seed; 8],
            }
        }

        /// `minisign.pub`.
        pub fn public(&self) -> String {
            let mut bin = b"Ed".to_vec();
            bin.extend_from_slice(&self.id);
            bin.extend_from_slice(self.sk.verifying_key().as_bytes());
            format!("untrusted comment: minisign public key\n{}\n", b64(&bin))
        }

        /// `minisign -S -m <file> -t <comment>`: a prehashed signature (BLAKE2b-512 of the file).
        pub fn sign(&self, data: &[u8], comment: &str) -> Vec<u8> {
            let hash = blake2::Blake2b512::digest(data);
            let sig = self.sk.sign(&hash).to_bytes();
            let mut bin = b"ED".to_vec();
            bin.extend_from_slice(&self.id);
            bin.extend_from_slice(&sig);
            let mut global = sig.to_vec();
            global.extend_from_slice(comment.as_bytes());
            let global = self.sk.sign(&global).to_bytes();
            format!(
                "untrusted comment: signature from minisign secret key\n{}\ntrusted comment: {comment}\n{}\n",
                b64(&bin),
                b64(&global)
            )
            .into_bytes()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testkey::TestKey;
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn the_compiled_key_is_a_minisign_key() {
        let mut lines = UPDATE_KEY_2.lines();
        assert!(lines.next().unwrap().starts_with("untrusted comment:"));
        minisign_verify::PublicKey::decode(UPDATE_KEY_2).expect("update-key-2.pub is a key");
    }

    /// PhoeCord 1.4.4 as published: its signature file has CRLF line ends.
    #[test]
    fn a_published_release_passes_with_the_compiled_key() {
        let sums = include_bytes!("../tests/v1.4.4/SHA256SUMS");
        let sig = include_bytes!("../tests/v1.4.4/SHA256SUMS.minisig");
        assert!(sig.contains(&b'\r'));
        let version = version_of_signature(sig).unwrap();
        assert_eq!(version, v("1.4.4"));
        verify_sums(UPDATE_KEY_2, sums, sig, &version).unwrap();
        zip_entry(&parse_sums(std::str::from_utf8(sums).unwrap()), &version).unwrap();
    }

    #[test]
    fn a_good_signature_with_the_right_comment_passes() {
        let key = TestKey::new(1);
        let sums = b"abc  file\n";
        let sig = key.sign(sums, "phoecord 1.0.3");
        assert_eq!(version_of_signature(&sig).unwrap(), v("1.0.3"));
        verify_sums(&key.public(), sums, &sig, &v("1.0.3")).unwrap();
    }

    #[test]
    fn a_signature_of_other_content_or_another_key_is_refused() {
        let key = TestKey::new(1);
        let sig = key.sign(b"one", "phoecord 1.0.3");
        assert!(matches!(
            verify_sums(&key.public(), b"two", &sig, &v("1.0.3")),
            Err(Failure::Refused(_))
        ));
        let other = TestKey::new(2);
        assert!(matches!(
            verify_sums(&other.public(), b"one", &sig, &v("1.0.3")),
            Err(Failure::Refused(_))
        ));
        // The real key does not accept a test signature.
        assert!(verify_sums(UPDATE_KEY_2, b"one", &sig, &v("1.0.3")).is_err());
    }

    #[test]
    fn a_signed_list_of_one_release_is_not_valid_for_another() {
        let key = TestKey::new(1);
        let sig = key.sign(b"x", "phoecord 1.0.2");
        let err = verify_sums(&key.public(), b"x", &sig, &v("1.0.3")).unwrap_err();
        assert!(err.to_string().contains("another release"), "{err}");
    }

    #[test]
    fn the_version_comes_from_the_comment_only() {
        let key = TestKey::new(1);
        for bad in [
            "phoecord 1.0.3-rc.1",
            "phoecord",
            "phoecord x",
            "other 1.0.3",
            "",
        ] {
            let sig = key.sign(b"x", bad);
            assert!(version_of_signature(&sig).is_err(), "{bad}");
        }
        assert!(version_of_signature(b"not a signature").is_err());
        assert!(version_of_signature(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer(None, &v("1.0.0")));
        assert!(is_newer(Some(&v("1.0.2")), &v("1.0.3")));
        assert!(is_newer(Some(&v("1.9.0")), &v("1.10.0")));
        assert!(!is_newer(Some(&v("1.0.3")), &v("1.0.3")));
        assert!(!is_newer(Some(&v("2.0.0")), &v("1.9.9")));
    }

    #[test]
    fn sums_are_read_in_both_sha256sum_styles() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let text = format!("{h1}  one.zip\n{h2} *two.zip\nshort  bad\n\n");
        let m = parse_sums(&text);
        assert_eq!(m.len(), 2);
        assert_eq!(m["one.zip"], h1);
        assert_eq!(m["two.zip"], "b".repeat(64));
    }

    #[test]
    fn the_zip_is_found_by_its_release_name() {
        assert_eq!(zip_name(&v("1.0.3")), "phoecord-v1.0.3-windows-x86_64.zip");
        let h = "c".repeat(64);
        let m = parse_sums(&format!(
            "{h}  phoecord-v1.0.3-windows-x86_64.zip\n{h}  phoecord-v1.0.3-linux-x86_64.tar.gz\n"
        ));
        assert_eq!(zip_entry(&m, &v("1.0.3")).unwrap().1, h);
        assert!(zip_entry(&m, &v("1.0.4")).is_err());
    }

    #[test]
    fn sha256_of_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
