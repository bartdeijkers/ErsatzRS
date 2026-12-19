//! Programming ingestion after administrator confirmation (ADR 0152).
//! The offline validator and review never invoke this module.

use super::{parse_feed, ChannelFeed, ChannelItem, ValidatedPackage, MAX_FEED_BYTES};
use ersatzrs_addon_contract::channel_package::{feed_url, is_public_feed_address};
use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    header, redirect, Client, ClientBuilder, StatusCode,
};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use url::{Host, Url};

#[cfg(test)]
mod tests;

const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Stable, redacted failure categories. Transport errors may contain a
/// publisher's full URL and are deliberately discarded.
#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
pub enum FeedError {
    #[error("the channel feed destination is not permitted")]
    UnsafeDestination,
    #[error("the complete channel feed could not be retrieved")]
    Unavailable,
    #[error("the channel feed is invalid or exceeds its size limit")]
    Invalid,
}

/// Read a confirmed, revalidated package in its original programme order.
/// A bundled snapshot never needs a resolver or an HTTP client.
///
/// # Errors
/// Rejects unsafe destinations, incomplete transfers and invalid snapshots.
/// A failed read never yields partial programming.
pub async fn read(package: ValidatedPackage) -> Result<Vec<ChannelItem>, FeedError> {
    match (package.manifest.feed, package.items) {
        (ChannelFeed::File(name), Some(items)) if name == super::FEED => Ok(items),
        (ChannelFeed::Url(raw), None) => {
            // Recheck literals here because the connector bypasses DNS for IPs.
            let url = feed_url(&raw).ok_or(FeedError::UnsafeDestination)?;
            let bytes = tokio::time::timeout(FETCH_TIMEOUT, fetch(url))
                .await
                .map_err(|_| FeedError::Unavailable)??;
            tokio::task::spawn_blocking(move || parse_feed(&bytes))
                .await
                .map_err(|_| FeedError::Unavailable)?
                .map_err(|_| FeedError::Invalid)
        }
        _ => Err(FeedError::Invalid),
    }
}

// One DNS snapshot per fetch. Keep the original URL for Host and certificate
// verification, but the connector can only use these addresses, even on retry.
struct PinnedDns {
    domain: String,
    addresses: Vec<SocketAddr>,
}

impl PinnedDns {
    fn new(domain: &str, addresses: impl Iterator<Item = SocketAddr>) -> Result<Self, FeedError> {
        let addresses: Vec<_> = addresses.collect();
        if addresses.is_empty() {
            return Err(FeedError::Unavailable);
        }
        if addresses.iter().any(|a| !is_public_feed_address(a.ip())) {
            return Err(FeedError::UnsafeDestination);
        }
        Ok(Self {
            domain: domain.to_owned(),
            addresses,
        })
    }
}

impl Resolve for PinnedDns {
    fn resolve(&self, name: Name) -> Resolving {
        if name.as_str() != self.domain {
            return Box::pin(async { Err(FeedError::UnsafeDestination.into()) });
        }
        let addresses: Addrs = Box::new(self.addresses.clone().into_iter());
        Box::pin(std::future::ready(Ok(addresses)))
    }
}

pub(super) fn client() -> ClientBuilder {
    Client::builder()
        .https_only(true)
        .redirect(redirect::Policy::none())
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(Duration::from_secs(10))
}

async fn fetch(url: Url) -> Result<Vec<u8>, FeedError> {
    let mut builder = client();
    if let Some(Host::Domain(domain)) = url.host() {
        let addresses = tokio::net::lookup_host((domain, url.port().unwrap_or(443)))
            .await
            .map_err(|_| FeedError::Unavailable)?;
        builder = builder.dns_resolver(Arc::new(PinnedDns::new(domain, addresses)?));
    }
    download(builder, url).await
}

pub(super) async fn download(builder: ClientBuilder, url: Url) -> Result<Vec<u8>, FeedError> {
    let mut response = builder
        .build()
        .map_err(|_| FeedError::Unavailable)?
        .get(url)
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|_| FeedError::Unavailable)?;
    if response.status().is_redirection() {
        return Err(FeedError::UnsafeDestination);
    }
    // A partial response could end at a valid NDJSON row boundary.
    if response.status() != StatusCode::OK || response.headers().contains_key(header::CONTENT_RANGE)
    {
        return Err(FeedError::Unavailable);
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_FEED_BYTES as u64)
    {
        return Err(FeedError::Invalid);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| FeedError::Unavailable)? {
        if chunk.len() > MAX_FEED_BYTES - bytes.len() {
            return Err(FeedError::Invalid);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
