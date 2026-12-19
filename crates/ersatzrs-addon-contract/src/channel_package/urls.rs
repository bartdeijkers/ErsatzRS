//! Lexical URL validation only. DNS must still be checked at connection time.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// Validate a remote feed URL before resolving it. DNS results must also
/// pass [`is_public_feed_address`] before a connection is opened.
#[must_use]
pub fn feed_url(input: &str) -> Option<Url> {
    canonical(input, true)
}

pub(super) fn canonical(input: &str, https_only: bool) -> Option<Url> {
    if input.len() > 2048
        || input.contains('\\')
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    // The URL parser otherwise repairs missing slashes, empty userinfo and
    // malformed escapes. Check the original spelling before normalization.
    let (scheme, rest) = input.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') || authority.ends_with(':') {
        return None;
    }
    for (index, _) in input.match_indices('%') {
        let code = input.get(index + 1..index + 3)?;
        if !code.bytes().all(|b| b.is_ascii_hexdigit())
            || u8::from_str_radix(code, 16).ok()?.is_ascii_control()
        {
            return None;
        }
    }
    let canonical = crate::validate_operator_source_url(input, &[]).ok()?;
    let url = Url::parse(&canonical).ok()?;
    if canonical.len() > 2048 || (https_only && url.scheme() != "https") || url.port() == Some(0) {
        return None;
    }
    let public = match url.host()? {
        Host::Domain(domain) => public_name(domain),
        Host::Ipv4(address) => is_public_feed_address(address.into()),
        Host::Ipv6(address) => is_public_feed_address(address.into()),
    };
    public.then_some(url)
}

/// Shared destination policy for IP literals and resolved feed endpoints.
#[must_use]
pub fn is_public_feed_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => public_v4(ip),
        IpAddr::V6(ip) => public_v6(ip),
    }
}

fn public_name(domain: &str) -> bool {
    let name = domain.strip_suffix('.').unwrap_or(domain);
    name.len() <= 253
        && name.contains('.')
        && !matches!(
            name.rsplit('.').next(),
            Some("localhost" | "local" | "internal" | "onion")
        )
        && name != "home.arpa"
        && !name.ends_with(".home.arpa")
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn public_v4(ip: Ipv4Addr) -> bool {
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            ip.octets(),
            [0 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [192, 0, 0, _]
                | [192, 88, 99, _]
                | [198, 18..=19, ..]
        )
}

fn public_v6(ip: Ipv6Addr) -> bool {
    // Limit literal IPv6 to global unicast, excluding special-purpose,
    // documentation and 6to4 ranges. This also excludes IPv4-mapped aliases.
    let [first, second, ..] = ip.segments();
    (0x2000..=0x3fff).contains(&first)
        && !matches!(
            (first, second),
            (0x2001, 0..=0x01ff | 0x0db8) | (0x2002, _) | (0x3fff, 0..=0x0fff)
        )
}
