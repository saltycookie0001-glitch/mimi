//! Where updates come from and how far Mimi trusts the line. Fixed for Mimi; tests use loopback ones.

use std::path::PathBuf;
use std::time::Duration;
use url::Url;

/// tauri.conf.json plugins.updater.endpoints
pub const ENDPOINT: &str = "https://github.com/saltycookie0001-glitch/mimi/releases/latest/download/latest.json";
/// tauri.conf.json plugins.updater.pubkey: the v2 key (id F40EE2AACB9A99ED).
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEY0MEVFMkFBQ0I5QTk5RUQKUldUdG1ackxxdUlPOUVjV1A5cWpXR0NPRzgyNlZZNnJBcGhLWXUzS1RnVFF6Uk5rdjhxSDFveUcK";
const DOWNLOADS: &str = "https://github.com/saltycookie0001-glitch/mimi/releases/download/";

/// GitHub and the two hosts it sends release files from (checked 2026-12-29: release-assets).
pub(super) fn github(url: &Url) -> bool {
    url.scheme() == "https" && url.port().is_none() && matches!(url.host_str(), Some("github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com"))
}

pub struct Rules {
    pub(super) endpoint: Url,
    pub(super) pubkey: String,
    /// The installer's address in latest.json must start with this.
    pub(super) download_prefix: String,
    /// Every redirect hop must pass this.
    pub(super) redirect: fn(&Url) -> bool,
    pub(super) proxy: bool,
    /// A line that does not connect, or sends nothing, ends as a network error.
    pub(super) connect: Duration,
    pub(super) read: Duration,
    /// The total limit of one check.
    pub(super) check_limit: Duration,
    /// The total limit of one installer download: a line that only trickles must not hold the update for ever.
    pub(super) installer_limit: Duration,
    pub(super) max_manifest: usize,
    pub(super) max_installer: usize,
    pub(super) temp: PathBuf,
}

impl Rules {
    pub fn mimi() -> Rules {
        Rules {
            endpoint: Url::parse(ENDPOINT).expect("a constant address"),
            pubkey: PUBKEY.into(),
            download_prefix: DOWNLOADS.into(),
            redirect: github,
            proxy: true,
            connect: Duration::from_secs(15),
            read: Duration::from_secs(30),
            check_limit: mimi_core::update_sched::CHECK_TIMEOUT,
            installer_limit: Duration::from_secs(20 * 60), // 100 MiB at 90 KB/s
            max_manifest: 64 * 1024,
            max_installer: 100 * 1024 * 1024, // 1.1.0 is 6 MB
            temp: std::env::temp_dir(),
        }
    }

    /// The rules of a test server on this PC (see [`super::local_test`]).
    #[cfg(debug_assertions)]
    pub(super) fn local(port: u16, pubkey: String) -> Result<Rules, super::Error> {
        let base = format!("http://127.0.0.1:{port}");
        Ok(Rules {
            endpoint: Url::parse(&format!("{base}/latest.json")).map_err(|e| super::Error::Other(e.to_string()))?,
            pubkey,
            download_prefix: format!("{base}/releases/download/"),
            redirect: |url| url.host_str() == Some("127.0.0.1"),
            proxy: false,
            ..Rules::mimi()
        })
    }
}
