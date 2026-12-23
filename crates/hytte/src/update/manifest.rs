use base64::{engine::general_purpose::STANDARD, Engine};
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
use serde::Deserialize;

pub(super) const MAX_BYTES: u64 = 16_384;
const SCHEMA: &str = "hytte-windows-update-v1";
const KEY: &str = include_str!("../update-key.b64");
const MAX_VALIDITY: u64 = 180 * 24 * 60 * 60;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    tag: String,
    issued: u64,
    expires: u64,
    note: String,
    assets: Assets,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assets {
    x64: String,
    arm64: String,
}

pub(super) fn verify(body: &[u8], asset: &str) -> Result<super::Release, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "the system clock is invalid")?
        .as_secs();
    verify_at(body, asset, KEY.trim(), now)
}

fn verify_at(body: &[u8], asset: &str, key: &str, now: u64) -> Result<super::Release, String> {
    if body.len() as u64 > MAX_BYTES {
        return Err("the update manifest is too large".into());
    }
    let envelope: Envelope =
        serde_json::from_slice(body).map_err(|_| "invalid signed update manifest")?;
    let payload = STANDARD
        .decode(envelope.payload)
        .map_err(|_| "invalid update manifest encoding")?;
    let signature = STANDARD
        .decode(envelope.signature)
        .map_err(|_| "invalid update manifest signature")?;
    let public_key = STANDARD
        .decode(key)
        .map_err(|_| "invalid Hytte update public key")?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public_key)
        .verify(&payload, &signature)
        .map_err(|_| "the update manifest has no trusted Hytte signature")?;

    let manifest: Manifest =
        serde_json::from_slice(&payload).map_err(|_| "invalid update manifest payload")?;
    if manifest.schema != SCHEMA {
        return Err("unsupported update manifest format".into());
    }
    if manifest.issued > now.saturating_add(300)
        || manifest.expires <= now
        || !(1..=MAX_VALIDITY).contains(&(manifest.expires.saturating_sub(manifest.issued)))
    {
        return Err("the update manifest has expired or the system clock is incorrect".into());
    }

    let (major, minor, patch) = super::parse(&manifest.tag).ok_or("invalid update version")?;
    if manifest.tag != format!("v{major}.{minor}.{patch}") {
        return Err("invalid update version".into());
    }
    for digest in [&manifest.assets.x64, &manifest.assets.arm64] {
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid SHA-256 digest in the update manifest".into());
        }
    }
    let digest = match asset {
        "hytte.exe" => manifest.assets.x64,
        "hytte-arm64.exe" => manifest.assets.arm64,
        _ => return Err("unsupported update architecture".into()),
    };
    Ok(super::Release {
        tag: manifest.tag,
        digest: digest.to_ascii_lowercase(),
        note: super::first_note(&manifest.note),
        expires: manifest.expires,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING},
    };

    fn fixture(tag: &str) -> (serde_json::Value, String) {
        let rng = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(algorithm, &rng).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(algorithm, pkcs8.as_ref(), &rng).unwrap();
        let payload = serde_json::to_vec(&serde_json::json!({
            "schema": SCHEMA, "tag": tag, "issued": 1000, "expires": 2000,
            "note": "# Heading\n* What changed",
            "assets": { "x64": "ab".repeat(32), "arm64": "CD".repeat(32) },
        }))
        .unwrap();
        let signature = key.sign(&rng, &payload).unwrap();
        (
            serde_json::json!({
                "payload": STANDARD.encode(payload),
                "signature": STANDARD.encode(signature.as_ref())
            }),
            STANDARD.encode(key.public_key().as_ref()),
        )
    }

    #[test]
    fn selects_the_signed_digest_and_only_accepts_the_current_validity_window() {
        let (signed, public) = fixture("v1.13.2");
        let bytes = signed.to_string();
        let x64 = verify_at(bytes.as_bytes(), "hytte.exe", &public, 1500).unwrap();
        let arm64 = verify_at(bytes.as_bytes(), "hytte-arm64.exe", &public, 1500).unwrap();
        assert_eq!(x64.tag, "v1.13.2");
        assert_eq!(x64.note, "What changed");
        assert_eq!(x64.digest, "ab".repeat(32));
        assert_eq!(arm64.digest, "cd".repeat(32));
        assert!(verify_at(bytes.as_bytes(), "hytte.exe", &public, 600).is_err());
        assert!(verify_at(bytes.as_bytes(), "hytte.exe", &public, 2000).is_err());
        assert!(verify_at(bytes.as_bytes(), "other.exe", &public, 1500).is_err());
    }

    #[test]
    fn rejects_unsigned_tampered_and_noncanonical_manifests() {
        let (mut signed, public) = fixture("v1.13.2");
        let original = signed.to_string();
        assert!(verify_at(original.as_bytes(), "hytte.exe", KEY.trim(), 1500).is_err());
        let mut payload = STANDARD
            .decode(signed["payload"].as_str().unwrap())
            .unwrap();
        payload.push(b' ');
        signed["payload"] = STANDARD.encode(payload).into();
        assert!(verify_at(signed.to_string().as_bytes(), "hytte.exe", &public, 1500).is_err());
        let (mut signed, _) = fixture("v1.13.2");
        signed.as_object_mut().unwrap().remove("signature");
        assert!(verify_at(signed.to_string().as_bytes(), "hytte.exe", &public, 1500).is_err());
        let (bad_tag, _) = fixture("v1.13.2-rc1");
        assert!(verify_at(bad_tag.to_string().as_bytes(), "hytte.exe", &public, 1500).is_err());
    }
}
