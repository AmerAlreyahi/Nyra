// SPDX-License-Identifier: GPL-3.0-or-later
//! The address of a server, as people type it.
use std::net::{IpAddr, Ipv4Addr};

/// The server's base address (no slash at its end) from what was typed: a missing scheme is `http://` at
/// home and `https://` elsewhere, and what a browser's address bar adds after it is cut. `None`: no address.
pub fn base(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let (scheme, rest) = match typed.split_once("://") {
        Some((s, rest)) => (Some(s.to_ascii_lowercase()), rest),
        None => (None, typed),
    };
    let rest = rest.split(['?', '#']).next()?;
    let host = host_of(rest)?;
    // (a name or password in the address would end up in logs: the key goes in a header)
    if rest.split('/').next()?.contains('@')
        || rest.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let scheme = match scheme.as_deref() {
        Some(s @ ("http" | "https")) => s.to_string(),
        Some(_) => return None,
        None if at_home(&host) => "http".into(),
        None => "https".into(),
    };
    let mut rest = rest.trim_end_matches('/');
    // (the pages and the API of Immich's own web app)
    for page in ["/photos", "/auth/login", "/api"] {
        rest = rest.strip_suffix(page).unwrap_or(rest);
    }
    Some(format!("{scheme}://{}", rest.trim_end_matches('/')))
}

fn host_of(rest: &str) -> Option<String> {
    let authority = rest.split('/').next()?;
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => authority.rsplit_once(':').map_or(authority, |(h, _)| h),
    };
    let ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    ok.then(|| host.to_ascii_lowercase())
}

/// This computer or a home network: a private address (Tailscale's too), or a name only such a network has.
fn at_home(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            let tailscale =
                v4 >= Ipv4Addr::new(100, 64, 0, 0) && v4 <= Ipv4Addr::new(100, 127, 255, 255);
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || tailscale
        }
        Ok(IpAddr::V6(v6)) => {
            v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local()
        }
        Err(_) => {
            !host.contains('.')
                || [
                    ".local",
                    ".lan",
                    ".home",
                    ".internal",
                    ".home.arpa",
                    ".localhost",
                    ".test",
                ]
                .iter()
                .any(|end| host.ends_with(end))
        }
    }
}

/// The key would cross the internet in the clear (AC-IMM-4).
pub fn is_exposed(base: &str) -> bool {
    base.strip_prefix("http://")
        .and_then(host_of)
        .is_some_and(|h| !at_home(&h))
}

/// The address without its scheme: what people call the server.
pub fn short(base: &str) -> &str {
    base.split_once("://").map_or(base, |(_, rest)| rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_imm_2_what_people_type_becomes_an_address() {
        for (typed, want) in [
            ("photos.example.com", "https://photos.example.com"),
            (
                " https://photos.example.com/ ",
                "https://photos.example.com",
            ),
            ("192.168.1.5:2283", "http://192.168.1.5:2283"),
            ("HTTP://nas.local:2283/photos", "http://nas.local:2283"),
            ("nas:2283/api/", "http://nas:2283"),
            (
                "https://a.org/immich/auth/login?x=1",
                "https://a.org/immich",
            ),
            ("[::1]:2283", "http://[::1]:2283"),
            ("100.100.3.4:2283", "http://100.100.3.4:2283"),
        ] {
            assert_eq!(base(typed).as_deref(), Some(want), "{typed}");
        }
        for no in [
            "",
            "  ",
            "ftp://a.org",
            "https://",
            "a b.org",
            "https://me:pw@a.org",
            "http:///x",
        ] {
            assert_eq!(base(no), None, "{no}");
        }
    }

    #[test]
    fn ac_imm_4_only_plain_http_away_from_home_is_exposed() {
        for (address, exposed) in [
            ("http://photos.example.com", true),
            ("http://8.8.8.8:2283", true),
            ("https://photos.example.com", false),
            ("http://192.168.1.5:2283", false),
            ("http://nas.local:2283", false),
            ("http://127.0.0.1:2283", false),
        ] {
            assert_eq!(is_exposed(address), exposed, "{address}");
        }
    }
}
