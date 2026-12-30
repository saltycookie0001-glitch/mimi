//! One capped GET with the stall limits; every redirect hop is checked.

use super::{Error, Rules};
use url::Url;

fn failed(e: reqwest::Error) -> Error {
    if e.is_redirect() {
        Error::Host("redirect".into())
    } else {
        // without the address: a release file address carries a one-time token
        Error::Network(e.without_url().to_string())
    }
}

/// `progress(bytes so far, announced size)` runs for each piece. `limit` is a total limit, if any.
pub(super) fn fetch(rules: &Rules, url: &Url, cap: usize, limit: Option<std::time::Duration>, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>, Error> {
    let allowed = rules.redirect;
    let mut client = reqwest::Client::builder()
        .user_agent(concat!("mimi-updater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(rules.connect)
        .read_timeout(rules.read)
        .redirect(reqwest::redirect::Policy::custom(move |a| if a.previous().len() < 5 && allowed(a.url()) { a.follow() } else { a.error("address not allowed") }));
    if let Some(limit) = limit {
        client = client.timeout(limit);
    }
    if !rules.proxy {
        client = client.no_proxy();
    }
    mimi_core::async_runtime::block_on(async {
        let client = client.build().map_err(failed)?;
        let mut response = client.get(url.clone()).send().await.map_err(failed)?;
        if !response.status().is_success() {
            return Err(Error::Unavailable(format!("Download request failed with status: {}", response.status())));
        }
        let total = response.content_length();
        if total.is_some_and(|t| t > cap as u64) {
            return Err(Error::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            if body.len() + chunk.len() > cap {
                return Err(Error::TooLarge);
            }
            body.extend_from_slice(&chunk);
            progress(body.len() as u64, total);
        }
        Ok(body)
    })
}
