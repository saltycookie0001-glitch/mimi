//! What is fixed for Mimi: the addresses, the v2 key, the published 1.1.0 signature and the installer arguments.

use super::super::*;
use base64::Engine;
use std::time::Duration;
use url::Url;

#[test]
fn the_installer_arguments_are_quoted_as_the_plugin_quotes_them() {
    let args = |a: &[&str]| installer_params(&a.iter().map(OsString::from).collect::<Vec<_>>()).into_string().unwrap();
    assert_eq!(args(&[]), "/P /UPDATE /R /ARGS");
    assert_eq!(args(&["--autostart"]), "/P /UPDATE /R /ARGS --autostart");
    assert_eq!(args(&["/S", "a b\\", "q\"", ""]), r#"/P /UPDATE /R /ARGS "/S" "a b\\" q\" """#);
}

#[test]
fn the_fixed_rules_are_mimi_only() {
    let r = Rules::mimi();
    assert_eq!(r.endpoint.as_str(), ENDPOINT);
    assert_eq!((r.connect, r.read), (Duration::from_secs(15), Duration::from_secs(30)));
    for ok in ["https://github.com/x", "https://release-assets.githubusercontent.com/y?sig=1", "https://objects.githubusercontent.com/z"] {
        assert!((r.redirect)(&Url::parse(ok).unwrap()), "{ok}");
    }
    for bad in ["http://github.com/x", "https://github.com.evil.example/x", "https://github.com:8443/x", "https://raw.githubusercontent.com/x", "https://evil.example/github.com"] {
        assert!(!(r.redirect)(&Url::parse(bad).unwrap()), "{bad}");
    }
    assert!(Updater::with(Rules::mimi(), "1.2", Vec::new(), Box::new(|_, _| Ok(()))).is_err());
    assert!(!valid_version("01.0.2") && !valid_version("1.0.2-beta") && valid_version("10.20.30"));
    assert_eq!(download_url("latest"), "https://github.com/saltycookie0001-glitch/mimi/releases");
}

/// The .sig published with 1.1.0 (public data). A minisign key id is bytes 2..10 of the key and of the signature.
const PUBLISHED_SIG: &str = include_str!("../fixtures/Mimi_1.1.0_x64-setup.exe.sig");

#[test]
fn the_published_1_1_0_signature_is_from_the_v2_key_and_names_its_version() {
    let file = |b: &str| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b.trim()).unwrap()).unwrap();
    let id = |text: String| base64::engine::general_purpose::STANDARD.decode(text.lines().nth(1).unwrap().trim()).unwrap()[2..10].to_vec();
    assert_eq!(id(file(PUBLISHED_SIG)), id(file(PUBKEY)));
    assert!(file(PUBLISHED_SIG).contains("\tversion:1.1.0\n"));
    let e = release::verify(b"MZ not the installer", PUBLISHED_SIG, PUBKEY, "1.1.0").unwrap_err();
    assert_eq!(e.kind(), "signature");
}

/// Needs the published installer: `MIMI_SHELL_INSTALLER=<path to Mimi_1.1.0_x64-setup.exe> cargo test -p mimi-shell -- --ignored`.
#[test]
#[ignore = "needs the 6 MB published installer"]
fn the_published_1_1_0_installer_passes_the_v2_check() {
    let path = std::env::var("MIMI_SHELL_INSTALLER").expect("MIMI_SHELL_INSTALLER");
    let bytes = std::fs::read(path).unwrap();
    release::verify(&bytes, PUBLISHED_SIG, PUBKEY, "1.1.0").unwrap();
    assert!(bytes.starts_with(b"MZ"));
    assert!(release::verify(&bytes, PUBLISHED_SIG, PUBKEY, "1.1.1").is_err());
    let conf = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../mimi-1.2/src-tauri/tauri.conf.json")).unwrap();
    let conf: serde_json::Value = serde_json::from_str(&conf).unwrap();
    assert_eq!(conf["plugins"]["updater"]["pubkey"], PUBKEY);
    assert_eq!(conf["plugins"]["updater"]["endpoints"][0], ENDPOINT);
}
