//! Use a single bounded subset of WebRTC ICE URLs on all platforms.
use crate::pb::CallIce;
use std::net::{Ipv4Addr, Ipv6Addr};

fn valid_host(host: &str) -> bool {
    if let Some(v6) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return v6.parse::<Ipv6Addr>().is_ok();
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return host.parse::<Ipv4Addr>().is_ok();
    }
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn valid_url(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    let (authority, query) = rest
        .split_once('?')
        .map_or((rest, None), |(a, q)| (a, Some(q)));
    let Some((host, port)) = authority.rsplit_once(':') else {
        return false;
    };
    matches!(
        (scheme, query),
        ("stun" | "turn" | "turns", None)
            | ("turn", Some("transport=udp"))
            | ("turn" | "turns", Some("transport=tcp"))
    ) && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|n| n > 0)
        && valid_host(host)
}

pub fn valid_urls(urls: &[String]) -> bool {
    (1..=6).contains(&urls.len())
        && urls.iter().all(|url| url.len() <= 320 && valid_url(url))
        && urls
            .iter()
            .any(|url| url.starts_with("turn:") || url.starts_with("turns:"))
}

pub fn valid_config(config: &CallIce) -> bool {
    valid_urls(&config.urls)
        && [&config.username, &config.credential]
            .into_iter()
            .all(|s| (1..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_ice_servers_to_recognized_hosts_ports_and_transports() {
        assert!(valid_urls(&[
            "stun:example.org:3478".into(),
            "turn:192.0.2.1:3478?transport=udp".into(),
            "turns:[2001:db8::1]:5349?transport=tcp".into()
        ]));
        for bad in [
            "stun:example.org:3478",
            "https://example.org:443",
            "turn:host:0",
            "turn:host:65536",
            "turn:host:80/path",
            "turn:a@b:333",
            "turn:host:1?x",
            "turns:host:1?transport=udp",
            "turn:host:12\n",
            "turn:999.2.2.1:9",
        ] {
            assert!(!valid_urls(&[bad.into()]));
        }
    }
}
