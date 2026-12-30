//! latest.json, versions and the minisign signature. Pure.

use super::Error;
use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;
use url::Url;

/// The release page of one version (never "releases/latest": it can point to an old version).
const RELEASE_PAGE: &str = "https://github.com/saltycookie0001-glitch/mimi/releases/tag/v";
const RELEASES_PAGE: &str = "https://github.com/saltycookie0001-glitch/mimi/releases";
/// The platform keys, in the plugin's order for an NSIS install.
const PLATFORMS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];

/// Strict x.y.z: three groups of digits (no leading zero), nothing else.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()) && (*p == "0" || !p.starts_with('0')))
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    if !valid_version(v) {
        return None;
    }
    let mut p = v.split('.').map(|n| n.parse().unwrap_or(0));
    Some([p.next()?, p.next()?, p.next()?])
}

/// The download page for a version, or None when the version is not strict x.y.z.
pub fn release_url(version: &str) -> Option<String> {
    valid_version(version).then(|| format!("{RELEASE_PAGE}{version}"))
}

/// The page "Download" opens: the tag page of a valid version, else the fixed releases page.
pub fn download_url(version: &str) -> String {
    release_url(version).unwrap_or_else(|| RELEASES_PAGE.to_string())
}

/// An update announced by latest.json.
#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub url: Url,
    /// Base64 of the minisign signature file.
    pub signature: String,
}

/// The release in latest.json when it is higher than `current`; None for an equal or lower one.
pub(super) fn newer(json: &[u8], current: &str, download_prefix: &str) -> Result<Option<Release>, Error> {
    let bad = |what: &str| Error::Other(format!("latest.json: {what}"));
    let v: Value = serde_json::from_slice(json).map_err(|_| bad("not JSON"))?;
    let version = v.get("version").and_then(Value::as_str).ok_or_else(|| bad("no version"))?;
    let version = version.strip_prefix('v').unwrap_or(version);
    let announced = numbers(version).ok_or_else(|| bad("the version is not x.y.z"))?;
    if announced <= numbers(current).ok_or_else(|| bad("bad current version"))? {
        return Ok(None);
    }
    let platform = PLATFORMS.iter().find_map(|k| v.get("platforms")?.get(k)).ok_or_else(|| bad("no Windows entry"))?;
    let text = |k: &str| platform.get(k).and_then(Value::as_str).ok_or_else(|| bad("an entry misses url or signature"));
    let url = Url::parse(text("url")?).map_err(|_| bad("bad url"))?;
    // The parsed form has no "..", so a prefix is a sound test. The parsed form is what is fetched.
    if !url.as_str().starts_with(download_prefix) {
        return Err(Error::Host(url.host_str().unwrap_or("?").to_string()));
    }
    Ok(Some(Release { version: version.to_string(), url, signature: text("signature")?.to_string() }))
}

fn decode(b64: &str) -> Result<String, Error> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| Error::Signature(e.to_string()))?;
    String::from_utf8(bytes).map_err(|e| Error::Signature(e.to_string()))
}

/// The signature must be made by `pubkey` over `data`, and its signed comment must name `version`
/// (`tauri build` writes it; `tauri signer sign` needs `--app-version`).
pub(super) fn verify(data: &[u8], signature: &str, pubkey: &str, version: &str) -> Result<(), Error> {
    let err = |e: minisign_verify::Error| Error::Signature(e.to_string());
    let key = PublicKey::decode(&decode(pubkey)?).map_err(err)?;
    let sig = Signature::decode(&decode(signature)?).map_err(err)?;
    key.verify(data, &sig, false).map_err(err)?;
    // Only now is the trusted comment trustworthy: `verify` checks its signature too.
    let signed = sig.trusted_comment().split('\t').find_map(|f| f.strip_prefix("version:"));
    match signed {
        Some(s) if s.strip_prefix('v').unwrap_or(s) == version => Ok(()),
        Some(s) => Err(Error::Signature(format!("signed for version {s}, announced {version}"))),
        None => Err(Error::Signature("the signature names no version".into())),
    }
}
