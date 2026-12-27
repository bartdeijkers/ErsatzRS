use std::collections::HashSet;
use std::time::Duration;

use ersatzrs_core::repositories::{RepositoryError, Result};
use reqwest::header::{HeaderName, HeaderValue, ACCEPT};
use reqwest::{redirect, Client, StatusCode, Url};
use serde::de::DeserializeOwned;

use super::JellyfinEmbyProvider;

impl JellyfinEmbyProvider {
    const fn name(self) -> &'static str {
        match self {
            Self::Jellyfin => "Jellyfin",
            Self::Emby => "Emby",
        }
    }

    /// The provider supplies the endpoint and authentication header. Never
    /// forward credentials to redirects or expose URLs or bodies in errors.
    pub(crate) async fn discovery_json<T: DeserializeOwned>(
        self,
        endpoint: &str,
        header: HeaderName,
        credential: &str,
    ) -> std::result::Result<T, String> {
        const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

        let provider = self.name();
        let url = Url::parse(endpoint).map_err(|_| format!("Invalid {provider} address"))?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || credential.trim().is_empty()
        {
            return Err(format!("Invalid {provider} connection settings"));
        }

        let mut value = HeaderValue::from_str(credential)
            .map_err(|_| format!("Invalid {provider} authentication header"))?;
        value.set_sensitive(true);
        let mut response = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| format!("Could not initialize {provider} discovery"))?
            .get(url)
            .header(header, value)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| format!("{provider} discovery request failed"))?;
        if response.status() != StatusCode::OK {
            return Err(format!(
                "{provider} returned HTTP {}",
                response.status().as_u16()
            ));
        }

        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| format!("Incomplete {provider} discovery response"))?
        {
            if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                return Err(format!("{provider} discovery response too large"));
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| format!("Invalid {provider} discovery response"))
    }

    /// Reconciliation removes absent libraries. Check the complete inventory
    /// before the provider filters unsupported collection types.
    pub(crate) fn validate_library_inventory<'a>(
        self,
        folders: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<()> {
        let mut ids = HashSet::new();
        for (id, name) in folders {
            if id.trim().is_empty() || name.trim().is_empty() || !ids.insert(id) {
                return Err(RepositoryError::unavailable(
                    match self {
                        Self::Jellyfin => "Jellyfin libraries",
                        Self::Emby => "Emby libraries",
                    },
                    format!("Invalid {} library inventory", self.name()),
                ));
            }
        }
        Ok(())
    }
}
