//! Whether an address stays on this computer or the local network.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};

/// Why an address cannot be used for a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    /// It is not an http or https address with a host.
    Format,
    /// It sends a key over plain http to another host.
    PlainHttp,
}

impl fmt::Display for AddressError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => out.write_str("write an address like https://host/v1"),
            Self::PlainHttp => {
                out.write_str("plain http is only for this computer or a private network; use https for another host")
            }
        }
    }
}

impl std::error::Error for AddressError {}

/// Checks an address a provider may use: http or https, and plain http only for this computer or a
/// private network.
pub fn check_address(address: &str) -> Result<(), AddressError> {
    let url = reqwest::Url::parse(address.trim()).map_err(|_| AddressError::Format)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(AddressError::Format);
    }
    if url.scheme() == "http" && !is_local_url(&url) {
        return Err(AddressError::PlainHttp);
    }
    Ok(())
}

/// Whether an address, as the user wrote it, is on this computer or in a private network.
pub fn is_here(address: &str) -> bool {
    reqwest::Url::parse(address).is_ok_and(|url| is_local_url(&url))
}

/// How a key sent to an address would travel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRoad {
    /// It stays on this computer or in a private network.
    Near,
    /// It leaves encrypted.
    Encrypted,
    /// It leaves where others can read it.
    Open {
        /// Only the host: an address can hold a password.
        host: String,
    },
}

/// How a key would travel to this address. `None` when it is not one.
pub fn key_road(address: &str) -> Option<KeyRoad> {
    let url = reqwest::Url::parse(address).ok()?;
    if is_local_url(&url) {
        return Some(KeyRoad::Near);
    }
    if url.scheme() == "http" {
        let host = url.host_str().unwrap_or_default().to_owned();
        return Some(KeyRoad::Open { host });
    }
    Some(KeyRoad::Encrypted)
}

/// Whether a parsed URL points at the loopback, a private network, a link-local address or a `.local` name.
fn is_local_url(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    if let Ok(ip) = host.parse::<IpAddr>() {
        return local_ip(ip);
    }
    host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local")
}

fn local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => local_v4(v4),
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unicast_link_local() || v6.octets()[0] & 0xfe == 0xfc {
                return true;
            }
            let octets = v6.octets();
            let mapped = octets[..10].iter().all(|byte| *byte == 0) && octets[10] == 0xff && octets[11] == 0xff;
            mapped && local_v4(Ipv4Addr::new(octets[12], octets[13], octets[14], octets[15]))
        }
    }
}

fn local_v4(v4: Ipv4Addr) -> bool {
    v4.is_loopback() || v4.is_private() || v4.is_link_local()
}

#[cfg(test)]
mod tests {
    use super::{AddressError, check_address, is_local_url};

    #[test]
    fn local_hosts_are_parsed_not_searched_for() {
        let local = |url: &str| reqwest::Url::parse(url).is_ok_and(|url| is_local_url(&url));
        for url in [
            "http://localhost:8080/v1",
            "http://127.0.0.1:8080/v1",
            "http://10.1.2.3/v1",
            "http://172.16.0.1/v1",
            "http://192.168.1.4/v1",
            "http://[::1]:8080/v1",
            "http://[fc00::1]/v1",
            "http://[fe80::1]/v1",
            "http://server.local/v1",
        ] {
            assert!(local(url), "{url}");
        }
        for url in [
            "http://localhost.evil.test/v1",
            "http://127.0.0.1.evil.test/v1",
            "http://evil.test/127.0.0.1/v1",
            "http://172.32.0.1/v1",
            "https://api.anthropic.com/v1",
        ] {
            assert!(!local(url), "{url}");
        }
    }

    #[test]
    fn plain_http_is_refused_to_another_host() {
        assert!(check_address("http://127.0.0.1:8080/v1").is_ok());
        assert!(check_address("https://models.example/v1").is_ok());
        assert_eq!(check_address("http://models.example/v1"), Err(AddressError::PlainHttp));
        assert_eq!(check_address("ftp://models.example/v1"), Err(AddressError::Format));
        assert_eq!(check_address("not an address"), Err(AddressError::Format));
    }
}
