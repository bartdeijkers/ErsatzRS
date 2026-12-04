//! Anonymous release discovery and digest-checked downloads from the official repository.

use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime},
};

use async_trait::async_trait;
use reqwest::{header, redirect, Client, Response, StatusCode, Url};
use semver::Version;
use serde::Deserialize;

use crate::addons::{read_response_bounded, sha256_hex, MAX_PACKAGE_BYTES};

const API: &str = "https://api.github.com/repos/bartdeijkers/ErsatzRS-addons/releases";
const DOWNLOAD_BASE: &str = "https://github.com/bartdeijkers/ErsatzRS-addons/releases/download";
const ASSET: &str = "ErsatzRS-addons.zip";
const PER_PAGE: usize = 20;
const MAX_PAGES: usize = 4;
const MAX_PAGE_BYTES: usize = 1024 * 1024;

/// Metadata for a complete stable repository ZIP published by the configured project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub version: Version,
    pub sha256: String,
    pub size: u64,
}

/// Operator-facing failure classification. Signed download URLs stay inside the client.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FetchError {
    pub code: &'static str,
    pub retry_after_seconds: Option<i64>,
}

impl FetchError {
    fn new(code: &'static str) -> Self {
        Self {
            code,
            retry_after_seconds: None,
        }
    }
}

/// The coordinator chooses compatible contents and owns the durable retry policy.
#[async_trait]
pub trait CatalogTransport: Send + Sync {
    /// Return stable candidates, newest first. Include the installed version when listed
    /// so the coordinator can reject a reissued tag before reporting it as current.
    async fn candidates(&self, installed: &Version) -> Result<Vec<Release>, FetchError>;
    /// Retrieve the exact archive declared in release metadata.
    async fn download(&self, release: &Release) -> Result<Vec<u8>, FetchError>;
}

/// Public GitHub API and the two GitHub release-asset CDN origins.
pub struct GithubCatalogTransport {
    client: Client,
}

impl GithubCatalogTransport {
    /// Create an anonymous client with fixed destinations and bounded I/O.
    ///
    /// # Errors
    /// Returns a bounded network error if the TLS client cannot be constructed.
    pub fn new() -> Result<Self, FetchError> {
        let client = Client::builder()
            .user_agent(concat!("ErsatzRS/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .referer(false)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(30))
            .redirect(redirect::Policy::custom(|attempt| {
                let allowed = attempt.previous().len() <= 3
                    && attempt
                        .previous()
                        .first()
                        .is_some_and(|origin| origin.host_str() == Some("github.com"))
                    && is_asset_cdn(attempt.url());
                if allowed {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .map_err(|_| FetchError::new("network"))?;
        Ok(Self { client })
    }
}

fn is_asset_cdn(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && (url.path().starts_with("/github-production-release-asset/")
            || url
                .path()
                .starts_with("/github-production-release-asset-2e65be/"))
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

fn asset_url(version: &Version) -> String {
    format!("{DOWNLOAD_BASE}/v{version}/{ASSET}")
}

fn stable(version: &Version) -> bool {
    version.pre.is_empty() && version.build.is_empty()
}

impl GitHubRelease {
    fn candidate(self, installed: &Version) -> Result<Option<Release>, FetchError> {
        if self.draft || self.prerelease || self.published_at.as_deref().is_none_or(str::is_empty) {
            return Ok(None);
        }
        let Some(version) = self
            .tag_name
            .strip_prefix('v')
            .and_then(|v| Version::parse(v).ok())
        else {
            return Ok(None);
        };
        if !stable(&version) || version < *installed {
            return Ok(None);
        }
        let mut assets = self.assets.into_iter().filter(|a| a.name == ASSET);
        let Some(asset) = assets.next() else {
            // Some releases were published without a completed repository bundle.
            return Ok(None);
        };
        if assets.next().is_some() || asset.state != "uploaded" {
            return Err(FetchError::new("metadata"));
        }
        if asset.browser_download_url != asset_url(&version) {
            return Err(FetchError::new("origin"));
        }
        let sha256 = asset
            .digest
            .as_deref()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| valid_digest(s))
            .ok_or_else(|| FetchError::new("integrity"))?;
        if asset.size == 0 || asset.size > MAX_PACKAGE_BYTES {
            return Err(FetchError::new("integrity"));
        }
        Ok(Some(Release {
            version,
            sha256: sha256.to_owned(),
            size: asset.size,
        }))
    }
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn seconds_until(time: SystemTime, now: SystemTime) -> i64 {
    let delay = time.duration_since(now).unwrap_or_default();
    let seconds = delay
        .as_secs()
        .saturating_add(u64::from(delay.subsec_nanos() > 0));
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

fn response_error(status: StatusCode, headers: &header::HeaderMap, now: SystemTime) -> FetchError {
    let retry_after = headers
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.parse::<u64>()
                .ok()
                .map(|n| i64::try_from(n).unwrap_or(i64::MAX))
                .or_else(|| {
                    httpdate::parse_http_date(v)
                        .ok()
                        .map(|t| seconds_until(t, now))
                })
        });
    let exhausted = headers
        .get("x-ratelimit-remaining")
        .is_some_and(|v| v == "0");
    let rate_limited = status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN && (exhausted || retry_after.is_some()));
    let mut delay = retry_after;
    if exhausted && rate_limited {
        let reset = headers
            .get("x-ratelimit-reset")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .and_then(|epoch| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(epoch)))
            .map(|t| seconds_until(t, now));
        delay = delay.max(reset);
    }
    let code = if rate_limited {
        "rate-limit"
    } else if status.is_redirection() {
        "origin"
    } else {
        "http"
    };
    FetchError {
        code,
        retry_after_seconds: delay,
    }
}

async fn read_body(
    response: Response,
    max_bytes: usize,
    invalid: &'static str,
) -> Result<Vec<u8>, FetchError> {
    if response.status() != StatusCode::OK {
        return Err(response_error(
            response.status(),
            response.headers(),
            SystemTime::now(),
        ));
    }
    read_response_bounded(response, max_bytes)
        .await
        .map_err(|_| FetchError::new(invalid))
}

fn collect_page(
    bytes: &[u8],
    installed: &Version,
    available: &mut BTreeMap<Version, Release>,
) -> Result<bool, FetchError> {
    let entries: Vec<GitHubRelease> =
        serde_json::from_slice(bytes).map_err(|_| FetchError::new("metadata"))?;
    if entries.len() > PER_PAGE {
        return Err(FetchError::new("metadata"));
    }
    let last_page = entries.len() < PER_PAGE;
    for entry in entries {
        if let Some(release) = entry.candidate(installed)? {
            if available
                .get(&release.version)
                .is_some_and(|other| other != &release)
            {
                return Err(FetchError::new("integrity"));
            }
            available.insert(release.version.clone(), release);
        }
    }
    // GitHub orders by release creation date. A maintenance release can appear
    // before an older publication carrying a higher semantic version.
    Ok(last_page)
}

#[async_trait]
impl CatalogTransport for GithubCatalogTransport {
    async fn candidates(&self, installed: &Version) -> Result<Vec<Release>, FetchError> {
        let mut available = BTreeMap::new();
        for page in 1..=MAX_PAGES {
            let response = self
                .client
                .get(API)
                .header(header::ACCEPT, "application/vnd.github+json")
                .query(&[("per_page", PER_PAGE), ("page", page)])
                .send()
                .await
                .map_err(|_| FetchError::new("network"))?;
            let bytes = read_body(response, MAX_PAGE_BYTES, "metadata").await?;
            if collect_page(&bytes, installed, &mut available)? {
                break;
            }
        }
        Ok(available.into_values().rev().collect())
    }

    async fn download(&self, release: &Release) -> Result<Vec<u8>, FetchError> {
        if !stable(&release.version)
            || !valid_digest(&release.sha256)
            || release.size == 0
            || release.size > MAX_PACKAGE_BYTES
        {
            return Err(FetchError::new("metadata"));
        }
        let response = self
            .client
            .get(asset_url(&release.version))
            .send()
            .await
            .map_err(|_| FetchError::new("network"))?;
        verified_archive(response, release).await
    }
}

async fn verified_archive(response: Response, release: &Release) -> Result<Vec<u8>, FetchError> {
    let bytes = read_body(
        response,
        usize::try_from(release.size).map_err(|_| FetchError::new("integrity"))?,
        "integrity",
    )
    .await?;
    if bytes.len() as u64 != release.size || sha256_hex(&bytes) != release.sha256 {
        return Err(FetchError::new("integrity"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
